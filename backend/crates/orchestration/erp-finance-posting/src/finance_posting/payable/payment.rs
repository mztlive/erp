//! 供应商付款单查询、银行回单与过账编排。

use std::future::Future;
use std::sync::Arc;

use application_core::{AuditActor, CommandReceipt};
use erp_audit::execution::persist_log;
use erp_audit::{AuditAction, AuditActorLogs, AuditField, AuditFieldKind, BusinessEventContext};
use erp_core::ids::{PartyBankAccountId, SupplierPaymentId, WorkItemId};
use erp_finance::dto::payable::{CommitSupplierPaymentRequest, SupplierPaymentView};
use erp_finance::dto::payment_merge::{PaymentMergeCandidatesParams, PaymentMergeCandidatesView};
use erp_finance::entity::payable::{PendingPaymentAllocation, SupplierPayment, SupplierPaymentData};
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_finance::service::command_receipt::FinanceCommandReceiptService;
use erp_finance::service::payable::PaymentSettlementFacts;
use erp_supplier::{SupplierAccount, SupplierExt};
use erp_support::{FileAssetExt, FileAssetView, PendingAttachmentBatch};
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::service::approval::binding::BindPublishedDefinitionCommand;
use erp_workflow::service::approval::business_adapter::BindingRevalidationContext;
use erp_workflow::service::document_registry::{new_registered_document, persist_registered_document};
use erp_workflow::service::work_item::expected_task_version;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, NoTransaction, Transactional};
use validator::Validate;

use super::posting::post_supplier_payment;
use super::{
    PayableProcess, SupplierPaymentBankReceiptSnapshot, SupplierPaymentWithAssetsResult, payment_request,
};
use crate::finance_posting::command_recovery::{recovered_resource, recovered_view};
use crate::finance_posting::task_access::{TaskPurpose, require_entry};
use crate::{Error, FinancePostingPorts, Result};

mod receipt;

use receipt::{ensure_bank_receipt_asset, resolve_payment_receipt};

const PAYMENT_COMMIT: AuditAction = AuditAction {
    code: "supplier_payment.commit",
    resource_type: "supplier_payment",
    label: "登记并过账供应商付款",
    version: 1,
    allowed_fields: &[AuditField { code: "amount", label: "付款金额", kind: AuditFieldKind::Amount }],
};

impl PayableProcess {
    /// 旧应付直付入口应在上传回单前调用并返回冲突，不受理付款。实际付款只能从已批准的采购付款申请办理。
    pub fn reject_client_payment() -> Result<SupplierPaymentView> {
        Err(Error::ConflictError(
            crate::errors::messages::finance_posting::REJECT_CLIENT_PAYMENT_PROCUREMENT_PAYABLE_CONFLICT
                .into(),
        ))
    }

    /// 旧应付合并直付查询固定返回冲突，不读取筛选条件或候选任务；请从已批准的采购付款申请办理。
    pub async fn payment_merge_candidates(
        &self,
        _params: PaymentMergeCandidatesParams,
        _actor: &AuditActor,
    ) -> Result<PaymentMergeCandidatesView> {
        Err(Error::ConflictError(
            crate::errors::messages::finance_posting::PROCUREMENT_PAYABLE_CONFLICT.into(),
        ))
    }

