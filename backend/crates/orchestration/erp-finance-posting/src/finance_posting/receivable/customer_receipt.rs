//! 客户回款单查询、创建、提交审批、撤回与过账编排。

use application_core::{AuditActor, CommandReceipt};
use async_trait::async_trait;
use erp_audit::AuditActorLogs;
use erp_audit::execution::{persist_log, recover_command};
use erp_core::common::time::Instant;
use erp_core::ids::CustomerReceiptId;
use erp_finance::dto::receivable::{
    CancelCustomerReceiptApprovalRequest, CommitCustomerReceiptRequest, CreateCustomerReceiptRequest,
    SubmitCustomerReceiptRequest,
};
use erp_finance::entity::receivable::{CustomerReceipt, CustomerReceiptData};
use erp_finance::repository::ReceivableExt;
use erp_finance::service::command_receipt::FinanceCommandReceiptService;
use erp_finance::service::receivable::customer_receipt_commit::convert_allocations;
use erp_finance::service::receivable::mapping::ensure_expected_version;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::{Permission, receivable};
use erp_read_finance::finance::dto::CustomerReceiptView;
use erp_read_finance::finance::receivable::ReceivableReadService;
use erp_workflow::entity::work_item::WorkItem;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use erp_workflow::service::approval::execution::{
    PreparedExecution, claim_and_persist_document_cancel_runtime, prepare_cancel,
};
use erp_workflow::service::document_registry::find_approval_binding;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReceivableProcess;
use super::adapter::{
    customer_receipt_adapter, customer_receipt_subject_ref, execute_customer_receipt_domain_action,
    require_frozen_binding, start_customer_receipt_approval,
};
use super::cancel_approval::load_cancel_runtime;
use super::customer_receipt_command::{ReceiptReplayPort, ensure_committed_resource, replay_receipt_command};
use super::customer_receipt_posting::{
    CommitTransactionRequest, persist_created_customer_receipt, prepare_customer_receipt_commit_candidate,
    run_commit_transaction,
};
pub use super::customer_receipt_posting::{
    cancel_customer_receipt_approval_apply, post_customer_receipt_apply,
    reject_customer_receipt_approval_apply,
};
use super::customer_receipt_submit::{authorized_receipt, persist_receipt_submit, submit_receipt};
use crate::{Error, Result};

impl ReceivableProcess {
    // -----------------------------------------------------------------------
    // 客户回款单
    // -----------------------------------------------------------------------

    /// 登记客户回款草稿，并在同一事务绑定已发布审批定义。
    ///
    /// 回款单号全局唯一（`uk_customer_receipts_no` 唯一索引）构成幂等去重。绑定失败必须回滚业务实体，不得把绑定推迟到提交。返回新建回款单视图。
    ///
    /// `ConflictError`：回款单号重复或流程未配置。
    pub async fn create_customer_receipt(
        &self,
        req: CreateCustomerReceiptRequest,
        actor: &AuditActor,
    ) -> Result<CustomerReceiptView> {
        req.validate()?;
        let receipt = CustomerReceipt::new(
            CustomerReceiptId::new(next_id()),
            CustomerReceiptData {
                receipt_no: req.receipt_no,
                counterparty_party_id: req.counterparty_party_id,
                customer_id: req.customer_id,
                received_at: req.received_at,
                amount: req.amount,
                bank_reference: req.bank_reference,
            },
            actor.id(),
        )?;
        persist_created_customer_receipt(&self.db, &self.rbac, receipt, actor.clone()).await
    }

