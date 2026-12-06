//! 文件任务的查询、权限和格式编排；查询适配器由应用组合根装配。
use std::collections::HashSet;
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::AccountKind;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::{Permission, internal, payable, purchase_payment_request, work_item};
use erp_supplier_catalog::supplier_portal::SupplierPortalProcess;
use erp_supplier_catalog::supply_governance::SupplierOfferingProcess;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde_json::{Value, json};
use storage::S3Storage;

use super::csv::render as render_csv;
use super::master::rows as master_rows;
use super::{TransferContext, TransferHandler, TransferKind, TransferResult};
use crate::errors::messages::data_transfer as messages;
use crate::sales_inquiry_import::SalesInquiryImportProcess;
use crate::{Error, Result};

/// 组合根将固定业务查询接回原有 Service/ReadModel，不允许自由查询数据库或 URL。
#[async_trait]
pub trait TransferReader: Send + Sync {
    /// 读取与业务页面同口径的一页。
    ///
    /// 固定任务类型、服务端分页参数与认证人。
    ///
    /// 原接口 JSON 分页视图。
    ///
    /// 原业务权限、版本和查询错误原样保留。
    async fn page(&self, kind: TransferKind, input: &Value, actor: &AuditActor) -> Result<Value>;
    /// 在原功能授权快照中读取商品池或报价来源页。
    ///
    /// kind、input 为固定商品池或报价任务，actor 为当前身份，executor 为原事务。
    ///
    /// 与业务页面相同的已授权分页视图。
    ///
    /// 不支持的任务、原业务授权或数据库失败时返回错误，不切换执行器。
    async fn page_with(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Value>;
    /// 沿独立的申请详情权限查询与 `work_item_id` 精确绑定的开票申请及其开票所需资料。
    /// 未找到可读取的详情时返回空，不公开绑定是否存在。
    /// `reveal` 为 `true` 时执行实际生成所需的敏感字段解密与审计；为 `false` 时仅复验资格与版本指纹。
    async fn linked_invoice_request(
        &self,
        work_item_id: &str,
        receivable_account_id: &str,
        reveal: bool,
        actor: &AuditActor,
    ) -> Result<Option<Value>>;
    /// 沿原开票申请详情权限补齐单笔开票申请的开票要素与双方档案。
    /// `reveal` 为 `true` 时执行受控敏感字段解密与审计；为 `false` 时仅复验资格与版本指纹。
    async fn invoice_request_enrichment(
        &self,
        request_id: &str,
        reveal: bool,
        actor: &AuditActor,
    ) -> Result<Option<Value>>;
    /// 沿付款任务专用资格读取单笔待执行采购付款的完整付款资料（含收款账号、留抵及我方付款账户）。
    /// `reveal` 为 `true` 时执行受审计的完整收款账号揭示；为 `false` 时仅复验任务与账户版本。
    async fn payment_task_detail(&self, task: &Value, reveal: bool, actor: &AuditActor) -> Result<Value>;
    /// 读取原报表的完整 CSV。
    ///
    /// 固定报表类型、条件与认证人。
    ///
    /// 原报表导出结果。
    ///
    /// 原报表错误原样保留。
    async fn report(&self, kind: TransferKind, input: &Value, actor: &AuditActor) -> Result<Value>;
}

/// 文件任务消费的已装配业务命令，具体领域服务和授权 Port 由应用提供。
#[derive(Clone)]
pub struct BusinessTransferServices {
    pub inquiry: SalesInquiryImportProcess,
    pub offerings: Arc<SupplierOfferingProcess>,
    pub portal: Arc<SupplierPortalProcess>,
}

/// 默认导入导出业务实现。
#[derive(Clone)]
pub struct BusinessTransfers {
    pub(super) db: Database,
    pub(super) authorization: Arc<AuthorizationService>,
    pub(super) reader: Arc<dyn TransferReader>,
    pub(super) storage: S3Storage,
    pub(super) services: BusinessTransferServices,
    #[cfg(feature = "test-support")]
    fixture_customer_no_scope: bool,
}
impl BusinessTransfers {
    /// 装配当前身份源及固定业务查询适配器。
    ///
    /// 数据库、RBAC、原业务查询适配器。
    ///
    /// 未执行 I/O 的任务处理器。
    pub fn new(
        db: Database,
        authorization: Arc<AuthorizationService>,
        reader: Arc<dyn TransferReader>,
        storage: S3Storage,
        services: BusinessTransferServices,
    ) -> Self {
        Self {
            db,
            authorization,
            reader,
            storage,
            services,
            #[cfg(feature = "test-support")]
            fixture_customer_no_scope: false,
        }
    }