    /// 读取付款单归属的银行回单元数据，并记录受控预览审计。
    ///
    /// 完整对象资格、付款引用和文件资产在同一事务 Executor 读取，资格通过后记录敏感预览审计；实际对象字节由 HTTP 层在事务外读取。
    ///
    /// 返回已通过资格校验并完成预览审计的回单快照。完整读取资格不通过、付款单或回单引用或文件资产不存在，以及审计写入失败时返回错误。
    pub async fn supplier_payment_bank_receipt(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<SupplierPaymentBankReceiptSnapshot> {
        let snapshot = self.bank_receipt_snapshot(id, actor).await?;

        let audit = actor.clone().resource_log(
            "supplier_payment.bank_receipt.preview",
            "supplier_payment",
            id.to_string(),
        )?;
        persist_log(&self.db, &audit, &mut NoTransaction).await?;
        Ok(snapshot)
    }

    /// 在对象字节读取后重验付款引用与银行回单治理事实。
    ///
    /// 本方法在新的事务 Executor 内读取当前完整资格、付款和文件元数据，不复用授权或治理缓存，不重复审计；对象缓存命中使用同一重验入口。
    ///
    /// `id` 为当前请求的付款单身份；`actor` 为当前已认证操作人，重新读取其当前完整对象资格；`expected` 为已通过初始完整对象读取与审计的回单快照。
    ///
    /// 引用、版本、对象键、指纹、扫描和销毁状态均保持一致时返回成功。引用缺失、元数据读取失败或治理事实发生变化时拒绝返回对象字节。
    pub async fn revalidate_supplier_payment_bank_receipt(
        &self,
        id: &str,
        actor: &AuditActor,
        expected: &SupplierPaymentBankReceiptSnapshot,
    ) -> Result<()> {
        let current = self.bank_receipt_snapshot(id, actor).await?;
        if current.qualification != expected.qualification {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::READ_CHANGED.to_string(),
            ));
        }
        if current.asset != expected.asset {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::CURRENT_ASSET_EXPECTED_CONFLICT.to_string(),
            ));
        }
        Ok(())
    }

    // 同一事务中取得完整来源读取资格、付款直接引用和当前文件治理元数据。
    async fn bank_receipt_snapshot(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<SupplierPaymentBankReceiptSnapshot> {
        let db = self.db.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        let funds = self.authorization_rbac.funds.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let qualification =
                        funds.supplier_payment_full_read_qualification(&id, &actor, executor).await?;

                    let payment =
                        db.supplier_payments().find_by_id(&id, executor).await?.ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::finance_posting::SUPPLIER_PAYMENT_ORDER_NOT_FOUND
                                    .to_string(),
                            )
                        })?;
                    let asset_id = payment.require_bank_receipt()?;

                    let asset =
                        db.file_assets().find_by_id(asset_id.as_ref(), executor).await?.ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::finance_posting::BANK_RECEIPT_SNAPSHOT_NOT_FOUND
                                    .to_string(),
                            )
                        })?;
                    Ok(SupplierPaymentBankReceiptSnapshot {
                        asset: FileAssetView::from(asset),
                        qualification,
                    })
                })
            })
            .await
    }
    /// 指定出纳从单份已批准的采购付款申请登记实际付款。路径申请须与请求一致；
    /// 首办按申请、任务和账户版本及逐分录分配校验，并在同一事务登记付款和本批新上传的回单。
    /// 未批准、额度不足、来源变化、非指定出纳或首办引用已有资产时拒绝。
    ///
    /// 按原幂等键和原载荷查证付款回执；重放不要求新回单。详情按原任务与冻结依据重新授权，
    /// 结果把详情读取与本批回单的提交状态分开，已确认提交后的回读失败不得触发文件删除。
    pub async fn commit_purchase_payment_request_with_assets(
        &self,
        id: &str,
        req: CommitSupplierPaymentRequest,
        pending_assets: Arc<dyn PendingAttachmentBatch>,
        actor: &AuditActor,
    ) -> Result<SupplierPaymentWithAssetsResult> {
        if req.payment_request_id != id {
            return Err(Error::ValidationError(
                crate::errors::messages::finance_posting::SUBMISSION_PAYMENT_INVALID.into(),
            ));
        }
        if !req.additional_work_items.is_empty() {
            return Err(Error::ValidationError(
                crate::errors::messages::finance_posting::PAYMENT_INVALID.into(),
            ));
        }
        req.validate()?;

        let command_receipt = CommandReceipt::from_payload(
            "supplier-payment-commit-",
            actor.id(),
            "supplier_payment.commit",
            "supplier_payment",
            &req.idempotency_key,
            &req,
        )?;
        let authority = PaymentResultAuthority {
            request_id: id.to_owned(),
            work_item_id: req.work_item_id.clone(),
            actor: actor.clone(),
        };
        let has_pending_assets = !pending_assets.is_empty();
        let transaction = SupplierPaymentCommand {
            db: self.db.clone(),
            rbac: self.authorization_rbac.clone(),
            req,
            pending_assets,
            actor: actor.clone(),
            command_receipt: command_receipt.clone(),
        };

        let result = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| Box::pin(transaction.execute(executor)))
            .await;

        self.committed_payment_view(result, &command_receipt, has_pending_assets, &authority).await
    }

    // 写事务返回后，必要时用原命令查财务回执，再以原申请和任务回读详情。
    // 回读失败不抹掉本批回单的提交状态；未知提交下查证失败仍保留首次错误。
    async fn committed_payment_view(
        &self,
        transaction_result: Result<(SupplierPayment, bool)>,
        command_receipt: &CommandReceipt,
        has_pending_assets: bool,
        authority: &PaymentResultAuthority,
    ) -> Result<SupplierPaymentWithAssetsResult> {
        let (payment, fresh) = match transaction_result {
            Ok(payment) => payment,
            Err(error) => {
                let assets_may_be_committed = matches!(&error, Error::OutcomeUnknown(_));
                let recovered = FinanceCommandReceiptService::new(self.db.clone())
                    .committed_resource_id(command_receipt, &mut NoTransaction)
                    .await;
                let recovered = recovered_resource(error, recovered.map_err(Error::from))?;

                return Ok(read_payment_result(
                    self.authorized_payment_detail(&recovered.id, authority),
                    has_pending_assets && assets_may_be_committed,
                    recovered.original_unknown,
                )
                .await);
            },
        };

        Ok(read_payment_result(
            self.authorized_payment_detail(&payment.base.id, authority),
            has_pending_assets && fresh,
            None,
        )
        .await)
    }

    async fn authorized_payment_detail(
        &self,
        id: &str,
        authority: &PaymentResultAuthority,
    ) -> Result<SupplierPaymentView> {
        let db = self.db.clone();
        let rbac = self.authorization_rbac.clone();
        let read = self.read();
        let id = id.to_owned();
        let authority = authority.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let payment =
                        db.supplier_payments().find_by_id(&id, executor).await?.ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::finance_posting::PAYMENT_RESULT_NOT_FOUND.into(),
                            )
                        })?;
                    payment_request::execution::authorize_payment_result(
                        &db,
                        &rbac,
                        &authority.request_id,
                        &authority.work_item_id,
                        &payment,
                        &authority.actor,
                        executor,
                    )
                    .await?;

                    read.supplier_payment_detail_with_executor(&id, executor).await.map_err(Error::from)
                })
            })
            .await
    }
}