    /// 最终提交客户回款时一次创建或提交草稿并启动审批，不要求前端先保存。新单注册与定义绑定、
    /// 回款、冻结核销分配、不可变快照、运行事实、入口任务和审计在同一事务写入；已有草稿先校验乐观锁。
    ///
    /// 按原幂等键及载荷查证回执，在当前提交资格通过后交付进入审批的回款视图，不再次启动流程。
    /// 请求组合或分配不合法返回 `ValidationError`；版本、状态、绑定或定义冲突返回 `ConflictError`；
    /// 既有草稿不存在返回 `NotFound`。
    pub async fn commit_customer_receipt(
        &self,
        req: CommitCustomerReceiptRequest,
        actor: &AuditActor,
    ) -> Result<CustomerReceiptView> {
        req.validate()?;
        let command_receipt = CommandReceipt::from_payload(
            "customer-receipt-commit-",
            actor.id(),
            "customer_receipt.commit",
            "customer_receipt",
            &req.idempotency_key,
            &req,
        )?;

        if let Some(view) = self.replay_committed_receipt(&command_receipt, actor).await? {
            return Ok(view);
        }

        let prepared = req.prepare()?;
        let pending_commit = prepare_customer_receipt_commit_candidate(prepared, actor.id())?;
        let allocations = pending_commit.allocations.clone();
        let adapter = customer_receipt_adapter()?;
        let transaction_result = run_commit_transaction(
            &self.db,
            &self.rbac,
            CommitTransactionRequest {
                resubmission_reason: req.resubmission_reason,
                pending: pending_commit,
                allocations,
                idempotency_key: req.idempotency_key,
                owner_role: adapter.owner_role,
                actor: actor.clone(),
                command_receipt: command_receipt.clone(),
            },
        )
        .await;

        match transaction_result {
            Ok(view) => Ok(view),
            Err(error) => self.recover_committed_receipt(&command_receipt, actor, error).await,
        }
    }