    #[cfg(feature = "test-support")]
    pub fn with_customer_no_scope_fixture(mut self) -> Self {
        self.fixture_customer_no_scope = true;
        self
    }
    // 在独立快照中预检当前功能或门户会话资格。
    //
    // kind、input 为固定任务，actor 为当前身份。
    //
    // 本次预检通过时完成；实际业务读取和写入仍重新授权。
    //
    // 事务、资格或身份读取失败时返回错误。
    pub(super) async fn access(&self, kind: TransferKind, input: &Value, actor: &AuditActor) -> Result<()> {
        let service = self.clone();
        let input = input.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.access_with(kind, &input, &actor, executor).await })
            })
            .await
    }
    // 在调用方执行器核验本任务原有功能资格，目标条件由所属业务入口执行。
    //
    // kind、input 为固定业务任务，actor 为当前身份，executor 为本次原执行器。
    //
    // 原功能权限或门户写资格成立时成功。
    //
    // 任务类型、身份或功能资格无效时拒绝。
    pub(super) async fn access_with(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if actor.kind() == AccountKind::Supplier && kind != TransferKind::PortalBatch {
            return Err(messages::task_forbidden());
        }
        if kind == TransferKind::PortalBatch {
            return self.portal_actor_with(input, actor, executor).await?.require_write();
        }
        function_access(&self.authorization, kind, input, actor, executor).await
    }
    pub(super) async fn collect(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
    ) -> Result<Vec<Value>> {
        Ok(self.collect_export(kind, input, actor, 100_000).await?.0)
    }

    pub(super) async fn collect_export(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        limit: u64,
    ) -> Result<(Vec<Value>, Value)> {
        let mut query = input.clone();
        let mut rows = Vec::new();
        let mut identities = HashSet::new();
        let mut expected = None;

        for page in 1..=1000 {
            query["page"] = json!(page);
            query["page_size"] = json!(100);
            let response = self.export_page(kind, &query, actor).await?;
            if response["empty_reason"] == "no_scope" {
                return Err(messages::export_scope_forbidden());
            }

            let total = response["total"].as_u64().ok_or_else(messages::export_missing)?;
            if total > 100_000 || expected.is_some_and(|value| value != total) {
                return Err(messages::result_changed());
            }
            if total > limit {
                return Err(Error::ValidationError(crate::errors::formatting::data_transfer!(
                    export_record_exceeded,
                    limit = limit
                )));
            }
            expected = Some(total);
            let items = response["items"].as_array().ok_or_else(messages::export_table_failed)?;
            bind_scope(&mut query, &response)?;

            for row in items {
                let id = row
                    .get("id")
                    .or_else(|| row.get("sku_id"))
                    .and_then(Value::as_str)
                    .ok_or_else(messages::collect_export_export_missing)?;
                if !identities.insert(id.to_string()) {
                    return Err(messages::export_result_duplicate());
                }
                rows.push(row.clone());
            }

            if u64::try_from(rows.len()).ok() == expected {
                query["page"] = json!(1);
                self.check_final_scope(kind, &query, actor, expected).await?;
                return Ok((
                    rows,
                    json!({"scope_version": query["scope_version"],
                    "queue_context_id": query["queue_context_id"]}),
                ));
            }
            if items.is_empty() {
                return Err(messages::export_result_conflict());
            }
        }
        Err(messages::export_exceeded())
    }

    pub(super) async fn collect_workbench_tasks(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        limit: u64,
    ) -> Result<(Vec<Value>, Value, u64)> {
        let selected_ids = parse_work_item_ids(input)?;
        let (rows, scope) = self.collect_export(kind, input, actor, limit).await?;
        let queue_total = rows.len() as u64;
        let Some(selected_ids) = selected_ids else {
            return Ok((rows, scope, queue_total));
        };
        let wanted: HashSet<&str> = selected_ids.iter().map(String::as_str).collect();
        let filtered: Vec<Value> =
            rows.into_iter().filter(|row| row["id"].as_str().is_some_and(|id| wanted.contains(id))).collect();
        if filtered.len() != wanted.len() {
            return Err(messages::task_export_changed());
        }
        Ok((filtered, scope, queue_total))
    }
    // 商品池及报价页的附加资格与实际业务读取使用同一快照。
    //
    // kind、query 为固定业务分页，actor 为当前身份。
    //
    // 原业务已完成授权的分页结果。
    //
    // 功能资格、数据授权或业务读取失败时拒绝交付。
    pub(super) async fn export_page(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
    ) -> Result<Value> {
        if snapshot_page(kind, query) {
            let authorization = self.authorization.clone();
            let reader = self.reader.clone();
            let query = query.clone();
            let actor = actor.clone();
            return self
                .db
                .client()
                .with_transaction(move |executor| {
                    Box::pin(async move {
                        authorized_page(&authorization, reader.as_ref(), kind, &query, &actor, executor).await
                    })
                })
                .await;
        }
        let page = self.reader.page(kind, query, actor).await?;
        #[cfg(feature = "test-support")]
        if self.fixture_customer_no_scope && kind == TransferKind::Customers {
            if page["total"] != 0 || page["items"].as_array().is_none_or(|items| !items.is_empty()) {
                return Err(Error::ValidationError(
                    "customer scope fixture requires an empty visible page".into(),
                ));
            }
            let mut page = page;
            page["empty_reason"] = serde_json::json!("no_scope");
            return Ok(page);
        }
        Ok(page)
    }

    pub(super) async fn check_final_scope(
        &self,
        kind: TransferKind,
        query: &Value,
        actor: &AuditActor,
        expected: Option<u64>,
    ) -> Result<()> {
        let last = self.export_page(kind, query, actor).await?;
        if last["total"].as_u64() != expected
            || last["empty_reason"] == "no_scope"
            || ["scope_version", "queue_context_id"].into_iter().any(|key| {
                let expected = query.get(key).filter(|value| !value.is_null());
                let actual = last.get(key).filter(|value| !value.is_null());
                let version_required = matches!(
                    kind,
                    TransferKind::InvoiceRequestsExcel
                        | TransferKind::WorkbenchInvoiceExecutionExcel
                        | TransferKind::WorkbenchPaymentExecutionExcel
                );
                (version_required || actual.is_some()) && expected != actual
            })
        {
            return Err(messages::export_scope_changed());
        }
        Ok(())
    }
    async fn csv(&self, kind: TransferKind, input: &Value, actor: &AuditActor) -> Result<TransferResult> {
        let (name, content, metadata, authorization) = if is_report(kind) {
            let report = self.reader.report(kind, input, actor).await?;
            let name = report["fileName"].as_str().ok_or_else(messages::file_missing)?;
            let csv = report["csvContent"].as_str().ok_or_else(messages::is_report_kind_failed)?;
            let authorization = json!({"mode": "report_v1", "report_kind": kind});
            (name.to_string(), csv.to_string(), report, authorization)
        } else {
            let (rows, scope) = self.collect_export(kind, input, actor, 100_000).await?;
            let rows = if kind == TransferKind::MasterData { master_rows(input, rows) } else { rows };
            let (name, content) = render_csv(kind, input, &rows)?;
            let metadata = json!({"row_count": rows.len(), "scope_version": scope.get("scope_version")});
            let authorization = json!({
                "mode": "scope_v1",
                "scope_version": scope.get("scope_version"),
                "queue_context_id": scope.get("queue_context_id"),
            });
            (name, content, metadata, authorization)
        };

        let mut result =
            TransferResult::file(name, "text/csv;charset=utf-8", content.into_bytes(), authorization)?;
        result.metadata = metadata;
        if let Some(map) = result.metadata.as_object_mut() {
            map.remove("csvContent");
        }
        Ok(result)
    }
    async fn authorize_csv_result(
        &self,
        kind: TransferKind,
        input: &Value,
        authorization: &Value,
        actor: &AuditActor,
    ) -> Result<()> {
        authorize_csv_scope_with_reader(self.reader.as_ref(), kind, input, authorization, actor).await
    }
}