// 回读付款详情，同时保留已确定的附件提交状态和首次未知提交错误。
async fn read_payment_result<E>(
    view: impl Future<Output = std::result::Result<SupplierPaymentView, E>>,
    assets_committed: bool,
    original_unknown: Option<Error>,
) -> SupplierPaymentWithAssetsResult
where
    Error: From<E>,
{
    SupplierPaymentWithAssetsResult {
        view: recovered_view(view.await.map_err(Error::from), original_unknown),
        assets_committed,
    }
}

#[derive(Clone)]
struct PaymentResultAuthority {
    request_id: String,
    work_item_id: WorkItemId,
    actor: AuditActor,
}

/// 收据已完成重放检查后，本次付款的强类型事务输入。
struct PreparedSupplierPayment {
    payment: SupplierPayment,
    allocations: Vec<PendingPaymentAllocation>,
    work_item_id: WorkItemId,
    expected_task_version: u64,
    payment_request_id: String,
    expected_request_version: u64,
    expected_payee_bank_account_id: PartyBankAccountId,
    expected_payee_bank_account_version: u64,
}

impl PreparedSupplierPayment {
    // 按本次上传临时引用、任务版本、付款与分配次序构造事务输入。
    fn prepare(
        mut req: CommitSupplierPaymentRequest,
        pending_assets: &dyn PendingAttachmentBatch,
        created_by: &str,
    ) -> Result<Self> {
        resolve_payment_receipt(&mut req, pending_assets)?;
        let expected_task_version = expected_task_version(&req.expected_task_version)?;

        let expected_payee_bank_account_id =
            PartyBankAccountId::new(req.expected_payee_bank_account_id.trim());
        req.payment.validate()?;
        let allocations = req.pending_allocations()?;
        let payment = SupplierPayment::new(
            SupplierPaymentId::new(next_id()),
            SupplierPaymentData {
                payment_no: req.payment.payment_no,
                supplier_id: req.payment.supplier_id,
                payee_bank_account_id: expected_payee_bank_account_id.clone(),
                paid_at: req.payment.paid_at,
                amount: req.payment.amount,
                bank_reference: req.payment.bank_reference,
                bank_receipt_asset_id: req.payment.bank_receipt_asset_id,
            },
            created_by,
        )?;
        Ok(Self {
            payment,
            allocations,
            work_item_id: req.work_item_id,
            expected_task_version,
            payment_request_id: req.payment_request_id,
            expected_request_version: req.expected_request_version,
            expected_payee_bank_account_id,
            expected_payee_bank_account_version: req.expected_payee_bank_account_version,
        })
    }
}

