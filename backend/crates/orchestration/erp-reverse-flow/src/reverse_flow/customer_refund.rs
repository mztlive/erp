use erp_identity::AccessTarget;
use erp_permissions::returns;
use erp_read_models::sales_money_progress::SalesMoneyProgressReader;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;

use crate::ReverseFlowPorts;
mod commit;

use erp_audit::execution::persist_log;

mod commit_source;
mod start;
use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerAccountId, CustomerReceiptId};
use erp_customer::CustomerExt;
use erp_finance::entity::receivable::CustomerReceiptStatus;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_read_models::returns_center::dto::CustomerRefundView;
use erp_returns::dto::{
    CancelCustomerRefundApprovalRequest, CreateCustomerRefundRequest, SubmitCustomerRefundRequest,
};
use erp_returns::entity::returns::{CustomerRefund, SalesReturnCaseStatus};
use erp_returns::repository::ReturnsExt;
use erp_returns::service::approval::start_customer_refund_approval;
use erp_returns::service::version_conflict::conflict_if_stale_version;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::DocumentRegistryExt;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::service::approval::binding::{BindPublishedDefinitionCommand, attach_published_binding};
use erp_workflow::service::approval::business_adapter::BindingRevalidationContext;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use erp_workflow::service::approval::execution::{prepare_cancel, prepare_start};
use erp_workflow::service::document_registry::{find_approval_binding, new_registered_document};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
pub(super) use start::authorized_customer_refund;
use validator::Validate;

use super::ReturnsProcess;
use super::adapter::{
    build_customer_refund_snapshot, customer_refund_adapter, customer_refund_object_readable,
    customer_refund_responsible_org_id, customer_refund_subject_ref, execute_customer_refund_domain_action,
    require_frozen_binding,
};
use super::cancel_approval::{
    CustomerRefundCancelPersistInput, build_customer_refund_cancel_input, load_cancel_runtime,
    persist_customer_refund_cancel,
};
use super::start_approval::{
    CustomerRefundStartPersistInput, ReversalSubmitReplayInput, ReverseStartInput,
    build_customer_refund_start_input, ensure_submit_permission, load_start_graph, load_start_receipt,
    persist_customer_refund_start, reversal_result_read_error,
};
use crate::{Error, Result};

impl ReturnsProcess {
    // -----------------------------------------------------------------------
    // 客户退款
    // -----------------------------------------------------------------------