async fn authorize_csv_scope_with_reader(
    reader: &dyn TransferReader,
    kind: TransferKind,
    input: &Value,
    authorization: &Value,
    actor: &AuditActor,
) -> Result<()> {
    if is_report(kind) {
        if authorization.get("mode") != Some(&json!("report_v1"))
            || authorization.get("report_kind") != Some(&json!(kind))
        {
            return Err(messages::data_scope_changed());
        }
        return Ok(());
    }
    if authorization.get("mode") != Some(&json!("scope_v1")) {
        return Err(messages::data_scope_changed());
    }
    let mut probe = input.clone();
    probe["page"] = json!(1);
    probe["page_size"] = json!(1);
    let first = reader.page(kind, &probe, actor).await?;
    if first["empty_reason"] == "no_scope" {
        return Err(messages::export_scope_forbidden());
    }
    let expected_scope = authorization.get("scope_version").filter(|v| !v.is_null());
    let actual_scope = first.get("scope_version").filter(|v| !v.is_null());
    let expected_queue = authorization.get("queue_context_id").filter(|v| !v.is_null());
    let actual_queue = first.get("queue_context_id").filter(|v| !v.is_null());
    if actual_scope != expected_scope || (expected_queue.is_some() && actual_queue != expected_queue) {
        return Err(messages::data_scope_changed());
    }
    Ok(())
}
fn bind_scope(query: &mut Value, response: &Value) -> Result<()> {
    for key in ["scope_version", "queue_context_id"] {
        if let Some(version) = response.get(key).filter(|value| !value.is_null()) {
            if query.get(key).is_some_and(|old| !old.is_null() && old != version) {
                return Err(messages::export_scope_changed());
            }
            query[key] = version.clone();
        }
    }
    Ok(())
}

const MAX_SELECTED_WORK_ITEMS: usize = 500;