/// 原始命令在授权及回执检查后才解析本次上传。
struct SupplierPaymentCommand {
    db: Database,
    rbac: FinancePostingPorts,
    req: CommitSupplierPaymentRequest,
    pending_assets: Arc<dyn PendingAttachmentBatch>,
    actor: AuditActor,
    command_receipt: CommandReceipt,
}

impl SupplierPaymentCommand {
    // 先重验当前指定任务资格；重放不解析或消费本次上传。
    async fn execute(self, executor: &mut dyn Executor) -> Result<(SupplierPayment, bool)> {
        require_entry(
            &self.db,
            &self.rbac,
            &self.actor,
            &self.req.work_item_id,
            TaskPurpose::Payment,
            executor,
        )
        .await?;

        let receipts = FinanceCommandReceiptService::new(self.db.clone());
        if let Some(id) = receipts.committed_resource_id(&self.command_receipt, executor).await? {
            let payment = self.db.supplier_payments().find_by_id(&id, executor).await?.ok_or_else(|| {
                Error::Internal(crate::errors::messages::finance_posting::PAYMENT_COMMAND_NOT_FOUND.into())
            })?;
            return Ok((payment, false));
        }

        SupplierPaymentTransaction {
            prepared: PreparedSupplierPayment::prepare(
                self.req,
                self.pending_assets.as_ref(),
                self.actor.id(),
            )?,
            db: self.db,
            rbac: self.rbac,
            pending_assets: self.pending_assets,
            actor: self.actor,
            command_receipt: self.command_receipt,
        }
        .execute(executor)
        .await
    }
}

/// 所有权事务内付款命令、授权读取与附件登记的固定装配。
struct SupplierPaymentTransaction {
    db: Database,
    rbac: FinancePostingPorts,
    prepared: PreparedSupplierPayment,
    pending_assets: Arc<dyn PendingAttachmentBatch>,
    actor: AuditActor,
    command_receipt: CommandReceipt,
}

