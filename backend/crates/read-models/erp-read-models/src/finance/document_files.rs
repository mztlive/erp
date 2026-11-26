//! 业务单据关联的财务文件；仅返回文件展示字段，存储位置不进入业务响应。

use std::sync::Arc;

use erp_identity::AuthorizationService;
mod attachments;
mod fulfillment_payment;
mod sales_read;
use std::collections::{BTreeMap, BTreeSet};

use application_core::AuditActor;
pub use attachments::financial_document_files;
use erp_core::ids::{BusinessDocumentId, PurchaseOrderId, ReceivableAccountId};
use erp_core::money::Amount;
use erp_finance::entity::payable::PaymentAllocation;
use erp_finance::entity::receivable::{InvoiceDirection, InvoiceStatus};
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_fulfillment::repository::FulfillmentExt;
use erp_support::repository::prelude::*;
use erp_support::{FileAsset, FileAssetExt, SecurityScanStatus};
use erp_workflow::WorkItemType;
pub use fulfillment_payment::{FulfillmentPaymentView, FulfillmentRequestView};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde::Serialize;

use super::purchase_payments::payment_records;
use crate::ports::work_item_authorization::WorkItemAuthorizationReadPort;
use crate::{Error, Result};

/// 业务文件列表中的安全展示字段。
#[derive(Debug, Clone, Serialize)]
pub struct FinancialFileView {
    /// 所属发票或付款单身份。
    pub document_id: String,
    /// 财务业务单号。
    pub document_no: String,
    /// 用于精准匹配文件的内部引用，不提供通用资产访问资格。
    pub file_asset_id: String,
    /// 用户文件名。
    pub file_name: String,
    /// 内容类型。
    pub content_type: String,
    /// 文件大小。
    pub byte_size: u64,
}

impl FinancialFileView {
    // 装配财务关联文件时，只从财务来源关系及文件展示字段构造响应。
    pub(super) fn new(document_id: String, document_no: String, file: FileAsset) -> Self {
        Self {
            document_id,
            document_no,
            file_asset_id: file.base.id,
            file_name: file.file_name,
            content_type: file.content_type,
            byte_size: file.byte_size,
        }
    }
}

/// 从已授权业务来源读取财务文件的组合服务。
#[derive(Clone)]
pub struct BusinessFinanceFiles {
    db: Database,
    rbac: Arc<AuthorizationService>,
}

impl BusinessFinanceFiles {
    /// 装配财务关联文件时，接入数据库及当前销售范围授权源。
    ///
    /// # 参数
    /// `db` 为各域事实源，`rbac` 为权限服务。
    ///
    /// # 返回
    /// 返回无授权缓存的读取服务。
    pub fn new(db: Database, rbac: Arc<AuthorizationService>) -> Self {
        Self { db, rbac }
    }