pub(super) fn parse_work_item_ids(input: &Value) -> Result<Option<Vec<String>>> {
    let Some(raw) = input.get("work_item_ids").filter(|value| !value.is_null()) else {
        return Ok(None);
    };
    let items = raw.as_array().ok_or_else(messages::parse_work_item_ids_task_invalid)?;
    if items.is_empty() {
        return Err(messages::export_task_invalid());
    }
    if items.len() > MAX_SELECTED_WORK_ITEMS {
        return Err(Error::ValidationError(crate::errors::formatting::data_transfer!(
            export_task_disallowed,
            MAX_SELECTED_WORK_ITEMS = MAX_SELECTED_WORK_ITEMS
        )));
    }
    let mut seen = HashSet::with_capacity(items.len());
    let mut normalized = Vec::with_capacity(items.len());
    for item in items {
        let id = item
            .as_str()
            .map(str::trim)
            .filter(|id| !id.is_empty() && id.len() <= 128 && !id.chars().any(char::is_control))
            .ok_or_else(messages::task_number_invalid)?;
        if seen.insert(id.to_owned()) {
            normalized.push(id.to_owned());
        }
    }
    Ok(Some(normalized))
}

fn normalize_workbench_input(kind: TransferKind, input: &mut Value) -> Result<()> {
    reset_workbench_page(input)?;
    if kind == TransferKind::WorkbenchPaymentExecutionExcel
        && input.get("scope").and_then(Value::as_str) != Some("mine")
    {
        return Err(messages::handle_procurement_invalid());
    }
    if let Some(ids) = parse_work_item_ids(input)? {
        input["work_item_ids"] = json!(ids);
    } else if let Some(query) = input.as_object_mut() {
        query.remove("work_item_ids");
    }
    Ok(())
}

fn reset_workbench_page(input: &mut Value) -> Result<()> {
    // 原页面版本可能包含其他任务类型；导出从独立的队列快照开始。
    let query = input.as_object_mut().ok_or_else(messages::task_query_invalid)?;
    for key in ["queue_context_id", "scope_version", "current_work_item_id", "cursor"] {
        query.remove(key);
    }
    Ok(())
}

#[async_trait]
impl TransferHandler for BusinessTransfers {
    async fn authorize_read(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.read_access(kind, input, actor, executor).await
    }
    async fn authorize_submission(
        &self,
        kind: TransferKind,
        input: &Value,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.submission_access(kind, input, actor, executor).await
    }
    async fn context(
        &self,
        kind: TransferKind,
        input: &Value,
        result: Option<&Value>,
        actor: &AuditActor,
    ) -> Result<TransferContext> {
        self.task_context(kind, input, result, actor).await
    }

    async fn recover(&self, kind: TransferKind, input: &Value, actor: &AuditActor) -> Result<Value> {
        self.access(kind, input, actor).await?;
        match kind {
            TransferKind::SupplyBatch => self.supply_batch(input, actor, true).await,
            TransferKind::PortalBatch => self.portal_recover(input, actor).await,
            _ => Err(messages::task_result_unsupported()),
        }
    }