    /// 登记客户退款草稿，并在同一事务绑定已发布审批定义。
    ///
    /// 退款单号全局唯一（唯一索引）构成幂等去重。经办人与复核人必须不同。绑定失败必须回滚业务实体，不得把绑定推迟到提交。返回新建退款单视图。
    ///
    /// `ConflictError`：退款单号重复或流程未配置。
    pub async fn create_customer_refund(
        &self,
        req: CreateCustomerRefundRequest,
        actor: &AuditActor,
    ) -> Result<CustomerRefundView> {
        let process = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { process.create_customer_refund_stage(req, &actor, executor).await })
            })
            .await
    }

    // 单独创建客户退款草稿时，在原事务先重验授权，再读取真实往来主体、绑定发布定义并登记。
    async fn create_customer_refund_stage(
        &self,
        req: CreateCustomerRefundRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<CustomerRefundView> {
        self.rbac
            .identity
            .require(
                actor,
                &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_CREATE,
                AccessTarget::Operation,
                executor,
            )
            .await?;

        if let Some(case_id) = req.sales_return_case_id.as_ref() {
            let case = self
                .db
                .sales_return_cases()
                .find_by_id(case_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::NotFound("关联的销售退货/异常处理单不存在".to_string()))?;
            if case.stable.status() == SalesReturnCaseStatus::Voided {
                return Err(Error::BusinessLogicError(
                    "关联的销售退货/异常处理单已作废，不能关联客户退款".to_string(),
                ));
            }
            let sales_order = self
                .db
                .sales_orders()
                .find_by_id(case.sales_order_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::NotFound("关联销售退货单对应的销售单不存在".to_string()))?;
            if sales_order.customer_id != req.customer_id {
                return Err(Error::BusinessLogicError(
                    "关联的销售退货单与退款客户不一致".to_string(),
                ));
            }
        }

        let refund = erp_returns::service::ReturnsService::prepare_customer_refund(req, actor.id())?;
        persist_created_customer_refund(&self.db, &self.rbac, refund.clone(), actor.clone(), executor)
            .await?;

        self.customer_refund_result_read(
            &refund.base.id,
            actor,
            &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_CREATE,
            AccessTarget::Operation,
            executor,
        )
        .await
    }

    /// 提交客户退款并调用统一 `start_approval`。
    ///
    /// 按合同 §4.4.1 冻结 `approval_subject_version` 与 `subject_snapshot`，单据进入 `IN_APPROVAL`。定义与审批人取自已绑定事实，不接受客户端选择。
    ///
    /// `id` 为退款单主键；`req` 为提交请求（版本与幂等键）。返回提交后的退款单视图。`NotFound`：退款单或客户不存在。
    ///
    /// `ConflictError`：非草稿、无绑定或并发冲突。
    pub async fn submit_customer_refund(
        &self,
        id: &str,
        mut req: SubmitCustomerRefundRequest,
        actor: &AuditActor,
    ) -> Result<CustomerRefundView> {
        req.validate()?;
        req.idempotency_key = normalize_idempotency_key(&req.idempotency_key)?.as_str().to_string();
        let submission = ReversalSubmitReplayInput {
            id: id.to_owned(),
            document_type: DocumentType::CustomerRefund,
            command_receipt: req.command_receipt(id, actor.id())?,
            actor: actor.clone(),
        };

        let process = self.clone();
        let command = submission.clone();
        let persisted = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { process.submit_customer_refund_stage(req, &command, executor).await })
            })
            .await;

        self.finish_reversal_submit(&submission, persisted).await?;
        self.customer_refund_result(
            &submission.id,
            actor,
            &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_SUBMIT,
            AccessTarget::record(&submission.id)?,
        )
        .await
        .map_err(reversal_result_read_error)
    }

    // 提交已有客户退款时，在原事务先授权并匹配收据，未重放时才校验版本、来源、定义与人员并写入。
    async fn submit_customer_refund_stage(
        &self,
        req: SubmitCustomerRefundRequest,
        submission: &ReversalSubmitReplayInput,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if self.replay_reversal_submit_stage(submission, executor).await?.is_some() {
            return Ok(());
        }

        let id = submission.id.as_str();
        let adapter = customer_refund_adapter()?;
        let mut refund = self.domain().load_customer_refund(id, executor).await?;
        conflict_if_stale_version(refund.matches_version(req.expected_version))?;
        start_customer_refund_approval(&mut refund)?;
        self.dispatch_customer_refund_start(
            refund,
            req.idempotency_key,
            req.resubmission_reason,
            adapter,
            submission.clone(),
            executor,
        )
        .await
    }

    /// 撤回客户退款审批，成功后回到草稿且 `subject_version` 不回退。
    ///
    /// 作为合同 `cancel_action`，供业务撤回与管理员受阻取消共用。
    ///
    /// `id` 为退款单主键；`req` 为撤回请求（原因必填）。返回撤回后的退款单视图。`NotFound`：退款单不存在。
    ///
    /// `ConflictError`：非审批中、已最终通过或并发冲突。
    pub async fn cancel_customer_refund_approval(
        &self,
        id: &str,
        req: CancelCustomerRefundApprovalRequest,
        actor: &AuditActor,
    ) -> Result<CustomerRefundView> {
        let process = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    process.cancel_customer_refund_approval_stage(&id, req, &actor, executor).await
                })
            })
            .await
    }

    // 撤回客户退款审批时，在原事务先重验授权，再检查精确版本和审批运行事实后写入撤回。
    async fn cancel_customer_refund_approval_stage(
        &self,
        id: &str,
        req: CancelCustomerRefundApprovalRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<CustomerRefundView> {
        self.rbac
            .identity
            .require(
                actor,
                &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_CANCEL_APPROVAL,
                AccessTarget::Operation,
                executor,
            )
            .await?;

        req.validate()?;
        let mut refund = self.domain().load_customer_refund(id, executor).await?;
        conflict_if_stale_version(refund.matches_version(req.expected_version))?;
        self.persist_cancelled_customer_refund(id, &mut refund, &req, actor, executor).await?;

        self.customer_refund_result_read(
            id,
            actor,
            &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_CANCEL_APPROVAL,
            AccessTarget::Operation,
            executor,
        )
        .await
    }
}