impl SupplierPaymentTransaction {
    // 在同一 Executor 按原首错顺序完成注册、资产、账户占用、任务和过账。
    async fn execute(mut self, executor: &mut dyn Executor) -> Result<(SupplierPayment, bool)> {
        let receipts = FinanceCommandReceiptService::new(self.db.clone());
        let context = BusinessEventContext::new(self.actor.clone(), PAYMENT_COMMIT)?
            .with_command_id(Some(self.command_receipt.id().to_string()))?;

        let request = payment_request::load(&self.db, &self.prepared.payment_request_id, executor).await?;
        let recipient = request.payee_account.as_ref().ok_or_else(|| {
            Error::ConflictError(crate::errors::messages::finance_posting::COLLECTION_ACCOUNT_MISSING.into())
        })?;
        if recipient.account_id != self.prepared.expected_payee_bank_account_id.as_ref()
            || recipient.version != self.prepared.expected_payee_bank_account_version
        {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::COLLECTION_ACCOUNT_CONFLICT.into(),
            ));
        }

        let supplier = self.load_supplier(executor).await?;
        self.persist_document(&supplier, executor).await?;
        self.persist_payment(executor).await?;
        self.finish_payment(&context, executor).await?;

        receipts
            .save_resource(
                &self.command_receipt,
                self.prepared.payment.base.id.clone(),
                context.event_id().to_string(),
                executor,
            )
            .await?;
        Ok((self.prepared.payment, true))
    }

    // 保持付款任务记录、财务过账及单次业务事件的原执行顺序。
    async fn finish_payment(
        &mut self,
        context: &BusinessEventContext,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let facts = payment_request::execution::record_payment_execution(
            &self.db,
            &self.rbac,
            payment_request::execution::PaymentRequestExecutionInput {
                request_id: &self.prepared.payment_request_id,
                version: self.prepared.expected_request_version,
                task_id: &self.prepared.work_item_id,
                task_version: self.prepared.expected_task_version,
                payment: &mut self.prepared.payment,
                allocations: &self.prepared.allocations,
                actor: &self.actor,
            },
            executor,
        )
        .await?;

        post_supplier_payment(
            &self.db,
            &mut self.prepared.payment,
            &self.prepared.allocations,
            PaymentSettlementFacts::new(&facts.entries, &facts.accounts),
            context,
            &self.actor,
            executor,
        )
        .await?;

        payment_request::execution::sync_task(&self.db, &self.prepared.payment_request_id, executor).await?;
        Ok(())
    }

    // 保持付款单号冲突先于供应商缺失的读取错误次序。
    async fn load_supplier(&self, executor: &mut dyn Executor) -> Result<SupplierAccount> {
        if self
            .db
            .supplier_payments()
            .find_by_payment_no(&self.prepared.payment.payment_no, executor)
            .await?
            .is_some()
        {
            return Err(Error::ConflictError(
                crate::errors::messages::finance_posting::PAYMENT_ORDER_DUPLICATE.to_string(),
            ));
        }

        self.db
            .supplier_accounts()
            .find_by_id(self.prepared.payment.supplier_id.as_ref(), executor)
            .await?
            .ok_or_else(|| {
                Error::NotFound(crate::errors::messages::finance_posting::SUPPLIER_NOT_FOUND.to_string())
            })
    }

    // 在同一阶段已读取的供应商主体上校验 NO_APPROVAL 并登记付款单据。
    async fn persist_document(&self, supplier: &SupplierAccount, executor: &mut dyn Executor) -> Result<()> {
        let payment = &self.prepared.payment;
        let bind_command = BindPublishedDefinitionCommand {
            document_type: DocumentType::SupplierPayment,
            business_object_id: payment.base.id.clone(),
            business_object_version: payment.base.version,
            context: BindingRevalidationContext::new(
                supplier.party_id.to_string(),
                self.actor.id().to_string(),
            ),
        };
        let document = new_registered_document(
            &payment.base.id,
            DocumentType::SupplierPayment,
            payment.payment_no.clone(),
        )
        .map_err(crate::Error::from)?;
        persist_unbound_supplier_payment_document(
            &self.db,
            &self.rbac,
            document,
            &bind_command,
            &self.actor,
            executor,
        )
        .await
    }

    // 同一事务登记本批次资产、校验回单证据并创建付款，完整命令统一记录一次事件。
    async fn persist_payment(&self, executor: &mut dyn Executor) -> Result<()> {
        let payment = &self.prepared.payment;
        self.pending_assets.persist(&self.db, executor).await?;
        ensure_bank_receipt_asset(&self.db, payment.require_bank_receipt()?, &self.pending_assets, executor)
            .await?;

        self.db.supplier_payments().create(payment, executor).await?;
        Ok(())
    }
}