    // 重试时在一个新快照内核对原提交回执、当前提交资格并读取回款视图；没有已提交的原命令则返回 `None`。
    async fn replay_committed_receipt(
        &self,
        command_receipt: &CommandReceipt,
        actor: &AuditActor,
    ) -> Result<Option<CustomerReceiptView>> {
        let db = self.db.clone();
        let authorization = self.rbac.authorization.clone();
        let actor = actor.clone();
        let command_receipt = command_receipt.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let port =
                        ReceiptCommitRecovery { db: &db, authorization: &authorization, actor: &actor };
                    replay_receipt_command(&port, &command_receipt, None, executor).await
                })
            })
            .await
    }

    // 提交事务失败后，用原幂等收据有界回读客户回款，不重复启动审批。确认已提交时交付原视图，未提交时返回原错误。
    async fn recover_committed_receipt(
        &self,
        command_receipt: &CommandReceipt,
        actor: &AuditActor,
        error: Error,
    ) -> Result<CustomerReceiptView> {
        let probe = self.replay_committed_receipt(command_receipt, actor).await;
        recover_command(error, probe)
    }

    /// 提交客户回款并调用统一 `start_approval`。
    ///
    /// 按合同 §4.4.1 冻结 `approval_subject_version` 与 `subject_snapshot`，单据进入 `IN_APPROVAL`。定义与审批人取自已绑定事实，不接受客户端选择。
    ///
    /// `req` 为提交请求（版本、幂等键与冻结分配）。返回提交后的回款单视图。`NotFound`：回款单不存在。`ConflictError`：非草稿、无绑定或并发冲突。
    pub async fn submit_customer_receipt(
        &self,
        id: &str,
        req: SubmitCustomerReceiptRequest,
        actor: &AuditActor,
    ) -> Result<CustomerReceiptView> {
        req.validate()?;
        let command = submit_receipt(id, &req, actor.id())?;
        let process = Self::new(self.db.clone(), self.rbac.clone());
        let request_actor = actor.clone();
        let request_id = id.to_owned();
        let request_command = command.clone();

        let result = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    if let Some(view) = process
                        .replay_receipt_submit(&request_id, &request_command, &request_actor, executor)
                        .await?
                    {
                        return Ok(view);
                    }

                    let adapter = customer_receipt_adapter()?;
                    let mut receipt =
                        authorized_receipt(&process.db, &process.rbac, &request_actor, &request_id, executor)
                            .await?;
                    ensure_expected_version(receipt.base.version, req.expected_version)?;
                    let allocations = convert_allocations(&req.allocations)?;
                    start_customer_receipt_approval(&mut receipt, allocations)?;

                    let input = process
                        .prepare_receipt_submit_input(
                            &request_id,
                            receipt,
                            &req,
                            &request_actor,
                            adapter,
                            executor,
                        )
                        .await?;
                    persist_receipt_submit(&process.db, &process.rbac, input, request_command, executor).await
                })
            })
            .await;

        match result {
            Err(error) if error.command_may_have_committed() => {
                self.recover_customer_receipt_submit(id, &command, actor, error).await
            },
            result => result,
        }
    }

    /// 撤回客户回款审批，成功后回到草稿且 `subject_version` 不回退。
    ///
    /// 原操作人使用同一回款单、版本、原因和幂等键重试时，按当前撤回资格回读回款单。
    /// 回执缺失时，按首次撤回校验版本与状态；同键异载荷拒绝。
    pub async fn cancel_customer_receipt_approval(
        &self,
        id: &str,
        req: CancelCustomerReceiptApprovalRequest,
        actor: &AuditActor,
    ) -> Result<CustomerReceiptView> {
        req.validate()?;
        let command = cancel_receipt_command(id, &req, actor.id())?;
        let process = Self::new(self.db.clone(), self.rbac.clone());
        let request_actor = actor.clone();
        let request_id = id.to_owned();
        let request_command = command.clone();
        let result = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    if let Some(view) = process
                        .replay_cancelled_receipt(&request_id, &request_command, &request_actor, executor)
                        .await?
                    {
                        return Ok(view);
                    }
                    let receipt = process.load_customer_receipt(&request_id, executor).await?;
                    ensure_expected_version(receipt.base.version, req.expected_version)?;
                    process
                        .persist_cancelled_customer_receipt(
                            receipt,
                            &req,
                            request_actor,
                            request_command,
                            executor,
                        )
                        .await
                })
            })
            .await;

        let error = match result {
            Err(error) if error.command_may_have_committed() => error,
            result => return result,
        };
        let process = Self::new(self.db.clone(), self.rbac.clone());
        let request_id = id.to_owned();
        let actor = actor.clone();
        let probe = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    process.replay_cancelled_receipt(&request_id, &command, &actor, executor).await
                })
            })
            .await;
        recover_command(error, probe)
    }

    // 查证原命令前先验证当前权限；重放不进入原单状态与版本门禁。
    async fn replay_cancelled_receipt(
        &self,
        id: &str,
        command: &CommandReceipt,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Option<CustomerReceiptView>> {
        let permission = &receivable::CUSTOMER_RECEIPT_CANCEL_APPROVAL;
        self.rbac.authorization.require(actor, permission, AccessTarget::Operation, executor).await?;
        let Some(committed_id) = FinanceCommandReceiptService::new(self.db.clone())
            .committed_resource_id(command, executor)
            .await?
        else {
            return Ok(None);
        };
        ensure_committed_resource(&committed_id, Some(id))?;
        receipt_command_result(
            &self.db,
            &self.rbac.authorization,
            actor,
            id,
            permission,
            AccessTarget::Operation,
            executor,
        )
        .await
        .map(Some)
    }

    /// 旧客户端回款直过账入口固定返回 `ConflictError`。只有审批运行时可触发最终通过过账动作。
    pub fn reject_client_post() -> Result<CustomerReceiptView> {
        Err(crate::errors::messages::finance_posting::customer_approval_conflict())
    }

    // 首次撤回的审批事实、回款单、回执和审计共用原事务，并在交付前重验权限。
    async fn persist_cancelled_customer_receipt(
        &self,
        mut receipt: CustomerReceipt,
        req: &CancelCustomerReceiptApprovalRequest,
        actor: AuditActor,
        command: CommandReceipt,
        executor: &mut dyn Executor,
    ) -> Result<CustomerReceiptView> {
        let id = receipt.base.id.clone();
        let adapter = customer_receipt_adapter()?;
        let binding = find_approval_binding(&self.db, &id, executor).await?;
        let binding = require_frozen_binding(binding.as_ref())?.clone();
        let subject = customer_receipt_subject_ref(&id)?;
        let runtime =
            load_cancel_runtime(&self.db, &binding, &subject, receipt.approval_subject_version, executor)
                .await?;

        let now = Instant::now();
        let idempotency_key = normalize_idempotency_key(&req.idempotency_key)?;
        let input = runtime.cancel_input(&req.reason, actor.id(), &idempotency_key, None, now)?;
        // 没有既存审批回执的输入只能生成首次撤回计划。
        let PreparedExecution::Apply(writes) = prepare_cancel(input)? else {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::SUBMISSION_RECORD_CONFLICT.into(),
            ));
        };

        execute_customer_receipt_domain_action(&mut receipt, adapter.cancel_action)?;
        let audit = actor.clone().resource_log("customer_receipt.cancel_approval", "customer_receipt", id)?;

        let closed_tasks =
            WorkItem::close_all_for_approval_cancellation(runtime.open_tasks, actor.id(), &req.reason, now)?;
        claim_and_persist_document_cancel_runtime(&self.db, &writes, &closed_tasks, actor.id(), executor)
            .await?;
        self.rbac.runtime.persist_cancel_copies(&self.db, &writes, executor).await?;
        self.db.customer_receipts().update(&mut receipt, executor).await?;
        FinanceCommandReceiptService::new(self.db.clone())
            .save_resource(&command, receipt.base.id.clone(), audit.base.id.clone(), executor)
            .await?;
        persist_log(&self.db, &audit, executor).await?;

        receipt_command_result(
            &self.db,
            &self.rbac.authorization,
            &actor,
            &receipt.base.id,
            &receivable::CUSTOMER_RECEIPT_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await
    }

    // 按主键读取客户回款单。不存在时返回 `NotFound`。
    async fn load_customer_receipt(&self, id: &str, executor: &mut dyn Executor) -> Result<CustomerReceipt> {
        self.db
            .customer_receipts()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::errors::messages::finance_posting::load_customer_receipt_customer_not_found)
    }

    /// 最终通过过账并核销（§8.3-1 事务不变量）。
    ///
    /// 作为合同 `on_final_approve`，仅 `IN_APPROVAL` 可进入过账。同一事务内：校验回款与应收分录同一往来主体、分录开放余额与回款剩余余额；写提交时冻结的核销分配（`APPLY`）；
    /// 按条件原子更新子账已核销进度。返回过账后回款单视图。`NotFound`：回款单或应收分录不存在。`ConflictError`：非审批中。
    ///
    /// `BusinessLogicError`：跨主体核销、超额核销或重复过账。
    pub async fn post_customer_receipt(&self, id: &str, actor: &AuditActor) -> Result<CustomerReceiptView> {
        let db = self.db.clone();
        let client = db.client().clone();
        let actor_owned = actor.clone();
        let receipt_id = id.to_string();
        let authorization = self.rbac.authorization.clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    authorization
                        .require(
                            &actor_owned,
                            &receivable::CUSTOMER_RECEIPT_POST,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    post_customer_receipt_apply(&db, &receipt_id, &actor_owned, executor).await?;

                    receipt_command_result(
                        &db,
                        &authorization,
                        &actor_owned,
                        &receipt_id,
                        &receivable::CUSTOMER_RECEIPT_POST,
                        AccessTarget::Operation,
                        executor,
                    )
                    .await
                })
            })
            .await
    }
}