// 在最终通过事务内执行客户退款过账副作用并写回退款单。
//
// `refund_id` 为退款单主键；`executor` 为最终通过事务的执行器；本函数不再开启事务。成功时无返回值。退款单已过账并写回。
//
// 非审批中、原回款不存在、累计超额或仓储写入失败时返回错误。
pub(super) async fn apply_customer_refund_final_post(
    db: &Database,
    refund_id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let domain = erp_returns::service::ReturnsService::new(db.clone());
    let mut refund = domain.prepare_customer_refund_final_post(refund_id, executor).await?;
    execute_customer_refund_domain_action(
        &mut refund,
        erp_workflow::service::approval::policy::ApprovalDomainAction::CustomerRefundPost,
    )?;

    execute_refund_posting(&mut MongoRefundPosting { db, refund: &mut refund, actor }, executor).await
}

/// 客户退款最终通过后各域实际写入的固定顺序。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefundPostingStep {
    Finance,
    Refund,
    Audit,
    SalesProgress,
}
#[async_trait::async_trait]
trait RefundPostingSteps: Send {
    async fn apply(&mut self, step: RefundPostingStep, executor: &mut dyn Executor) -> Result<()>;
}
async fn execute_refund_posting(
    steps: &mut impl RefundPostingSteps,
    executor: &mut dyn Executor,
) -> Result<()> {
    for step in [
        RefundPostingStep::Finance,
        RefundPostingStep::Refund,
        RefundPostingStep::Audit,
        RefundPostingStep::SalesProgress,
    ] {
        steps.apply(step, executor).await?;
    }
    Ok(())
}
struct MongoRefundPosting<'a> {
    db: &'a Database,
    refund: &'a mut CustomerRefund,
    actor: &'a AuditActor,
}
#[async_trait::async_trait]
impl RefundPostingSteps for MongoRefundPosting<'_> {
    async fn apply(&mut self, step: RefundPostingStep, executor: &mut dyn Executor) -> Result<()> {
        let db = self.db;
        let refund = &mut *self.refund;
        let actor = self.actor;
        let actor_id = actor.id();
        match step {
            RefundPostingStep::Finance => {
                apply_customer_refund_posting(db, refund, actor_id, executor).await?;
            },
            RefundPostingStep::Refund => {
                erp_returns::service::ReturnsService::new(db.clone())
                    .persist_posted_customer_refund(refund, executor)
                    .await?;
            },
            RefundPostingStep::SalesProgress => {
                let receipt_id = erp_returns::service::ReturnsService::customer_refund_receipt_id(refund)?;
                let sales =
                    erp_finance::service::receivable::receipt_reversal::receipt_allocation_sales_order_ids(
                        db,
                        &receipt_id,
                        executor,
                    )
                    .await?;
                for sales_id in sales {
                    update_sales_order_money_progress(
                        db,
                        &SalesMoneyProgressReader::new(db.clone()),
                        executor,
                        &sales_id,
                        actor_id.to_string(),
                        None,
                    )
                    .await?;
                }
                if let Some(case_id) = refund.sales_return_case_id.as_ref() {
                    super::return_tasks::sync_sales_return_finance_tasks_on_refund(
                        db,
                        case_id.as_ref(),
                        actor_id,
                        executor,
                    )
                    .await?;
                }
            },
            RefundPostingStep::Audit => {
                let audit = actor.clone().resource_log(
                    "customer_refund.post",
                    "customer_refund",
                    refund.base.id.clone(),
                )?;
                persist_log(db, &audit, executor).await?;
            },
        }
        Ok(())
    }
}
// 在创建事务内写入退款单、绑定发布定义并登记单据。
//
// 绑定失败必须回滚业务实体，不得留下以后补流程的单据。无发布定义、人员重验失败或写入失败时返回错误。
async fn persist_created_customer_refund(
    db: &Database,
    rbac: &ReverseFlowPorts,
    refund: CustomerRefund,
    actor: AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    rbac.identity
        .require(&actor, &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_CREATE, AccessTarget::Operation, executor)
        .await?;

    let organization_id = load_customer_responsible_org_id(db, &refund.customer_id, executor).await?;
    let bind_command = BindPublishedDefinitionCommand {
        document_type: DocumentType::CustomerRefund,
        business_object_id: refund.base.id.clone(),
        business_object_version: refund.base.version,
        context: BindingRevalidationContext::new(organization_id, actor.id().to_string()),
    };
    let document =
        new_registered_document(&refund.base.id, DocumentType::CustomerRefund, refund.refund_no.clone())
            .map_err(crate::Error::from)?;
    let audit =
        actor.clone().resource_log("customer_refund.create", "customer_refund", refund.base.id.clone())?;

    persist_bound_customer_refund_document(db, rbac, document, &bind_command, &actor, executor).await?;
    erp_returns::service::ReturnsService::new(db.clone()).create_customer_refund(&refund, executor).await?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

// 查询客户往来主体作为责任组织。客户不存在或往来主体为空时返回错误。
async fn load_customer_responsible_org_id(
    db: &Database,
    customer_id: &CustomerAccountId,
    executor: &mut dyn Executor,
) -> Result<String> {
    let customer = db
        .customer_accounts()
        .find_by_id(customer_id, executor)
        .await?
        .ok_or_else(|| Error::NotFound("客户不存在".to_string()))?;
    customer_refund_responsible_org_id(customer.party_id.as_ref())
}

// 在创建退款的同一事务中重读并校验原回款事实。
//
// 原事实必须仍为调用前读取的版本且已经过账，避免为草稿、审批中或已冲正回款
// 创建无法最终执行的审批任务。
async fn validate_customer_refund_source(
    db: &Database,
    source_fact_id: &CustomerReceiptId,
    expected_version: u64,
    executor: &mut dyn Executor,
) -> Result<()> {
    let receipt = erp_finance::service::receivable::customer_refund::load_customer_refund_source(
        db,
        source_fact_id,
        executor,
    )
    .await?;
    erp_returns::service::customer_refund::ensure_customer_refund_source(
        &customer_refund_source_fact(&receipt),
        expected_version,
    )?;
    Ok(())
}

// 查询发布定义、写入绑定并持久化注册行。无发布定义或绑定失败时返回错误。
async fn persist_bound_customer_refund_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding> {
    let _ = customer_refund_object_readable(
        &bind_command.context.organization_id,
        &bind_command.context.creator_id,
    )?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    let binding = binding.ok_or_else(|| Error::Internal("客户退款单必须绑定已发布定义".to_string()))?;
    attach_published_binding(&mut document, binding.clone())?;
    db.business_documents().create(&document, executor).await?;
    Ok(binding)
}

// 在调用方事务内写入退款出账副作用。原回款不存在、累计超额或仓储失败时返回错误。
async fn apply_customer_refund_posting(
    db: &Database,
    refund: &CustomerRefund,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let original_receipt_id = erp_returns::service::ReturnsService::customer_refund_receipt_id(refund)?;
    let receipt = erp_finance::service::receivable::customer_refund::load_posted_refund_receipt(
        db,
        &original_receipt_id,
        executor,
    )
    .await?;
    erp_returns::service::ReturnsService::new(db.clone())
        .validate_customer_refund_amount(refund, &original_receipt_id, receipt.amount, executor)
        .await?;

    let target_account_id = resolve_refund_target_account_id(db, refund, executor).await?;
    erp_finance::service::receivable::customer_refund::persist_refund_offsets_and_reversals(
        db,
        &erp_finance::service::receivable::customer_refund::CustomerRefundPosting {
            refund_id: refund.base.id.clone(),
            amount: refund.amount,
            occurred_at: refund.occurred_at,
            target_account_id,
        },
        &receipt,
        actor_id,
        executor,
    )
    .await?;
    Ok(())
}

// 当客户退款绑定销售退货处理单时，定向解析该退货单对应的销售应收子账，避免多笔订单共用同一回款时盲目按 FIFO 冲销其他订单。
async fn resolve_refund_target_account_id(
    db: &Database,
    refund: &CustomerRefund,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let Some(case_id) = refund.sales_return_case_id.as_ref() else {
        return Ok(None);
    };
    let Some(case) = db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await? else {
        return Ok(None);
    };
    let accounts = db
        .receivable_accounts()
        .find_accounts_by_sales_order_id(&case.sales_order_id, executor)
        .await?;
    Ok(accounts.into_iter().next().map(|account| account.base.id))
}

// 在原读取位置解释财务实体，仅投影退款消费的版本/金额/客户/状态事实。
fn customer_refund_source_fact(
    receipt: &erp_finance::entity::receivable::CustomerReceipt,
) -> erp_returns::service::customer_refund::CustomerRefundSourceFact {
    erp_returns::service::customer_refund::CustomerRefundSourceFact {
        id: receipt.base.id.clone().into(),
        version: receipt.base.version,
        amount: receipt.amount,
        customer_id: receipt.customer_id.clone(),
        is_posted: receipt.status == CustomerReceiptStatus::Posted,
    }
}

#[cfg(test)]
mod posting_contract_tests {
    use persistence_core::ReadExecutor as TestExecutor;

    use super::*;
    struct RecordingSteps {
        executor: usize,
        calls: Vec<RefundPostingStep>,
        fail_at: Option<RefundPostingStep>,
    }
    #[async_trait::async_trait]
    impl RefundPostingSteps for RecordingSteps {
        async fn apply(&mut self, step: RefundPostingStep, executor: &mut dyn Executor) -> Result<()> {
            assert_eq!(executor as *mut dyn Executor as *mut () as usize, self.executor);
            self.calls.push(step);
            if self.fail_at == Some(step) {
                return Err(Error::ConflictError("原退款写入冲突".into()));
            }
            Ok(())
        }
    }
    #[tokio::test]
    async fn refund_finance_status_audit_keep_original_order_and_same_executor() {
        let mut executor = TestExecutor::default();
        let mut steps = RecordingSteps {
            executor: &mut executor as *mut TestExecutor as usize,
            calls: vec![],
            fail_at: None,
        };

        execute_refund_posting(&mut steps, &mut executor).await.unwrap();
        assert_eq!(
            steps.calls,
            [
                RefundPostingStep::Finance,
                RefundPostingStep::Refund,
                RefundPostingStep::Audit,
                RefundPostingStep::SalesProgress
            ]
        );
    }
    #[tokio::test]
    async fn refund_failure_stops_later_domains_with_original_error() {
        let order = [
            RefundPostingStep::Finance,
            RefundPostingStep::Refund,
            RefundPostingStep::Audit,
            RefundPostingStep::SalesProgress,
        ];

        for (index, step) in order.iter().enumerate() {
            let mut executor = TestExecutor::default();
            let mut steps = RecordingSteps {
                executor: &mut executor as *mut TestExecutor as usize,
                calls: vec![],
                fail_at: Some(*step),
            };

            assert!(
                matches!(execute_refund_posting(&mut steps,&mut executor).await,Err(Error::ConflictError(message)) if message=="原退款写入冲突")
            );
            assert_eq!(steps.calls, order[..=index]);
        }
    }
}

#[cfg(test)]
mod authorization_tests {
    use persistence_core::testing::SnapshotExecutor;

    use super::super::testing::{actor, denied, process};

    #[tokio::test]
    async fn cancellation_authorizes_before_original_versions_bindings_or_runtime_reads() {
        let process = process().await;
        for version in [1, 999] {
            let request = serde_json::from_value(
                serde_json::json!({"expected_version":version,"reason":"cancel","idempotency_key":"key"}),
            )
            .unwrap();
            denied(
                process
                    .cancel_customer_refund_approval_stage(
                        "unread-record",
                        request,
                        &actor(),
                        &mut SnapshotExecutor::default(),
                    )
                    .await,
            );
        }
    }
}

#[cfg(test)]
mod creation_authorization_tests {
    use erp_core::common::time::Instant;
    use persistence_core::testing::SnapshotExecutor;

    use super::super::testing::{actor, denied, process};

    #[tokio::test]
    async fn creation_authorizes_before_counterparty_source_or_definition_reads() {
        let process = process().await;
        let request=serde_json::from_value(serde_json::json!({
"refund_no":"RF-1","reversal_no":"RV-1","customer_id":"unread-customer","supplier_id":"unread-supplier",
"original_customer_receipt_id":"unread-receipt","original_supplier_payment_id":"unread-payment",
"reason_text":"reason","amount":"1","handled_by":"actor","reviewed_by":"reviewer","occurred_at":Instant::from_unix_secs(100)
})).unwrap();
        denied(
            process.create_customer_refund_stage(request, &actor(), &mut SnapshotExecutor::default()).await,
        );
    }
}

#[cfg(test)]
mod submission_authorization_tests {
    use persistence_core::testing::SnapshotExecutor;

    use super::super::testing::{actor, denied, process};
    use super::*;

    #[tokio::test]
    async fn submission_authorizes_before_receipt_versions_sources_definitions_or_people() {
        let process = process().await;
        let actor = actor();
        for expected_version in [1, 999] {
            let req: SubmitCustomerRefundRequest = serde_json::from_value(serde_json::json!({
                "expected_version": expected_version,
                "idempotency_key": "submit-command"
            }))
            .unwrap();
            let command = ReversalSubmitReplayInput {
                id: "unread-record".into(),
                document_type: DocumentType::CustomerRefund,
                command_receipt: req.command_receipt("unread-record", actor.id()).unwrap(),
                actor: actor.clone(),
            };
            denied(
                process.submit_customer_refund_stage(req, &command, &mut SnapshotExecutor::default()).await,
            );
        }
    }
}