// 证明供应商付款为无审批单据并持久化未绑定注册行。政策不是 `NO_APPROVAL`、绑定端口意外返回定义或注册写入失败时返回错误。
async fn persist_unbound_supplier_payment_document(
    db: &Database,
    rbac: &FinancePostingPorts,
    document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    if binding.is_some() || document.approval_binding.is_some() {
        return Err(Error::Internal(
            crate::errors::messages::finance_posting::SUPPLIER_PAYMENT_DISALLOWED.to_string(),
        ));
    }
    persist_registered_document(db, &document, executor).await.map_err(crate::Error::from)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use erp_core::common::time::Instant;
    use erp_core::money::Amount;
    use erp_finance::entity::payable::SupplierPaymentStatus;
    use erp_read_models::Error as ReadError;
    use mongodb::error::Error as MongoError;
    use persistence_core::Error as PersistenceError;

    use super::{Error, SupplierPaymentView, read_payment_result};

    fn payment_view() -> SupplierPaymentView {
        SupplierPaymentView {
            id: "payment-1".into(),
            payment_no: "PAY-1".into(),
            status: SupplierPaymentStatus::Posted,
            supplier_id: "supplier-1".into(),
            supplier_no: None,
            supplier_name: None,
            payment_recipient: None,
            paid_at: Instant::from_unix_secs(1),
            amount: Amount::zero(),
            reversed_amount: Amount::zero(),
            effective_amount: Amount::zero(),
            bank_reference: None,
            bank_receipt: None,
            version: 1,
            created_at: 1,
            allocated_total: Amount::zero(),
            unallocated_amount: Amount::zero(),
            allocations: Vec::new(),
            related_reversals: Vec::new(),
        }
    }

    fn unknown() -> Error {
        Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(MongoError::custom("original unknown")))
    }

    #[tokio::test]
    async fn committed_detail_database_failure_preserves_registered_assets_and_error() {
        let read_count = Cell::new(0);
        let result = read_payment_result(
            async {
                read_count.set(read_count.get() + 1);
                Err(ReadError::RepositoryError(PersistenceError::DatabaseError(MongoError::custom(
                    "detail read timeout",
                ))))
            },
            true,
            None,
        )
        .await;

        assert_eq!(read_count.get(), 1);
        assert!(result.assets_committed);
        let Err(Error::RepositoryError(PersistenceError::DatabaseError(source))) = result.view else {
            panic!("提交后读取失败必须保留普通数据库错误");
        };
        assert_eq!(source.get_custom::<&'static str>(), Some(&"detail read timeout"));
    }

    #[tokio::test]
    async fn replayed_detail_failure_preserves_unused_upload_status_and_read_error() {
        let result =
            read_payment_result(async { Err(ReadError::NotFound("原付款详情暂不可读".into())) }, false, None)
                .await;

        assert!(!result.assets_committed);
        assert!(matches!(result.view, Err(Error::NotFound(message)) if message == "原付款详情暂不可读"));
    }

    #[tokio::test]
    async fn committed_result_qualification_loss_preserves_registered_receipt() {
        let result = read_payment_result(
            async { Err(Error::Forbidden("当前付款结果读取资格已撤销".into())) },
            true,
            None,
        )
        .await;
        assert!(result.assets_committed);
        assert!(matches!(result.view, Err(Error::Forbidden(_))));
    }

    #[tokio::test]
    async fn recovered_unknown_detail_failure_preserves_assets_and_original_unknown_source() {
        let result = read_payment_result(
            async { Err(ReadError::Internal("新的详情读取错误".into())) },
            true,
            Some(unknown()),
        )
        .await;

        assert!(result.assets_committed);
        let Err(Error::OutcomeUnknown(PersistenceError::CommitOutcomeUnknown(source))) = result.view else {
            panic!("未知提交恢复后的读取失败必须保留原未知错误");
        };
        assert_eq!(source.get_custom::<&'static str>(), Some(&"original unknown"));
    }

    #[tokio::test]
    async fn successful_detail_read_preserves_view_for_committed_and_replayed_payments() {
        for assets_committed in [true, false] {
            let expected = payment_view();
            let result =
                read_payment_result(async { Ok::<_, ReadError>(expected.clone()) }, assets_committed, None)
                    .await;

            assert_eq!(result.assets_committed, assets_committed);
            assert_eq!(result.view.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn recovered_unknown_detail_success_returns_confirmed_view_and_keeps_assets() {
        let expected = payment_view();
        let result =
            read_payment_result(async { Ok::<_, ReadError>(expected.clone()) }, true, Some(unknown())).await;

        assert!(result.assets_committed);
        assert_eq!(result.view.unwrap(), expected);
    }
}

#[cfg(test)]
mod legacy_upload_tests {
    use super::{Error, PayableProcess};

    #[test]
    fn legacy_payment_rejects_before_request_or_file_storage_is_needed() {
        assert!(matches!(
            PayableProcess::reject_client_payment(),
            Err(Error::ConflictError(reason)) if reason == "旧采购应付直付入口已停止，请从已批准付款申请登记付款"
        ));
    }
}