// 原版本和原因构成载荷，回款单和操作人限定同一个幂等键的作用范围。
fn cancel_receipt_command(
    id: &str,
    req: &CancelCustomerReceiptApprovalRequest,
    actor_id: &str,
) -> Result<CommandReceipt> {
    Ok(CommandReceipt::from_resource_parts(
        "customer-receipt-cancel-",
        actor_id,
        "customer_receipt.cancel_approval",
        "customer_receipt",
        id,
        &req.idempotency_key,
        [req.expected_version.to_string(), req.reason.clone()],
    )?)
}

/// 新建提交入口在查证快照按当前提交资格读取原结果。
pub(super) struct ReceiptCommitRecovery<'a> {
    pub(super) db: &'a Database,
    pub(super) authorization: &'a AuthorizationService,
    pub(super) actor: &'a AuditActor,
}

#[async_trait]
impl ReceiptReplayPort for ReceiptCommitRecovery<'_> {
    type Output = CustomerReceiptView;

    async fn committed_resource_id(
        &self,
        command: &CommandReceipt,
        executor: &mut dyn Executor,
    ) -> Result<Option<String>> {
        Ok(FinanceCommandReceiptService::new(self.db.clone())
            .committed_resource_id(command, executor)
            .await?)
    }

    // 在查证回执的原快照中重验提交资格，并读取完整命令结果。
    //
    // `id` 为回执确认的回款单 ID；`executor` 为原回执查证事务执行器。返回当前回款详情视图。
    //
    // 回款单不存在时返回 `NotFound`；详情读取失败时返回对应错误。
    async fn current_result(&self, id: &str, executor: &mut dyn Executor) -> Result<CustomerReceiptView> {
        receipt_command_result(
            self.db,
            self.authorization,
            self.actor,
            id,
            &receivable::CUSTOMER_RECEIPT_SUBMIT,
            AccessTarget::record(id)?,
            executor,
        )
        .await
    }
}