    async fn prepare(&self, kind: TransferKind, mut input: Value, actor: &AuditActor) -> Result<Value> {
        self.access(kind, &input, actor).await?;
        if matches!(
            kind,
            TransferKind::WorkbenchInvoiceExecutionExcel | TransferKind::WorkbenchPaymentExecutionExcel
        ) {
            normalize_workbench_input(kind, &mut input)?;
        }
        if kind == TransferKind::ProductPoolExcel {
            super::workbook::parse_pool_export_mode(&input)?;
            input["query"] = super::workbook_access::pool_export_query(&input)?.0;
        }
        if !kind.is_export() {
            return self.prepare_import(kind, input, actor).await;
        }

        if !is_report(kind)
            && !matches!(kind, TransferKind::ProductPoolExcel | TransferKind::SupplierQuoteArchive)
        {
            input["page"] = json!(1);
            input["page_size"] = json!(100);
            let first = self.export_page(kind, &input, actor).await?;
            if first["empty_reason"] == "no_scope" {
                return Err(messages::export_scope_forbidden());
            }
            if kind == TransferKind::WorkbenchPaymentExecutionExcel && first["total"].as_u64() == Some(0) {
                return Err(messages::export_payment_invalid());
            }
            bind_scope(&mut input, &first)?;
        }
        Ok(input)
    }
    async fn execute(&self, kind: TransferKind, input: &Value, actor: &AuditActor) -> Result<TransferResult> {
        self.access(kind, input, actor).await?;
        match kind {
            TransferKind::ProductPoolExcel | TransferKind::SupplierQuoteArchive => {
                self.workbook(kind, input, actor).await
            },
            TransferKind::InvoiceRequestsExcel | TransferKind::WorkbenchInvoiceExecutionExcel => {
                self.invoice_workbook(kind, input, actor).await
            },
            TransferKind::WorkbenchPaymentExecutionExcel => self.payment_workbook(input, actor).await,
            kind if !kind.is_export() => self.import(kind, input, actor).await,
            _ => self.csv(kind, input, actor).await,
        }
    }
    async fn authorize_result(
        &self,
        kind: TransferKind,
        input: &Value,
        authorization: &Value,
        actor: &AuditActor,
    ) -> Result<()> {
        self.access(kind, input, actor).await?;
        if !kind.is_export() {
            return self.authorize_import(kind, input, authorization, actor).await;
        }

        match kind {
            TransferKind::ProductPoolExcel | TransferKind::SupplierQuoteArchive => {
                if self.workbook_authorization(kind, input, actor).await? != *authorization {
                    return Err(messages::data_scope_changed());
                }
            },
            TransferKind::InvoiceRequestsExcel | TransferKind::WorkbenchInvoiceExecutionExcel => {
                if self.invoice_export_source(kind, input, actor, false).await?.authorization()?
                    != *authorization
                {
                    return Err(messages::data_scope_changed());
                }
            },
            TransferKind::WorkbenchPaymentExecutionExcel => {
                if self.payment_export_source(input, actor, false).await?.authorization()? != *authorization {
                    return Err(messages::data_scope_changed());
                }
            },
            _ => return self.authorize_csv_result(kind, input, authorization, actor).await,
        }
        Ok(())
    }
}
// 固定任务资格只通过统一授权服务检查，不在文件任务中组合政策。
async fn function_access(
    authorization: &AuthorizationService,
    kind: TransferKind,
    input: &Value,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    if actor.kind() != AccountKind::Admin {
        return Err(messages::task_forbidden());
    }
    if kind == TransferKind::WorkbenchInvoiceExecutionExcel {
        let access = authorization.query(actor, &work_item::LIST, executor).await?;
        authorization.validate(&access, executor).await?;
        return Ok(());
    }
    if kind == TransferKind::WorkbenchPaymentExecutionExcel {
        let access = authorization.query(actor, &work_item::LIST, executor).await?;
        authorization.validate(&access, executor).await?;
        authorization
            .require(actor, &payable::PAYMENT_RECIPIENT_REVEAL, AccessTarget::Operation, executor)
            .await?;
        for permission in [&work_item::DETAIL, &purchase_payment_request::PAYMENTS_PAY] {
            if !authorization.has_permission(actor, permission, executor).await? {
                return Err(messages::export_procurement_forbidden());
            }
        }
        return Ok(());
    }
    let permission = transfer_permission(kind, input)?;
    authorization.require(actor, &permission, AccessTarget::Operation, executor).await?;
    Ok(())
}