    /// 读取财务关联文件时，在同一事务证明销售单详情资格并读取该单的已登记发票附件。
    ///
    /// # 参数
    /// `actor` 为当前账号，`sales_id` 为来源销售单。
    ///
    /// # 返回
    /// 返回本单发票文件，不包含整张发票金额或其他单据分配。
    ///
    /// # 错误
    /// 来源不可见或关联事实读取失败时拒绝。
    pub async fn sales(&self, actor: &AuditActor, sales_id: &str) -> Result<Vec<FinancialFileView>> {
        let this = self.clone();
        let actor = actor.clone();
        let sales_id = sales_id.to_string();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { sales_read::read(&this, &actor, &sales_id, executor).await })
            })
            .await
    }

    // 沿应收子账与有效发票分配取得文件，禁止按客户或往来主体扩大范围。
    async fn sales_files(
        &self,
        sales_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinancialFileView>> {
        let accounts =
            self.db.receivable_accounts().find_accounts_by_sales_order_id(sales_id, executor).await?;
        let ids = accounts.iter().map(|a| ReceivableAccountId::new(&a.base.id)).collect::<Vec<_>>();
        let allocations =
            self.db.sales_invoice_allocations().find_allocations_by_accounts(&ids, executor).await?;
        let invoice_ids = allocations
            .into_iter()
            .map(|a| a.invoice_id.to_string())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let invoices = self.db.invoices().find_invoices_by_ids(&invoice_ids, executor).await?;

        let mut result = Vec::new();
        let mut seen_assets = BTreeSet::new();
        for invoice in invoices.into_iter().filter(|i| {
            i.invoice_direction == InvoiceDirection::Sales && published_invoice(i.stable.status())
        }) {
            let attachments = self
                .db
                .document_attachments()
                .list_by_document(&BusinessDocumentId::new(&invoice.base.id), executor)
                .await?;
            let ids = attachments.into_iter().map(|a| a.file_asset_id).collect::<Vec<_>>();
            for file in self.db.file_assets().find_by_ids(&ids, executor).await? {
                if readable_file(&file) && seen_assets.insert(file.base.id.clone()) {
                    result.push(FinancialFileView::new(
                        invoice.base.id.clone(),
                        invoice.invoice_no.clone().unwrap_or_else(|| "附件登记".into()),
                        file,
                    ));
                }
            }
        }
        Ok(result)
    }

    /// 准备财务关联文件时，在原快照内授权履约任务，再读取真实采购来源已付款的银行回单。
    ///
    /// # 参数
    /// `actor`、`task_id` 为当前账号与正式任务，`auth` 为共享工作流授权端口。
    ///
    /// # 返回
    /// 返回该采购来源关联的银行回单。
    ///
    /// # 错误
    /// 无任务资格、非采购履约对象、缺失来源、凭证失效或读取失败时拒绝。
    pub async fn fulfillment(
        &self,
        actor: &AuditActor,
        task_id: &str,
        auth: Arc<dyn WorkItemAuthorizationReadPort>,
    ) -> Result<Vec<FinancialFileView>> {
        let this = self.clone();
        let actor = actor.clone();
        let task_id = task_id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    this.fulfillment_files_read(&actor, &task_id, auth.as_ref(), executor).await
                })
            })
            .await
    }

    // 处理财务关联文件时，授权、真实来源与回单补齐共用原阶段，交付前验证原任务凭证。
    async fn fulfillment_files_read(
        &self,
        actor: &AuditActor,
        task_id: &str,
        auth: &dyn WorkItemAuthorizationReadPort,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinancialFileView>> {
        if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
            return Err(Error::ValidationError("暂时无法查看履约回单，请从原履约单据重新打开".into()));
        }

        let (task, access) = auth.authorize(task_id, actor, executor).await?;
        if task.work_item_type != WorkItemType::FulfillmentOperation {
            return Err(Error::NotFound("采购履约任务不存在或无权查看".into()));
        }

        let purchase_id =
            self.purchase_source(&task.business_object_type, &task.business_object_id, executor).await?;
        let files = self.payment_files(&purchase_id, executor).await?;

        self.rbac.validate(&access, executor).await?;
        Ok(files)
    }

    // 处理财务关联文件时，强类型履约来源只允许采购入库、供应商直发、电子交付与服务履约。
    async fn purchase_source(
        &self,
        kind: &str,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<PurchaseOrderId> {
        let missing = || Error::NotFound("采购履约来源不存在".into());
        match kind {
            "purchase_receipt" => Ok(self
                .db
                .purchase_receipts()
                .find_by_id(id, executor)
                .await?
                .ok_or_else(missing)?
                .purchase_order_id),
            "delivery" => self
                .db
                .deliveries()
                .find_by_id(id, executor)
                .await?
                .ok_or_else(missing)?
                .purchase_order_id
                .ok_or_else(missing),
            "electronic_delivery" => Ok(self
                .db
                .electronic_deliveries()
                .find_by_id(id, executor)
                .await?
                .ok_or_else(missing)?
                .purchase_order_id),
            "service_fulfillment" => Ok(self
                .db
                .service_fulfillments()
                .find_by_id(id, executor)
                .await?
                .ok_or_else(missing)?
                .purchase_order_id),
            _ => Err(missing()),
        }
    }

    // 处理财务关联文件时，精确沿采购应付分录、核销分配和付款单读取回单，去重后支持多笔付款。
    async fn payment_files(
        &self,
        purchase_id: &PurchaseOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<FinancialFileView>> {
        let mut seen_assets = BTreeSet::new();
        Ok(payment_records(&self.db, purchase_id, executor)
            .await?
            .into_iter()
            .filter_map(|row| row.receipt)
            .filter(|file| seen_assets.insert(file.file_asset_id.clone()))
            .collect())
    }
}

// 处理财务关联文件时，正式发票包含已登记票及已由红票冲销的原票；草稿没有下载资格。
pub(crate) fn published_invoice(status: InvoiceStatus) -> bool {
    matches!(status, InvoiceStatus::Registered | InvoiceStatus::RedInvoiced)
}

// 处理财务关联文件时，列表与下载同时关闭被销毁、隔离或无有效内容的文件。
pub(super) fn readable_file(file: &FileAsset) -> bool {
    file.destroyed_at.is_none()
        && file.byte_size > 0
        && !matches!(
            file.security_scan_status,
            SecurityScanStatus::Rejected | SecurityScanStatus::Quarantined
        )
        && matches!(file.content_type.as_str(), "application/pdf" | "image/jpeg" | "image/png" | "image/webp")
}

// 计算财务关联文件金额时，仅给出在本采购应付上仍有正向净核销额的付款，全部冲减不能保留下载资格。
pub(super) fn effective_payment_totals(allocations: &[PaymentAllocation]) -> BTreeMap<String, Amount> {
    let mut totals = BTreeMap::new();
    for row in allocations {
        let Some(payment_id) = row.source.supplier_payment_id() else { continue };
        let total = totals.entry(payment_id.to_string()).or_insert_with(Amount::zero);
        *total = row.allocation_action.apply_to_net(*total, row.allocated_amount);
    }
    totals.into_iter().filter(|(_, amount)| *amount > Amount::zero()).collect()
}

/// 应用财务关联文件筛选时，对下载请求按所属财务单和文件双键精确匹配，禁止跨单或替换资产。
///
/// # 参数
/// * `files` - 当前财务单可见文件。
/// * `document_id` - 所属财务单身份。
/// * `asset_id` - 指定文件时必须同时命中；为空则只按财务单匹配。
///
/// # 返回
/// 返回第一笔同时命中的文件视图。
///
/// # 错误
/// 没有同时命中财务单和文件时返回 `NotFound`。
pub fn matching_file<'a>(
    files: &'a [FinancialFileView],
    document_id: &str,
    asset_id: Option<&str>,
) -> Result<&'a FinancialFileView> {
    files
        .iter()
        .find(|file| file.document_id == document_id && asset_id.is_none_or(|id| file.file_asset_id == id))
        .ok_or_else(|| Error::NotFound("财务文件不存在或无权下载".into()))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use async_trait::async_trait;
    use erp_core::AccountKind;
    use erp_identity::CompiledAccess;
    use erp_identity::testing::unavailable_authorization;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;
    use crate::ports::work_item_authorization::AuthorizedTaskFact;

    struct DeniedTask {
        executors: Mutex<Vec<usize>>,
    }

    #[async_trait]
    impl WorkItemAuthorizationReadPort for DeniedTask {
        async fn authorize(
            &self,
            id: &str,
            actor: &AuditActor,
            executor: &mut dyn Executor,
        ) -> erp_workflow::Result<(AuthorizedTaskFact, CompiledAccess)> {
            assert_eq!(id, "task");
            assert_eq!(actor.id(), "actor");
            assert!(executor.boundary().is_some_and(|boundary| boundary.is_snapshot()));
            self.executors.lock().unwrap().push(executor as *mut dyn Executor as *mut () as usize);
            Err(erp_workflow::Error::Forbidden("无履约任务资格".into()))
        }
    }

    #[tokio::test]
    async fn fulfillment_receipts_require_original_snapshot_authorization_before_source_or_files() {
        let db = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("fulfillment_receipt_authorization");
        let service = BusinessFinanceFiles::new(db, unavailable_authorization());
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);
        let auth = DeniedTask { executors: Mutex::new(vec![]) };

        let result =
            service.fulfillment_files_read(&actor, "task", &auth, &mut ReadExecutor::default()).await;
        assert!(matches!(
            result,
            Err(Error::ValidationError(reason)) if reason == "暂时无法查看履约回单，请从原履约单据重新打开"
        ));
        assert!(auth.executors.lock().unwrap().is_empty());

        let mut executor = SnapshotExecutor::default();
        let pointer = &mut executor as *mut SnapshotExecutor as usize;
        let result = service.fulfillment_files_read(&actor, "task", &auth, &mut executor).await;
        assert!(matches!(result, Err(Error::Forbidden(reason)) if reason == "无履约任务资格"));
        assert_eq!(*auth.executors.lock().unwrap(), [pointer]);
    }

    #[test]
    fn download_match_never_accepts_another_document_or_asset() {
        let files = vec![FinancialFileView {
            document_id: "invoice-a".into(),
            document_no: "INV-1".into(),
            file_asset_id: "asset-a".into(),
            file_name: "发票.pdf".into(),
            content_type: "application/pdf".into(),
            byte_size: 12,
        }];
        assert!(matching_file(&files, "invoice-a", Some("asset-a")).is_ok());
        assert!(matching_file(&files, "invoice-b", Some("asset-a")).is_err());
        assert!(matching_file(&files, "invoice-a", Some("asset-b")).is_err());
        assert!(matching_file(&[], "invoice-a", None).is_err());
    }

    #[test]
    fn only_positive_net_payment_allocations_keep_the_source_relation() {
        use erp_core::common::time::Instant;
        use erp_core::ids::{PayableEntryId, PaymentAllocationId, SupplierPaymentId};
        use erp_finance::entity::payable::{
            AllocationAction, PaymentAllocationData, PaymentAllocationSource,
        };

        let allocation = |payment: &str, action, amount: &str| {
            PaymentAllocation::new(
                PaymentAllocationId::new("a"),
                PaymentAllocationData {
                    source: SupplierPaymentId::new(payment).into(),
                    payable_entry_id: PayableEntryId::new("entry"),
                    allocation_seq: 1,
                    allocation_action: action,
                    allocated_amount: amount.parse().unwrap(),
                    allocated_at: Instant::now(),
                    reverses_allocation_id: (action == AllocationAction::Reverse)
                        .then(|| PaymentAllocationId::new("original")),
                },
            )
            .unwrap()
        };
        let mut deposit_usage = allocation("deposit", AllocationAction::Apply, "500");
        deposit_usage.source = PaymentAllocationSource::deposit_usage("usage").unwrap();
        let rows = [
            allocation("positive", AllocationAction::Apply, "10"),
            allocation("positive", AllocationAction::Reverse, "3"),
            allocation("another", AllocationAction::Apply, "2.35"),
            allocation("another", AllocationAction::Apply, "0.65"),
            allocation("reversed", AllocationAction::Apply, "5"),
            allocation("reversed", AllocationAction::Reverse, "5"),
            deposit_usage,
        ];

        assert_eq!(
            effective_payment_totals(&rows),
            BTreeMap::from([
                ("positive".to_string(), "7".parse().unwrap()),
                ("another".to_string(), "3".parse().unwrap())
            ])
        );
        assert!(effective_payment_totals(&[]).is_empty());
    }

    #[test]
    fn governance_closes_destroyed_rejected_quarantined_or_empty_files() {
        use erp_core::common::time::Instant;
        use erp_core::ids::FileAssetId;
        use erp_support::{RegisterFileAssetRequest, RetentionClass, SensitivityClass};
        let request = RegisterFileAssetRequest {
            storage_object_key: "object".into(),
            file_name: "发票.pdf".into(),
            content_type: "application/pdf".into(),
            byte_size: 12,
            content_hmac: "a".repeat(64),
            sensitivity_class: SensitivityClass::Sensitive,
            retention_class: RetentionClass::LongTerm,
            expires_at: None,
        };
        let mut file = FileAsset::new(FileAssetId::new("file"), request.into_data("actor").unwrap()).unwrap();
        assert!(readable_file(&file));

        for status in [SecurityScanStatus::Rejected, SecurityScanStatus::Quarantined] {
            file.security_scan_status = status;
            assert!(!readable_file(&file));
        }

        file.security_scan_status = SecurityScanStatus::Pending;
        file.destroyed_at = Some(Instant::now());
        assert!(!readable_file(&file));

        file.destroyed_at = None;
        file.byte_size = 0;
        assert!(!readable_file(&file));

        assert!(!published_invoice(InvoiceStatus::Draft));
        assert!(published_invoice(InvoiceStatus::Registered));
        assert!(published_invoice(InvoiceStatus::RedInvoiced));
    }
}