// 写入或幂等查证完成后，在原快照重验本次命令资格并投影完整回包。
//
// 数据库、共享授权、当前账号、原单身份、命令权限和目标及原事务执行器。通过当前命令资格后的完整回款视图，不追加详情菜单资格。原命令资格失效、目标错配或视图读取失败时拒绝。
pub(super) async fn receipt_command_result(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    id: &str,
    permission: &Permission,
    target: AccessTarget,
    executor: &mut dyn Executor,
) -> Result<CustomerReceiptView> {
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return Err(crate::errors::messages::finance_posting::result_status_failed());
    }
    authorization.require(actor, permission, target, executor).await?;
    Ok(ReceivableReadService::new(db.clone()).customer_receipt_view_with_executor(id, executor).await?)
}

#[cfg(test)]
mod result_tests {
    use erp_core::AccountKind;
    use erp_finance::FinanceCommandReceipt;
    use erp_identity::testing::unavailable_authorization;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;

    #[test]
    fn withdrawal_receipt_replays_original_version_but_conflicts_on_changed_version_or_reason() {
        let request = CancelCustomerReceiptApprovalRequest {
            expected_version: 7,
            reason: "核对资料".into(),
            idempotency_key: "cancel-1".into(),
        };
        let command = cancel_receipt_command("receipt-1", &request, "actor-1").unwrap();
        let saved = FinanceCommandReceipt::resource(&command, "receipt-1".into(), "audit-1".into()).unwrap();
        let retry = cancel_receipt_command("receipt-1", &request, "actor-1").unwrap();
        assert_eq!(saved.resource_id(&retry).unwrap(), "receipt-1");
        assert_ne!(command.id(), cancel_receipt_command("receipt-2", &request, "actor-1").unwrap().id());
        assert_ne!(command.id(), cancel_receipt_command("receipt-1", &request, "actor-2").unwrap().id());

        for changed in [
            CancelCustomerReceiptApprovalRequest { expected_version: 8, ..request.clone() },
            CancelCustomerReceiptApprovalRequest { reason: "补充材料".into(), ..request },
        ] {
            let retry = cancel_receipt_command("receipt-1", &changed, "actor-1").unwrap();
            assert_eq!(command.id(), retry.id());
            assert!(matches!(saved.resource_id(&retry), Err(erp_finance::Error::ConflictError(_))));
        }
    }

    // 无原快照或命令资格取证失败时，不得继续读取完整资金视图。
    #[tokio::test]
    async fn command_results_require_original_snapshot_and_current_command_authorization() {
        let db = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1")
            .await
            .unwrap()
            .database("receipt_command_results");
        let authorization = unavailable_authorization();
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);

        for (permission, target) in [
            (receivable::CUSTOMER_RECEIPT_CREATE, AccessTarget::Operation),
            (receivable::CUSTOMER_RECEIPT_CANCEL_APPROVAL, AccessTarget::Operation),
            (receivable::CUSTOMER_RECEIPT_POST, AccessTarget::Operation),
            (receivable::CUSTOMER_RECEIPT_SUBMIT, AccessTarget::record("receipt").unwrap()),
        ] {
            let no_snapshot = receipt_command_result(
                &db,
                &authorization,
                &actor,
                "receipt",
                &permission,
                target.clone(),
                &mut ReadExecutor::default(),
            )
            .await
            .unwrap_err();
            assert!(matches!(no_snapshot, Error::ValidationError(message)
                if message == "回款结果核验状态异常，请刷新页面后重试"));

            let unavailable = receipt_command_result(
                &db,
                &authorization,
                &actor,
                "receipt",
                &permission,
                target,
                &mut SnapshotExecutor::default(),
            )
            .await
            .unwrap_err();
            assert!(matches!(unavailable, Error::Internal(message)
                if message == "测试授权设施不可用"));
        }
    }
}