// 读取前在原快照核对全部功能资格，再委托实际业务数据授权。
async fn authorized_page(
    authorization: &AuthorizationService,
    reader: &dyn TransferReader,
    kind: TransferKind,
    query: &Value,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<Value> {
    if !snapshot_page(kind, query) {
        return Err(messages::authorized_page_task_read_failed());
    }
    function_access(authorization, kind, query, actor, executor).await?;
    reader.page_with(kind, query, actor, executor).await
}

// 需要与附加功能资格共用读取事务的固定任务类型。
fn snapshot_page(kind: TransferKind, input: &Value) -> bool {
    matches!(
        kind,
        TransferKind::ProductPoolExcel
            | TransferKind::SupplierQuoteArchive
            | TransferKind::SupplierQuotePreview
    ) || (kind == TransferKind::MasterData && input["resource"] == "sellable")
}

pub(super) fn is_report(kind: TransferKind) -> bool {
    matches!(
        kind,
        TransferKind::ProfitLoss
            | TransferKind::CustomerQualityCurrent
            | TransferKind::CustomerQualityHistory
    )
}
// 选择固定任务入口；完整功能资格由 identity 定义，业务输入只选择既有用例。
fn transfer_permission(kind: TransferKind, input: &Value) -> Result<Permission> {
    use TransferKind::*;
    Ok(match kind {
        ProductPoolExcel => internal::DATA_TRANSFER_PRODUCT_POOL,
        SupplierQuoteArchive | SupplierQuotePreview => internal::DATA_TRANSFER_SUPPLIER_QUOTES,
        SalesOrders => internal::DATA_TRANSFER_SALES_ORDERS,
        PurchaseOrders => internal::DATA_TRANSFER_PURCHASE_ORDERS,
        Contracts => internal::DATA_TRANSFER_CONTRACTS,
        Customers if input["scope"] == "all_authorized" => internal::DATA_TRANSFER_ALL_CUSTOMERS,
        Customers => internal::DATA_TRANSFER_CUSTOMERS,
        InventoryBalance => internal::DATA_TRANSFER_STOCK_BALANCE,
        InventoryMovement => internal::DATA_TRANSFER_STOCK_MOVEMENT,
        InventoryAdjustment => internal::DATA_TRANSFER_STOCK_ADJUSTMENT,
        InventoryReservation => internal::DATA_TRANSFER_STOCK_RESERVATION,
        SupplierOrders => internal::DATA_TRANSFER_SUPPLIER_ORDERS,
        Receivables => receivable_entry(input),
        SupplierPayables => payable_entry(input),
        InvoiceRequests | InvoiceRequestsExcel => internal::DATA_TRANSFER_INVOICE_REQUESTS,
        WorkbenchInvoiceExecutionExcel => {
            return Err(messages::export_work_item_invalid());
        },
        WorkbenchPaymentExecutionExcel => {
            return Err(messages::payment_export_invalid());
        },
        ProfitLoss => internal::DATA_TRANSFER_PROFIT_LOSS,
        CustomerQualityCurrent | CustomerQualityHistory => internal::DATA_TRANSFER_CUSTOMER_QUALITY,
        MasterData => master_entry(input)?,
        InquiryPreview => internal::DATA_TRANSFER_INQUIRY_PREVIEW,
        InquiryCreationPreview => internal::DATA_TRANSFER_INQUIRY_CREATION,
        SupplyBatch => supply_batch_entry(input)?,
        PortalBatch => return Err(messages::task_write_invalid()),
    })
}

fn receivable_entry(input: &Value) -> Permission {
    match input["view"].as_str() {
        Some("receipt") => internal::DATA_TRANSFER_RECEIPTS,
        Some("sales_invoice") => internal::DATA_TRANSFER_INVOICES,
        _ => internal::DATA_TRANSFER_RECEIVABLES,
    }
}

fn payable_entry(input: &Value) -> Permission {
    match input["view"].as_str() {
        Some("payment") => internal::DATA_TRANSFER_PAYMENTS,
        Some("allocation") => internal::DATA_TRANSFER_INVOICE_ALLOCATIONS,
        _ => internal::DATA_TRANSFER_PAYABLES,
    }
}

fn master_entry(input: &Value) -> Result<Permission> {
    match input["resource"].as_str() {
        Some("product") => Ok(internal::DATA_TRANSFER_PRODUCTS),
        Some("supplier") => Ok(internal::DATA_TRANSFER_SUPPLIERS),
        Some("sellable") => Ok(internal::DATA_TRANSFER_PRODUCT_POOL),
        _ => Err(messages::catalog_export_unsupported()),
    }
}

fn supply_batch_entry(input: &Value) -> Result<Permission> {
    match input["mode"].as_str() {
        Some("revise") => Ok(internal::DATA_TRANSFER_OFFERING_REVISE),
        Some("availability") => Ok(internal::DATA_TRANSFER_OFFERING_AVAILABILITY),
        _ => Err(messages::update_product_unsupported()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use erp_identity::testing::unavailable_authorization;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;
    use serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Reader(AtomicUsize);

    #[async_trait]
    impl TransferReader for Reader {
        async fn page(&self, _: TransferKind, _: &Value, _: &AuditActor) -> Result<Value> {
            panic!("附加资格读取不得切换到独立业务入口")
        }

        async fn page_with(
            &self,
            _: TransferKind,
            _: &Value,
            _: &AuditActor,
            _: &mut dyn Executor,
        ) -> Result<Value> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(json!({"items":[],"total":0}))
        }

        async fn linked_invoice_request(
            &self,
            _: &str,
            _: &str,
            _: bool,
            _: &AuditActor,
        ) -> Result<Option<Value>> {
            panic!("此查询不读取开票申请")
        }

        async fn invoice_request_enrichment(
            &self,
            _: &str,
            _: bool,
            _: &AuditActor,
        ) -> Result<Option<Value>> {
            panic!("此查询不读取开票补充资料")
        }

        async fn payment_task_detail(&self, _: &Value, _: bool, _: &AuditActor) -> Result<Value> {
            panic!("此查询不读取付款任务详情")
        }

        async fn report(&self, _: TransferKind, _: &Value, _: &AuditActor) -> Result<Value> {
            panic!("商品和报价页不得切换到报表入口")
        }
    }

    #[tokio::test]
    async fn supplemental_pages_reject_non_snapshot_or_unavailable_identity_before_business_reads() {
        let authorization = unavailable_authorization();
        let reader = Reader::default();
        let actor = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin);
        for (kind, query) in [
            (TransferKind::ProductPoolExcel, json!({})),
            (TransferKind::MasterData, json!({"resource":"sellable"})),
            (TransferKind::SupplierQuoteArchive, json!({"source":"products"})),
            (TransferKind::SupplierQuotePreview, json!({"sku_id":"sku"})),
        ] {
            let error =
                authorized_page(&authorization, &reader, kind, &query, &actor, &mut ReadExecutor::default())
                    .await
                    .unwrap_err();
            assert!(
                matches!(error, Error::ValidationError(message) if message == "无对象操作及其业务读取必须使用快照事务")
            );

            let error = authorized_page(
                &authorization,
                &reader,
                kind,
                &query,
                &actor,
                &mut SnapshotExecutor::default(),
            )
            .await
            .unwrap_err();
            assert!(matches!(error, Error::Internal(message) if message == "测试授权设施不可用"));
        }
        assert_eq!(reader.0.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn unrelated_pages_and_supplier_identity_cannot_use_supplemental_read_entry() {
        let authorization = unavailable_authorization();
        let reader = Reader::default();
        let actor = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin);
        let error = authorized_page(
            &authorization,
            &reader,
            TransferKind::SalesOrders,
            &json!({}),
            &actor,
            &mut SnapshotExecutor::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, Error::Internal(message) if message == "此任务不使用附加资格边界读取"));

        let supplier = AuditActor::new("supplier".into(), "login".into(), AccountKind::Supplier);
        let error = authorized_page(
            &authorization,
            &reader,
            TransferKind::ProductPoolExcel,
            &json!({}),
            &supplier,
            &mut SnapshotExecutor::default(),
        )
        .await
        .unwrap_err();
        assert!(matches!(error, Error::Forbidden(message) if message == "此任务仅供管理端使用"));
        assert_eq!(reader.0.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn export_scope_pins_queue_and_range_versions_without_reusing_visible_page_focus() {
        let mut input = json!({"scope":"history", "filters":{"statuses":["COMPLETED"]}, "q":"task",
            "scope_version":"visible-range", "queue_context_id":"visible-queue", "current_work_item_id":"task"});
        reset_workbench_page(&mut input).unwrap();
        assert_eq!(input, json!({"scope":"history", "filters":{"statuses":["COMPLETED"]}, "q":"task"}));
        let first = json!({"scope_version":"export-range", "queue_context_id":"export-queue"});
        bind_scope(&mut input, &first).unwrap();
        bind_scope(&mut input, &first).unwrap();
        for changed in [
            json!({"scope_version":"export-range", "queue_context_id":"changed"}),
            json!({"scope_version":"changed", "queue_context_id":"export-queue"}),
        ] {
            assert!(matches!(bind_scope(&mut input, &changed), Err(Error::ConflictError(_))));
        }
    }

    #[test]
    fn finance_excel_reuses_finance_list_qualification_and_keeps_legacy_csv_kind() {
        assert_eq!(
            transfer_permission(TransferKind::InvoiceRequestsExcel, &json!({})).unwrap(),
            transfer_permission(TransferKind::InvoiceRequests, &json!({})).unwrap()
        );
        assert_eq!(serde_json::to_value(TransferKind::InvoiceRequests).unwrap(), "invoice_requests");
        assert!(!TransferKind::WorkbenchInvoiceExecutionExcel.allows_shared_result());
        assert!(!TransferKind::WorkbenchPaymentExecutionExcel.allows_shared_result());
        assert!(TransferKind::WorkbenchPaymentExecutionExcel.is_export());
    }

    #[test]
    fn workbench_selection_ids_are_normalized_deduplicated_and_bounded() {
        assert_eq!(parse_work_item_ids(&json!({})).unwrap(), None);
        assert_eq!(parse_work_item_ids(&json!({"work_item_ids": null})).unwrap(), None);
        assert_eq!(
            parse_work_item_ids(&json!({"work_item_ids": [" wi-1 ", "wi-2", "wi-1"]})).unwrap(),
            Some(vec!["wi-1".into(), "wi-2".into()])
        );
        for invalid in [
            json!({"work_item_ids": []}),
            json!({"work_item_ids": "wi-1"}),
            json!({"work_item_ids": [""]}),
            json!({"work_item_ids": ["bad\nid"]}),
            json!({"work_item_ids": (0..501).map(|i| format!("wi-{i}")).collect::<Vec<_>>()}),
        ] {
            assert!(parse_work_item_ids(&invalid).is_err());
        }

        let mut payment = json!({"scope": "history", "work_item_ids": ["wi-1"]});
        assert!(
            normalize_workbench_input(TransferKind::WorkbenchPaymentExecutionExcel, &mut payment).is_err()
        );
        let mut payment_mine =
            json!({"scope": "mine", "work_item_ids": [" wi-1 ", "wi-1"], "scope_version": "old"});
        normalize_workbench_input(TransferKind::WorkbenchPaymentExecutionExcel, &mut payment_mine).unwrap();
        assert_eq!(payment_mine, json!({"scope": "mine", "work_item_ids": ["wi-1"]}));
    }

    #[test]
    fn supply_batch_permissions_allow_maintenance_and_reject_creation() {
        for (mode, permission) in [
            ("revise", internal::DATA_TRANSFER_OFFERING_REVISE),
            ("availability", internal::DATA_TRANSFER_OFFERING_AVAILABILITY),
        ] {
            assert_eq!(
                transfer_permission(TransferKind::SupplyBatch, &json!({ "mode": mode })).unwrap(),
                permission
            );
        }

        for input in [json!({ "mode": "create" }), json!({ "mode": "invalid" }), json!({})] {
            assert!(matches!(
                transfer_permission(TransferKind::SupplyBatch, &input),
                Err(Error::ValidationError(_))
            ));
        }
    }

    #[test]
    fn product_pool_export_mode_accepts_external_internal_or_omitted_and_rejects_others() {
        use super::super::workbook::{PoolExportMode, parse_pool_export_mode};

        assert_eq!(parse_pool_export_mode(&json!({})).unwrap(), PoolExportMode::Internal);
        assert_eq!(parse_pool_export_mode(&json!({"mode": null})).unwrap(), PoolExportMode::Internal);
        assert_eq!(parse_pool_export_mode(&json!({"mode": "internal"})).unwrap(), PoolExportMode::Internal);
        assert_eq!(parse_pool_export_mode(&json!({"mode": "external"})).unwrap(), PoolExportMode::External);
        for invalid in [json!({"mode": "public"}), json!({"mode": ""}), json!({"mode": 123})] {
            assert!(matches!(parse_pool_export_mode(&invalid), Err(Error::ValidationError(_))));
        }
    }

    #[tokio::test]
    async fn csv_result_authorization_uses_single_page_scope_probe_ignoring_live_row_changes() {
        struct ProbeReader {
            calls: AtomicUsize,
            response: std::sync::Mutex<Value>,
        }
        #[async_trait]
        impl TransferReader for ProbeReader {
            async fn page(&self, _: TransferKind, query: &Value, _: &AuditActor) -> Result<Value> {
                assert_eq!(query["page"], 1);
                assert_eq!(query["page_size"], 1);
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(self.response.lock().unwrap().clone())
            }
            async fn page_with(
                &self,
                _: TransferKind,
                _: &Value,
                _: &AuditActor,
                _: &mut dyn Executor,
            ) -> Result<Value> {
                panic!("unused")
            }
            async fn linked_invoice_request(
                &self,
                _: &str,
                _: &str,
                _: bool,
                _: &AuditActor,
            ) -> Result<Option<Value>> {
                panic!("unused")
            }
            async fn invoice_request_enrichment(
                &self,
                _: &str,
                _: bool,
                _: &AuditActor,
            ) -> Result<Option<Value>> {
                panic!("unused")
            }
            async fn payment_task_detail(&self, _: &Value, _: bool, _: &AuditActor) -> Result<Value> {
                panic!("unused")
            }
            async fn report(&self, _: TransferKind, _: &Value, _: &AuditActor) -> Result<Value> {
                panic!("report download authorization must not re-run full report")
            }
        }

        let actor = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin);
        let reader = ProbeReader {
            calls: AtomicUsize::new(0),
            response: std::sync::Mutex::new(json!({
                "items": [{"id": "changed-row"}],
                "total": 999,
                "scope_version": "sv-1",
                "queue_context_id": "qc-1"
            })),
        };
        let auth = json!({"mode": "scope_v1", "scope_version": "sv-1", "queue_context_id": "qc-1"});
        authorize_csv_scope_with_reader(&reader, TransferKind::SalesOrders, &json!({}), &auth, &actor)
            .await
            .unwrap();
        assert_eq!(reader.calls.load(Ordering::SeqCst), 1);

        *reader.response.lock().unwrap() = json!({
            "items": [],
            "total": 0,
            "scope_version": "sv-2",
            "queue_context_id": "qc-1"
        });
        assert!(
            authorize_csv_scope_with_reader(&reader, TransferKind::SalesOrders, &json!({}), &auth, &actor)
                .await
                .is_err()
        );

        *reader.response.lock().unwrap() = json!({"empty_reason": "no_scope"});
        assert!(matches!(
            authorize_csv_scope_with_reader(&reader, TransferKind::SalesOrders, &json!({}), &auth, &actor)
                .await,
            Err(Error::Forbidden(_))
        ));

        let report_auth = json!({"mode": "report_v1", "report_kind": "profit_loss"});
        authorize_csv_scope_with_reader(&reader, TransferKind::ProfitLoss, &json!({}), &report_auth, &actor)
            .await
            .unwrap();

        *reader.response.lock().unwrap() = json!({"items": [], "total": 0});
        let null_scope_auth = json!({"mode": "scope_v1", "scope_version": null, "queue_context_id": null});
        authorize_csv_scope_with_reader(
            &reader,
            TransferKind::SalesOrders,
            &json!({}),
            &null_scope_auth,
            &actor,
        )
        .await
        .unwrap();
    }
}
