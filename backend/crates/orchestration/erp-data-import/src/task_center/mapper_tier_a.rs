//! Tier A（`background_jobs`）到统一任务中心视图的确定性映射。

use erp_support::repository::BackgroundJobRow;
use erp_support::{
    BackgroundJob, JobStatus, JobType, LEGACY_IMPORT_DOMAIN_JOB_TYPE, PRODUCT_IMPORT_DOMAIN_JOB_TYPE,
    SUPPLIER_CATALOG_SYNC_JOB_TYPE, SUPPLIER_HEALTH_CHECK_JOB_TYPE,
};
use serde_json::{Value, json};

use super::dto::{
    BusinessEffectStatus, TaskCenterFamily, TaskCenterItemView, TaskCenterSource, TaskCenterStatus,
};
use crate::data_transfer::{ContextInput, TransferKind, TransferResumeState};

pub(crate) const BRAND_IMPORT_DOMAIN_JOB_TYPE: &str = "BRAND_IMPORT";
pub(crate) const CUSTOMER_IMPORT_DOMAIN_JOB_TYPE: &str = "CUSTOMER_IMPORT";
pub(crate) const SUPPLIER_IMPORT_DOMAIN_JOB_TYPE: &str = "SUPPLIER_IMPORT";
pub(crate) const DATA_TRANSFER_DOMAIN_JOB_TYPE: &str = "DATA_TRANSFER";

#[derive(Debug, Clone)]
pub(crate) struct LivePreviewResume {
    pub resume_state: TransferResumeState,
    pub resume_reason: Option<String>,
    pub preview_expires_at: Option<i64>,
    pub inquiry_id: Option<String>,
    pub inquiry_no: Option<String>,
    pub task_id: Option<String>,
    pub customer_id: Option<String>,
}

#[derive(Default)]
pub(crate) struct TierAEnrichment<'a> {
    pub context: Option<&'a ContextInput>,
    pub live_resume: Option<&'a LivePreviewResume>,
    pub input_file_name: Option<&'a str>,
    pub first_worksheet: Option<&'a str>,
    pub unknown_count: u64,
    pub connection_code: Option<&'a str>,
    pub now_secs: i64,
}

/// 将完整 `BackgroundJob` 实体转为统一列表投影行，用于单条详情映射。
pub(crate) fn job_to_row(job: BackgroundJob) -> BackgroundJobRow {
    BackgroundJobRow {
        id: job.base.id,
        job_no: job.job_no,
        job_type: job.job_type,
        domain_job_type: job.domain_job_type,
        domain_job_id: job.domain_job_id,
        selection_snapshot_id: job.selection_snapshot_id.map(|id| id.to_string()),
        status: job.status,
        requested_by: job.requested_by,
        request_id: job.request_id,
        input_file_asset_id: job.input_file_asset_id.map(|id| id.to_string()),
        result_file_asset_id: job.result_file_asset_id.map(|id| id.to_string()),
        total_count: job.total_count,
        processed_count: job.processed_count,
        success_count: job.success_count,
        skipped_count: job.skipped_count,
        failed_count: job.failed_count,
        started_at: job.started_at.map(|at| at.unix_secs().max(0) as u64),
        finished_at: job.finished_at.map(|at| at.unix_secs().max(0) as u64),
        last_progress_at: job.last_progress_at.map(|at| at.unix_secs().max(0) as u64),
        result_expires_at: job.result_expires_at.map(|at| at.unix_secs().max(0) as u64),
        error_summary: job.error_summary,
        version: job.base.version,
        created_at: job.base.created_at,
    }
}

/// 与 `BackgroundJob::cancellation_allowed()` 完全等价的行级可取消判定。
pub(crate) fn row_cancellation_allowed(row: &BackgroundJobRow) -> bool {
    row.finished_at.is_none()
        && matches!(row.status, JobStatus::Pending | JobStatus::Running | JobStatus::PartiallySucceeded)
        && !(row.domain_job_type.as_deref() == Some(DATA_TRANSFER_DOMAIN_JOB_TYPE)
            && row.job_type == JobType::Import
            && row.status != JobStatus::Pending)
}

/// 判断行是否为 `DATA_TRANSFER` 预览类导入，便于提前按需加载续办上下文。
pub(crate) fn is_preview_transfer_kind(kind: TransferKind) -> bool {
    matches!(
        kind,
        TransferKind::InquiryPreview
            | TransferKind::InquiryCreationPreview
            | TransferKind::SupplierQuotePreview
    )
}

pub(crate) fn resolve_transfer_kind(
    row: &BackgroundJobRow,
    context: Option<&ContextInput>,
) -> Option<TransferKind> {
    if let Some(ctx) = context {
        return Some(ctx.kind);
    }
    if row.domain_job_type.as_deref() != Some(DATA_TRANSFER_DOMAIN_JOB_TYPE) {
        return None;
    }
    let prefix = row.job_no.split_once(" · DT-")?.0;
    ALL_TRANSFER_KINDS.iter().copied().find(|kind| kind.label() == prefix)
}

pub(crate) fn map_tier_a(row: &BackgroundJobRow, enrichment: &TierAEnrichment<'_>) -> TaskCenterItemView {
    let domain_job_type =
        row.domain_job_type.clone().unwrap_or_else(|| row.job_type.as_str().to_ascii_uppercase());
    let is_data_transfer = domain_job_type == DATA_TRANSFER_DOMAIN_JOB_TYPE;
    let transfer_kind = resolve_transfer_kind(row, enrichment.context);
    let transfer_kind_str = transfer_kind.and_then(transfer_kind_snake_case);

    let task_family = classify_family(row, domain_job_type.as_str(), transfer_kind);
    let is_active = row.finished_at.is_none()
        && matches!(row.status, JobStatus::Pending | JobStatus::Running | JobStatus::PartiallySucceeded);
    let can_cancel = row_cancellation_allowed(row);
    let expired = is_expired(row.result_expires_at, enrichment.now_secs);
    let unknown_count = if task_family == TaskCenterFamily::Export || is_preview_family(task_family) {
        0
    } else {
        enrichment.unknown_count
    };

    let title = build_title(row, domain_job_type.as_str(), transfer_kind, enrichment.connection_code);
    let file_name = resolve_file_name(row, domain_job_type.as_str(), enrichment);
    let target_route = resolve_target_route(row, domain_job_type.as_str(), transfer_kind, enrichment);

    match task_family {
        TaskCenterFamily::Export => {
            let status = map_job_status(row.status);
            let (stage, stage_label) = export_stage(row.status, is_active);
            let can_download = row.finished_at.is_some() && row.result_file_asset_id.is_some() && !expired;
            let needs_attention = !is_active && row.status == JobStatus::Failed;
            let detail_meta = if is_data_transfer {
                Some(build_data_transfer_meta(row, enrichment.context, None))
            } else {
                None
            };
            build_view(
                row,
                task_family,
                domain_job_type,
                transfer_kind_str,
                title,
                file_name,
                status,
                is_active,
                needs_attention,
                stage,
                stage_label,
                BusinessEffectStatus::NoneReadonly,
                None,
                can_cancel,
                false,
                can_download,
                0,
                target_route,
                detail_meta,
            )
        },
        TaskCenterFamily::PreviewImport => {
            let resume = resolve_preview_resume(row, is_active, expired, enrichment.live_resume);
            let status = if !is_active
                && matches!(row.status, JobStatus::Succeeded | JobStatus::PartiallySucceeded)
                && resume == TransferResumeState::Ready
            {
                TaskCenterStatus::ReviewPending
            } else {
                map_job_status(row.status)
            };
            let business_effect_status = if resume == TransferResumeState::Confirmed {
                BusinessEffectStatus::FullyApplied
            } else {
                BusinessEffectStatus::NotYetApplied
            };
            let needs_attention = !is_active
                && (matches!(status, TaskCenterStatus::Failed | TaskCenterStatus::ReviewPending)
                    || matches!(
                        resume,
                        TransferResumeState::Ready
                            | TransferResumeState::Invalid
                            | TransferResumeState::Stale
                    ));
            let (stage, stage_label) = preview_stage(row.status, is_active, resume);
            let detail_meta = Some(build_data_transfer_meta(row, enrichment.context, enrichment.live_resume));
            build_view(
                row,
                task_family,
                domain_job_type,
                transfer_kind_str,
                title,
                file_name,
                status,
                is_active,
                needs_attention,
                stage,
                stage_label,
                business_effect_status,
                Some(resume_state_str(resume).to_string()),
                can_cancel,
                false,
                false,
                0,
                target_route,
                detail_meta,
            )
        },
        TaskCenterFamily::BatchWrite => {
            let status = map_job_status(row.status);
            let business_effect_status = compute_write_effect(
                row.status,
                is_active,
                row.success_count,
                row.failed_count,
                unknown_count,
            );
            let is_transfer_batch =
                matches!(transfer_kind, Some(TransferKind::SupplyBatch | TransferKind::PortalBatch));
            let can_recover = !is_active && unknown_count > 0 && is_transfer_batch && !expired;
            let can_download = row.finished_at.is_some() && row.result_file_asset_id.is_some() && !expired;
            let needs_attention =
                !is_active && (unknown_count > 0 || row.failed_count > 0 || row.status == JobStatus::Failed);
            let (stage, stage_label) =
                batch_write_stage(row.status, is_active, unknown_count, row.failed_count);
            let detail_meta = if is_data_transfer {
                Some(build_data_transfer_meta(row, enrichment.context, None))
            } else {
                None
            };
            build_view(
                row,
                task_family,
                domain_job_type,
                transfer_kind_str,
                title,
                file_name,
                status,
                is_active,
                needs_attention,
                stage,
                stage_label,
                business_effect_status,
                None,
                can_cancel,
                can_recover,
                can_download,
                unknown_count,
                target_route,
                detail_meta,
            )
        },
        TaskCenterFamily::RowImport => {
            let status = map_job_status(row.status);
            let business_effect_status = compute_write_effect(
                row.status,
                is_active,
                row.success_count,
                row.failed_count,
                unknown_count,
            );
            let needs_attention =
                !is_active && (unknown_count > 0 || row.failed_count > 0 || row.status == JobStatus::Failed);
            let (stage, stage_label) = row_import_stage(row.status, is_active);
            let detail_meta = row_import_meta(row);
            build_view(
                row,
                task_family,
                domain_job_type,
                transfer_kind_str,
                title,
                file_name,
                status,
                is_active,
                needs_attention,
                stage,
                stage_label,
                business_effect_status,
                None,
                can_cancel,
                false,
                false,
                unknown_count,
                target_route,
                detail_meta,
            )
        },
        TaskCenterFamily::BusinessTask => {
            let status = map_job_status(row.status);
            let business_effect_status = if domain_job_type == SUPPLIER_HEALTH_CHECK_JOB_TYPE {
                BusinessEffectStatus::NoneReadonly
            } else if domain_job_type == SUPPLIER_CATALOG_SYNC_JOB_TYPE {
                if !is_active && row.status == JobStatus::Succeeded {
                    BusinessEffectStatus::FullyApplied
                } else if row.success_count > 0 {
                    BusinessEffectStatus::PartiallyApplied
                } else {
                    BusinessEffectStatus::NotYetApplied
                }
            } else if row.job_type == JobType::Export {
                BusinessEffectStatus::NoneReadonly
            } else {
                compute_write_effect(
                    row.status,
                    is_active,
                    row.success_count,
                    row.failed_count,
                    unknown_count,
                )
            };
            let needs_attention =
                !is_active && (unknown_count > 0 || row.failed_count > 0 || row.status == JobStatus::Failed);
            let (stage, stage_label) = business_task_stage(domain_job_type.as_str(), row.status, is_active);
            let detail_meta = if matches!(
                domain_job_type.as_str(),
                SUPPLIER_HEALTH_CHECK_JOB_TYPE | SUPPLIER_CATALOG_SYNC_JOB_TYPE
            ) {
                Some(json!({
                    "connection_id": row.domain_job_id,
                    "connection_code": enrichment.connection_code,
                }))
            } else if domain_job_type == LEGACY_IMPORT_DOMAIN_JOB_TYPE {
                Some(json!({ "batch_id": row.domain_job_id }))
            } else {
                None
            };
            build_view(
                row,
                task_family,
                domain_job_type,
                transfer_kind_str,
                title,
                file_name,
                status,
                is_active,
                needs_attention,
                stage,
                stage_label,
                business_effect_status,
                None,
                can_cancel,
                false,
                false,
                unknown_count,
                target_route,
                detail_meta,
            )
        },
    }
}

#[allow(clippy::too_many_arguments)]
fn build_view(
    row: &BackgroundJobRow,
    task_family: TaskCenterFamily,
    domain_job_type: String,
    transfer_kind: Option<String>,
    title: String,
    file_name: Option<String>,
    status: TaskCenterStatus,
    is_active: bool,
    needs_attention: bool,
    stage: &'static str,
    stage_label: &'static str,
    business_effect_status: BusinessEffectStatus,
    resume_state: Option<String>,
    can_cancel: bool,
    can_recover: bool,
    can_download: bool,
    unknown_count: u64,
    target_route: Option<String>,
    detail_meta: Option<Value>,
) -> TaskCenterItemView {
    TaskCenterItemView {
        id: row.id.clone(),
        source: TaskCenterSource::BackgroundJob,
        task_no: row.job_no.clone(),
        task_family,
        domain_job_type,
        transfer_kind,
        title,
        file_name,
        status,
        is_active,
        needs_attention,
        stage: Some(stage.to_string()),
        stage_label: Some(stage_label.to_string()),
        business_effect_status,
        resume_state,
        can_cancel,
        can_recover,
        can_download,
        total_count: row.total_count,
        processed_count: row.processed_count,
        success_count: row.success_count,
        skipped_count: row.skipped_count,
        failed_count: row.failed_count,
        unknown_count,
        error_summary: row.error_summary.clone(),
        target_route,
        result_expires_at: row.result_expires_at,
        started_at: row.started_at,
        finished_at: row.finished_at,
        created_at: row.created_at,
        version: Some(row.version),
        detail_meta,
    }
}

fn is_preview_family(family: TaskCenterFamily) -> bool {
    family == TaskCenterFamily::PreviewImport
}

fn is_expired(expires_at: Option<u64>, now_secs: i64) -> bool {
    expires_at.is_some_and(|at| now_secs >= 0 && at <= now_secs as u64)
}

fn classify_family(
    row: &BackgroundJobRow,
    domain_job_type: &str,
    transfer_kind: Option<TransferKind>,
) -> TaskCenterFamily {
    if domain_job_type == DATA_TRANSFER_DOMAIN_JOB_TYPE {
        return match transfer_kind {
            Some(kind) if kind.is_export() => TaskCenterFamily::Export,
            Some(kind) if is_preview_transfer_kind(kind) => TaskCenterFamily::PreviewImport,
            Some(_) => TaskCenterFamily::BatchWrite,
            None => match row.job_type {
                JobType::Export => TaskCenterFamily::Export,
                JobType::Import | JobType::Batch => TaskCenterFamily::BatchWrite,
                _ => TaskCenterFamily::BusinessTask,
            },
        };
    }
    match domain_job_type {
        PRODUCT_IMPORT_DOMAIN_JOB_TYPE
        | BRAND_IMPORT_DOMAIN_JOB_TYPE
        | CUSTOMER_IMPORT_DOMAIN_JOB_TYPE
        | SUPPLIER_IMPORT_DOMAIN_JOB_TYPE => TaskCenterFamily::RowImport,
        SUPPLIER_HEALTH_CHECK_JOB_TYPE | SUPPLIER_CATALOG_SYNC_JOB_TYPE | LEGACY_IMPORT_DOMAIN_JOB_TYPE => {
            TaskCenterFamily::BusinessTask
        },
        _ => match row.job_type {
            JobType::Export => TaskCenterFamily::Export,
            JobType::Import => TaskCenterFamily::RowImport,
            JobType::Batch => TaskCenterFamily::BatchWrite,
            JobType::Sync | JobType::Backfill | JobType::Reconciliation => TaskCenterFamily::BusinessTask,
        },
    }
}

fn map_job_status(status: JobStatus) -> TaskCenterStatus {
    match status {
        JobStatus::Pending => TaskCenterStatus::Pending,
        JobStatus::Running => TaskCenterStatus::Running,
        JobStatus::PartiallySucceeded => TaskCenterStatus::PartiallySucceeded,
        JobStatus::Succeeded => TaskCenterStatus::Succeeded,
        JobStatus::Failed => TaskCenterStatus::Failed,
        JobStatus::Cancelled => TaskCenterStatus::Cancelled,
    }
}

fn compute_write_effect(
    status: JobStatus,
    is_active: bool,
    success_count: u64,
    failed_count: u64,
    unknown_count: u64,
) -> BusinessEffectStatus {
    if unknown_count > 0 {
        BusinessEffectStatus::UnknownNeedsReconcile
    } else if !is_active && status == JobStatus::Succeeded && success_count > 0 && failed_count == 0 {
        BusinessEffectStatus::FullyApplied
    } else if success_count > 0 {
        BusinessEffectStatus::PartiallyApplied
    } else {
        BusinessEffectStatus::NotYetApplied
    }
}

fn resolve_preview_resume(
    row: &BackgroundJobRow,
    is_active: bool,
    expired: bool,
    live: Option<&LivePreviewResume>,
) -> TransferResumeState {
    if is_active {
        return TransferResumeState::Pending;
    }
    if matches!(row.status, JobStatus::Failed | JobStatus::Cancelled) {
        return if expired { TransferResumeState::Expired } else { TransferResumeState::Unavailable };
    }
    if let Some(live) = live {
        return live.resume_state;
    }
    if expired { TransferResumeState::Expired } else { TransferResumeState::Unavailable }
}

fn build_title(
    row: &BackgroundJobRow,
    domain_job_type: &str,
    transfer_kind: Option<TransferKind>,
    connection_code: Option<&str>,
) -> String {
    if domain_job_type == DATA_TRANSFER_DOMAIN_JOB_TYPE {
        if let Some(kind) = transfer_kind {
            return kind.label().to_string();
        }
        if let Some((prefix, _)) = row.job_no.split_once(" · DT-") {
            return prefix.to_string();
        }
        return "文件任务".to_string();
    }
    match domain_job_type {
        PRODUCT_IMPORT_DOMAIN_JOB_TYPE => "商品导入".to_string(),
        BRAND_IMPORT_DOMAIN_JOB_TYPE => "品牌导入".to_string(),
        CUSTOMER_IMPORT_DOMAIN_JOB_TYPE => "客户导入".to_string(),
        SUPPLIER_IMPORT_DOMAIN_JOB_TYPE => "供应商导入".to_string(),
        LEGACY_IMPORT_DOMAIN_JOB_TYPE => "历史期初导入".to_string(),
        SUPPLIER_HEALTH_CHECK_JOB_TYPE => match connection_code {
            Some(code) => format!("供应商连接检测 · {code}"),
            None => "供应商连接检测".to_string(),
        },
        SUPPLIER_CATALOG_SYNC_JOB_TYPE => match connection_code {
            Some(code) => format!("供应商目录同步 · {code}"),
            None => "供应商目录同步".to_string(),
        },
        _ => format!("{}后台任务", row.job_type.label()),
    }
}

fn resolve_file_name(
    row: &BackgroundJobRow,
    domain_job_type: &str,
    enrichment: &TierAEnrichment<'_>,
) -> Option<String> {
    if domain_job_type == DATA_TRANSFER_DOMAIN_JOB_TYPE {
        let input = &enrichment.context?.input;
        return input["file_name"].as_str().map(str::to_string).or_else(|| {
            input["file_names"]
                .as_array()
                .and_then(|arr| arr.first())
                .and_then(Value::as_str)
                .map(str::to_string)
        });
    }
    match domain_job_type {
        PRODUCT_IMPORT_DOMAIN_JOB_TYPE => enrichment.input_file_name.map(str::to_string),
        BRAND_IMPORT_DOMAIN_JOB_TYPE | SUPPLIER_IMPORT_DOMAIN_JOB_TYPE => {
            enrichment.first_worksheet.map(str::to_string)
        },
        CUSTOMER_IMPORT_DOMAIN_JOB_TYPE
        | LEGACY_IMPORT_DOMAIN_JOB_TYPE
        | SUPPLIER_HEALTH_CHECK_JOB_TYPE
        | SUPPLIER_CATALOG_SYNC_JOB_TYPE => None,
        _ => {
            let _ = row;
            enrichment.input_file_name.map(str::to_string)
        },
    }
}

fn resolve_target_route(
    row: &BackgroundJobRow,
    domain_job_type: &str,
    transfer_kind: Option<TransferKind>,
    enrichment: &TierAEnrichment<'_>,
) -> Option<String> {
    if domain_job_type == DATA_TRANSFER_DOMAIN_JOB_TYPE {
        let ctx_input = enrichment.context.map(|c| &c.input);
        let inquiry_id = enrichment
            .live_resume
            .and_then(|l| l.inquiry_id.as_deref())
            .or_else(|| ctx_input.and_then(|v| v["inquiry_id"].as_str()));
        let task_id = enrichment
            .live_resume
            .and_then(|l| l.task_id.as_deref())
            .or_else(|| ctx_input.and_then(|v| v["task_id"].as_str()));
        let view = ctx_input.and_then(|v| v["view"].as_str());
        let resource = ctx_input.and_then(|v| v["resource"].as_str());
        return transfer_kind.map(|kind| match kind {
            TransferKind::ProductPoolExcel => "/master-data/sellable-items".to_string(),
            TransferKind::SupplierQuoteArchive => match inquiry_id {
                Some(id) => format!("/procurement/inquiries/{id}"),
                None => "/procurement/inquiries".to_string(),
            },
            TransferKind::SalesOrders => "/sales/orders".to_string(),
            TransferKind::PurchaseOrders => "/procurement/orders".to_string(),
            TransferKind::Contracts => "/sales/contracts".to_string(),
            TransferKind::Customers => "/sales/customers".to_string(),
            TransferKind::InventoryBalance => "/inventory".to_string(),
            TransferKind::InventoryMovement => "/inventory?view=movement".to_string(),
            TransferKind::InventoryAdjustment => "/inventory?view=adjustment".to_string(),
            TransferKind::InventoryReservation => "/inventory?view=reservation".to_string(),
            TransferKind::SupplierOrders => "/supplier-api/orders".to_string(),
            TransferKind::Receivables => {
                format!("/finance/customer-accounts/scope?view={}", view.unwrap_or("receivable"))
            },
            TransferKind::SupplierPayables => {
                let resolved_view = match view {
                    Some("allocation") => "purchase_invoice",
                    Some(v) => v,
                    None => "payable",
                };
                format!("/finance/supplier-accounts/scope?view={resolved_view}")
            },
            TransferKind::InvoiceRequests => "/finance/customer-accounts/invoice-requests".to_string(),
            TransferKind::InvoiceRequestsExcel => {
                "/finance/customer-accounts/invoice-requests/scope".to_string()
            },
            TransferKind::WorkbenchInvoiceExecutionExcel | TransferKind::WorkbenchPaymentExecutionExcel => {
                "/account/workbench".to_string()
            },
            TransferKind::ProfitLoss => "/analytics/profit-loss".to_string(),
            TransferKind::CustomerQualityCurrent => "/analytics/customer-quality".to_string(),
            TransferKind::CustomerQualityHistory => "/analytics/customer-quality?caliber=history".to_string(),
            TransferKind::MasterData => match resource {
                Some("product") => "/master-data/products".to_string(),
                Some("supplier") => "/master-data/suppliers".to_string(),
                Some("sellable") => "/master-data/sellable-items".to_string(),
                _ => "/master-data".to_string(),
            },
            TransferKind::InquiryPreview | TransferKind::InquiryCreationPreview => match inquiry_id {
                Some(id) => format!("/sales/inquiries/{id}"),
                None => "/sales/inquiries".to_string(),
            },
            TransferKind::SupplierQuotePreview => match (inquiry_id, task_id) {
                (Some(id), Some(tid)) => format!("/procurement/inquiries/{id}?task_id={tid}"),
                (Some(id), None) => format!("/procurement/inquiries/{id}"),
                _ => "/procurement/inquiries".to_string(),
            },
            TransferKind::SupplyBatch => "/procurement/supplier-offerings".to_string(),
            TransferKind::PortalBatch => "/supplier-portal/tasks".to_string(),
        });
    }
    Some(match domain_job_type {
        PRODUCT_IMPORT_DOMAIN_JOB_TYPE => "/master-data/products".to_string(),
        BRAND_IMPORT_DOMAIN_JOB_TYPE => "/master-data/brands".to_string(),
        CUSTOMER_IMPORT_DOMAIN_JOB_TYPE => "/sales/customers".to_string(),
        SUPPLIER_IMPORT_DOMAIN_JOB_TYPE => "/master-data/suppliers".to_string(),
        LEGACY_IMPORT_DOMAIN_JOB_TYPE => match row.domain_job_id.as_deref() {
            Some(batch_id) => format!("/governance/imports/{batch_id}"),
            None => "/governance/imports".to_string(),
        },
        SUPPLIER_HEALTH_CHECK_JOB_TYPE | SUPPLIER_CATALOG_SYNC_JOB_TYPE => match row.domain_job_id.as_deref()
        {
            Some(conn_id) => format!("/supplier-api/catalog?connectionId={conn_id}"),
            None => "/supplier-api/connections".to_string(),
        },
        _ => "/governance/background-jobs".to_string(),
    })
}

fn build_data_transfer_meta(
    row: &BackgroundJobRow,
    context: Option<&ContextInput>,
    live: Option<&LivePreviewResume>,
) -> Value {
    let input = context.map(|c| &c.input);
    let inquiry_id =
        live.and_then(|l| l.inquiry_id.as_deref()).or_else(|| input.and_then(|v| v["inquiry_id"].as_str()));
    let inquiry_no =
        live.and_then(|l| l.inquiry_no.as_deref()).or_else(|| input.and_then(|v| v["inquiry_no"].as_str()));
    let customer_id =
        live.and_then(|l| l.customer_id.as_deref()).or_else(|| input.and_then(|v| v["customer_id"].as_str()));
    let task_id =
        live.and_then(|l| l.task_id.as_deref()).or_else(|| input.and_then(|v| v["task_id"].as_str()));
    let preview_expires_at = live.and_then(|l| l.preview_expires_at);
    let resume_reason = live.and_then(|l| l.resume_reason.as_deref());

    json!({
        "mode": input.and_then(|v| v["mode"].as_str()),
        "view": input.and_then(|v| v["view"].as_str()),
        "resource": input.and_then(|v| v["resource"].as_str()),
        "result_file_asset_id": row.result_file_asset_id,
        "inquiry_id": inquiry_id,
        "inquiry_no": inquiry_no,
        "customer_id": customer_id,
        "task_id": task_id,
        "preview_expires_at": preview_expires_at,
        "resume_reason": resume_reason,
    })
}

fn row_import_meta(row: &BackgroundJobRow) -> Option<Value> {
    row.input_file_asset_id.as_ref().map(|id| json!({ "input_file_asset_id": id }))
}

fn export_stage(status: JobStatus, is_active: bool) -> (&'static str, &'static str) {
    match status {
        JobStatus::Pending => ("pending", "等待生成"),
        JobStatus::Running => ("generating", "生成文件中"),
        JobStatus::PartiallySucceeded => {
            if is_active {
                ("generating", "生成文件中")
            } else {
                ("completed", "文件已就绪")
            }
        },
        JobStatus::Succeeded => ("completed", "文件已就绪"),
        JobStatus::Failed => ("failed", "生成失败"),
        JobStatus::Cancelled => ("cancelled", "已取消"),
    }
}

fn preview_stage(
    status: JobStatus,
    is_active: bool,
    resume: TransferResumeState,
) -> (&'static str, &'static str) {
    if status == JobStatus::Pending {
        return ("pending", "等待解析");
    }
    if is_active {
        return ("parsing", "解析校验中");
    }
    match resume {
        TransferResumeState::Confirmed => ("confirmed", "已确认生效"),
        TransferResumeState::Ready => ("review_pending", "待确认写入"),
        TransferResumeState::Invalid => ("invalid", "校验存在问题"),
        TransferResumeState::Stale => ("stale", "业务已变更"),
        TransferResumeState::Expired => ("expired", "预览已过期"),
        _ => match status {
            JobStatus::Failed => ("failed", "解析失败"),
            JobStatus::Cancelled => ("cancelled", "已取消"),
            _ => ("unavailable", "暂不可继续"),
        },
    }
}

fn batch_write_stage(
    status: JobStatus,
    is_active: bool,
    unknown_count: u64,
    failed_count: u64,
) -> (&'static str, &'static str) {
    if status == JobStatus::Pending {
        ("pending", "等待执行")
    } else if is_active {
        ("executing", "批量写入中")
    } else if unknown_count > 0 {
        ("reconcile_required", "结果待核对")
    } else if status == JobStatus::Cancelled {
        ("cancelled", "已取消")
    } else if status == JobStatus::Failed {
        ("failed", "执行失败")
    } else if failed_count > 0 || status == JobStatus::PartiallySucceeded {
        ("partially_failed", "部分失败")
    } else {
        ("completed", "执行完成")
    }
}

fn row_import_stage(status: JobStatus, is_active: bool) -> (&'static str, &'static str) {
    if status == JobStatus::Pending {
        return ("pending", "等待导入");
    }
    if is_active {
        return ("importing", "逐行写入中");
    }
    match status {
        JobStatus::Pending => ("pending", "等待导入"),
        JobStatus::Running | JobStatus::PartiallySucceeded => ("partially_succeeded", "部分写入"),
        JobStatus::Succeeded => ("completed", "全部写入"),
        JobStatus::Failed => ("failed", "导入失败"),
        JobStatus::Cancelled => ("cancelled", "已取消"),
    }
}

fn business_task_stage(
    domain_job_type: &str,
    status: JobStatus,
    is_active: bool,
) -> (&'static str, &'static str) {
    if domain_job_type == LEGACY_IMPORT_DOMAIN_JOB_TYPE {
        if status == JobStatus::Pending {
            return ("pending", "等待执行");
        }
        if is_active {
            return ("applying", "期初应用中");
        }
        return match status {
            JobStatus::Pending => ("pending", "等待执行"),
            JobStatus::Running | JobStatus::PartiallySucceeded => ("partially_succeeded", "部分写入"),
            JobStatus::Succeeded => ("completed", "已完成"),
            JobStatus::Failed => ("failed", "失败"),
            JobStatus::Cancelled => ("cancelled", "已取消"),
        };
    }
    if matches!(domain_job_type, SUPPLIER_HEALTH_CHECK_JOB_TYPE | SUPPLIER_CATALOG_SYNC_JOB_TYPE) {
        if status == JobStatus::Pending {
            return ("pending", "等待执行");
        }
        if is_active {
            return ("syncing", "检测同步中");
        }
        return match status {
            JobStatus::Pending => ("pending", "等待执行"),
            JobStatus::Running | JobStatus::PartiallySucceeded => ("partially_succeeded", "部分成功"),
            JobStatus::Succeeded => ("completed", "已完成"),
            JobStatus::Failed => ("failed", "失败"),
            JobStatus::Cancelled => ("cancelled", "已取消"),
        };
    }
    if status == JobStatus::Pending {
        return ("pending", "等待执行");
    }
    if is_active {
        return ("running", "执行中");
    }
    match status {
        JobStatus::Pending => ("pending", "等待执行"),
        JobStatus::Running | JobStatus::PartiallySucceeded => ("partially_succeeded", "部分成功"),
        JobStatus::Succeeded => ("completed", "已完成"),
        JobStatus::Failed => ("failed", "失败"),
        JobStatus::Cancelled => ("cancelled", "已取消"),
    }
}

pub(crate) fn resume_state_str(state: TransferResumeState) -> &'static str {
    match state {
        TransferResumeState::NotApplicable => "not_applicable",
        TransferResumeState::Pending => "pending",
        TransferResumeState::Ready => "ready",
        TransferResumeState::Confirmed => "confirmed",
        TransferResumeState::Invalid => "invalid",
        TransferResumeState::Stale => "stale",
        TransferResumeState::Expired => "expired",
        TransferResumeState::Unavailable => "unavailable",
    }
}

fn transfer_kind_snake_case(kind: TransferKind) -> Option<String> {
    serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string))
}

const ALL_TRANSFER_KINDS: &[TransferKind] = &[
    TransferKind::ProductPoolExcel,
    TransferKind::SupplierQuoteArchive,
    TransferKind::SalesOrders,
    TransferKind::PurchaseOrders,
    TransferKind::Contracts,
    TransferKind::Customers,
    TransferKind::InventoryBalance,
    TransferKind::InventoryMovement,
    TransferKind::InventoryAdjustment,
    TransferKind::InventoryReservation,
    TransferKind::SupplierOrders,
    TransferKind::Receivables,
    TransferKind::SupplierPayables,
    TransferKind::InvoiceRequests,
    TransferKind::InvoiceRequestsExcel,
    TransferKind::WorkbenchInvoiceExecutionExcel,
    TransferKind::WorkbenchPaymentExecutionExcel,
    TransferKind::ProfitLoss,
    TransferKind::CustomerQualityCurrent,
    TransferKind::CustomerQualityHistory,
    TransferKind::MasterData,
    TransferKind::InquiryPreview,
    TransferKind::InquiryCreationPreview,
    TransferKind::SupplierQuotePreview,
    TransferKind::SupplyBatch,
    TransferKind::PortalBatch,
];

#[cfg(test)]
mod tests {
    use erp_support::repository::BackgroundJobRow;
    use erp_support::{JobStatus, JobType};
    use serde_json::json;

    use super::*;

    fn base_row(job_type: JobType, domain_job_type: Option<&str>, status: JobStatus) -> BackgroundJobRow {
        BackgroundJobRow {
            id: "job-1".into(),
            job_no: "JOB-1".into(),
            job_type,
            domain_job_type: domain_job_type.map(str::to_string),
            domain_job_id: None,
            selection_snapshot_id: None,
            status,
            requested_by: "user-1".into(),
            request_id: "req-1".into(),
            input_file_asset_id: None,
            result_file_asset_id: None,
            total_count: 10,
            processed_count: 0,
            success_count: 0,
            skipped_count: 0,
            failed_count: 0,
            started_at: Some(100),
            finished_at: None,
            last_progress_at: Some(100),
            result_expires_at: Some(9999),
            error_summary: None,
            version: 2,
            created_at: 90,
        }
    }

    #[test]
    fn partially_succeeded_unfinished_is_active_and_finished_is_terminal() {
        let mut active_row =
            base_row(JobType::Import, Some(PRODUCT_IMPORT_DOMAIN_JOB_TYPE), JobStatus::PartiallySucceeded);
        active_row.processed_count = 5;
        active_row.success_count = 4;
        active_row.failed_count = 1;
        let active_view = map_tier_a(&active_row, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert!(active_view.is_active);
        assert!(!active_view.needs_attention);
        assert!(active_view.can_cancel);
        assert_eq!(active_view.business_effect_status, BusinessEffectStatus::PartiallyApplied);

        active_row.finished_at = Some(250);
        let terminal_view = map_tier_a(&active_row, &TierAEnrichment { now_secs: 300, ..Default::default() });
        assert!(!terminal_view.is_active);
        assert!(terminal_view.needs_attention);
        assert!(!terminal_view.can_cancel);
        assert_eq!(terminal_view.status, TaskCenterStatus::PartiallySucceeded);
    }

    #[test]
    fn data_transfer_export_maps_readonly_and_downloadable_when_unexpired() {
        let mut row = base_row(JobType::Export, Some(DATA_TRANSFER_DOMAIN_JOB_TYPE), JobStatus::Succeeded);
        row.job_no = "销售单导出 · DT-1".into();
        row.result_file_asset_id = Some("asset-1".into());
        row.finished_at = Some(150);
        let ctx = ContextInput {
            kind: TransferKind::SalesOrders,
            input: json!({ "file_name": "sales.csv" }),
            expires_at: 5000,
        };
        let view =
            map_tier_a(&row, &TierAEnrichment { context: Some(&ctx), now_secs: 200, ..Default::default() });
        assert_eq!(view.task_family, TaskCenterFamily::Export);
        assert_eq!(view.transfer_kind.as_deref(), Some("sales_orders"));
        assert_eq!(view.business_effect_status, BusinessEffectStatus::NoneReadonly);
        assert!(view.can_download);
        assert!(!view.can_recover);
        assert!(!view.needs_attention);
        assert_eq!(view.file_name.as_deref(), Some("sales.csv"));
        assert_eq!(view.target_route.as_deref(), Some("/sales/orders"));

        let expired_view =
            map_tier_a(&row, &TierAEnrichment { context: Some(&ctx), now_secs: 9999, ..Default::default() });
        assert!(!expired_view.can_download);
    }

    #[test]
    fn preview_import_keeps_not_yet_applied_until_confirmed_and_blocks_running_cancel() {
        let mut running = base_row(JobType::Import, Some(DATA_TRANSFER_DOMAIN_JOB_TYPE), JobStatus::Running);
        let ctx = ContextInput {
            kind: TransferKind::InquiryPreview,
            input: json!({ "inquiry_id": "inq-1", "file_name": "inq.xlsx" }),
            expires_at: 5000,
        };
        let running_view = map_tier_a(
            &running,
            &TierAEnrichment { context: Some(&ctx), now_secs: 200, ..Default::default() },
        );
        assert!(!running_view.can_cancel);
        assert_eq!(running_view.business_effect_status, BusinessEffectStatus::NotYetApplied);

        running.status = JobStatus::Succeeded;
        running.finished_at = Some(180);
        let live_ready = LivePreviewResume {
            resume_state: TransferResumeState::Ready,
            resume_reason: Some("待确认".into()),
            preview_expires_at: Some(5000),
            inquiry_id: Some("inq-1".into()),
            inquiry_no: Some("INQ-001".into()),
            task_id: None,
            customer_id: None,
        };
        let ready_view = map_tier_a(
            &running,
            &TierAEnrichment {
                context: Some(&ctx),
                live_resume: Some(&live_ready),
                now_secs: 200,
                ..Default::default()
            },
        );
        assert_eq!(ready_view.status, TaskCenterStatus::ReviewPending);
        assert_eq!(ready_view.business_effect_status, BusinessEffectStatus::NotYetApplied);
        assert!(ready_view.needs_attention);
        assert!(!ready_view.can_download);

        let live_confirmed = LivePreviewResume { resume_state: TransferResumeState::Confirmed, ..live_ready };
        let confirmed_view = map_tier_a(
            &running,
            &TierAEnrichment {
                context: Some(&ctx),
                live_resume: Some(&live_confirmed),
                now_secs: 200,
                ..Default::default()
            },
        );
        assert_eq!(confirmed_view.status, TaskCenterStatus::Succeeded);
        assert_eq!(confirmed_view.business_effect_status, BusinessEffectStatus::FullyApplied);
        assert!(!confirmed_view.needs_attention);
    }

    #[test]
    fn batch_write_with_unknown_rows_requires_reconcile_and_allows_recover() {
        let mut row =
            base_row(JobType::Import, Some(DATA_TRANSFER_DOMAIN_JOB_TYPE), JobStatus::PartiallySucceeded);
        row.finished_at = Some(180);
        row.success_count = 3;
        row.failed_count = 1;
        let ctx = ContextInput {
            kind: TransferKind::SupplyBatch,
            input: json!({ "mode": "offering_create" }),
            expires_at: 5000,
        };
        let view = map_tier_a(
            &row,
            &TierAEnrichment { context: Some(&ctx), unknown_count: 1, now_secs: 200, ..Default::default() },
        );
        assert_eq!(view.task_family, TaskCenterFamily::BatchWrite);
        assert_eq!(view.business_effect_status, BusinessEffectStatus::UnknownNeedsReconcile);
        assert!(view.can_recover);
        assert!(view.needs_attention);
        assert_eq!(view.unknown_count, 1);
    }

    #[test]
    fn health_check_and_catalog_sync_map_connection_code_and_effect() {
        let mut health = base_row(JobType::Sync, Some(SUPPLIER_HEALTH_CHECK_JOB_TYPE), JobStatus::Succeeded);
        health.domain_job_id = Some("conn-1".into());
        health.finished_at = Some(120);
        health.total_count = 1;
        health.processed_count = 1;
        health.success_count = 1;
        let view = map_tier_a(
            &health,
            &TierAEnrichment { connection_code: Some("JDVOP"), now_secs: 200, ..Default::default() },
        );
        assert_eq!(view.task_family, TaskCenterFamily::BusinessTask);
        assert_eq!(view.business_effect_status, BusinessEffectStatus::NoneReadonly);
        assert_eq!(view.title, "供应商连接检测 · JDVOP");
        assert_eq!(view.target_route.as_deref(), Some("/supplier-api/catalog?connectionId=conn-1"));

        let mut sync = health.clone();
        sync.domain_job_type = Some(SUPPLIER_CATALOG_SYNC_JOB_TYPE.into());
        let sync_view = map_tier_a(
            &sync,
            &TierAEnrichment { connection_code: Some("JDVOP"), now_secs: 200, ..Default::default() },
        );
        assert_eq!(sync_view.business_effect_status, BusinessEffectStatus::FullyApplied);
    }

    #[test]
    fn cancelled_and_failed_partial_write_jobs_map_to_partially_applied_not_fully_applied() {
        let mut cancelled =
            base_row(JobType::Import, Some(PRODUCT_IMPORT_DOMAIN_JOB_TYPE), JobStatus::Cancelled);
        cancelled.processed_count = 5;
        cancelled.success_count = 5;
        cancelled.failed_count = 0;
        cancelled.finished_at = Some(180);
        let cancelled_view = map_tier_a(&cancelled, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert!(!cancelled_view.is_active);
        assert_eq!(cancelled_view.status, TaskCenterStatus::Cancelled);
        assert_eq!(cancelled_view.business_effect_status, BusinessEffectStatus::PartiallyApplied);

        let mut failed = base_row(JobType::Batch, Some("GENERIC_BATCH"), JobStatus::Failed);
        failed.processed_count = 4;
        failed.success_count = 4;
        failed.failed_count = 0;
        failed.finished_at = Some(180);
        let failed_view = map_tier_a(&failed, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert!(!failed_view.is_active);
        assert_eq!(failed_view.status, TaskCenterStatus::Failed);
        assert_eq!(failed_view.business_effect_status, BusinessEffectStatus::PartiallyApplied);
    }

    #[test]
    fn export_partially_succeeded_guards_stage_by_is_active() {
        let mut active_export =
            base_row(JobType::Export, Some(DATA_TRANSFER_DOMAIN_JOB_TYPE), JobStatus::PartiallySucceeded);
        active_export.job_no = "销售单导出 · DT-2".into();
        let active_view =
            map_tier_a(&active_export, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert!(active_view.is_active);
        assert_eq!(active_view.stage.as_deref(), Some("generating"));
        assert_eq!(active_view.stage_label.as_deref(), Some("生成文件中"));

        active_export.finished_at = Some(150);
        let terminal_view =
            map_tier_a(&active_export, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert!(!terminal_view.is_active);
        assert_eq!(terminal_view.stage.as_deref(), Some("completed"));
        assert_eq!(terminal_view.stage_label.as_deref(), Some("文件已就绪"));
    }

    #[test]
    fn legacy_import_maps_to_business_task_with_stage_route_and_batch_meta() {
        let mut row = base_row(JobType::Import, Some(LEGACY_IMPORT_DOMAIN_JOB_TYPE), JobStatus::Pending);
        row.domain_job_id = Some("batch-1".into());
        let pending_view = map_tier_a(&row, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert_eq!(pending_view.task_family, TaskCenterFamily::BusinessTask);
        assert!(pending_view.is_active);
        assert_eq!(pending_view.stage.as_deref(), Some("pending"));
        assert_eq!(pending_view.stage_label.as_deref(), Some("等待执行"));
        assert_eq!(pending_view.business_effect_status, BusinessEffectStatus::NotYetApplied);
        assert_eq!(pending_view.target_route.as_deref(), Some("/governance/imports/batch-1"));
        assert_eq!(pending_view.detail_meta, Some(json!({ "batch_id": "batch-1" })));

        row.status = JobStatus::Running;
        let running_view = map_tier_a(&row, &TierAEnrichment { now_secs: 200, ..Default::default() });
        assert_eq!(running_view.task_family, TaskCenterFamily::BusinessTask);
        assert_eq!(running_view.stage.as_deref(), Some("applying"));
        assert_eq!(running_view.stage_label.as_deref(), Some("期初应用中"));

        row.status = JobStatus::Succeeded;
        row.finished_at = Some(250);
        row.success_count = 10;
        let done_view = map_tier_a(&row, &TierAEnrichment { now_secs: 300, ..Default::default() });
        assert_eq!(done_view.task_family, TaskCenterFamily::BusinessTask);
        assert!(!done_view.is_active);
        assert_eq!(done_view.stage.as_deref(), Some("completed"));
        assert_eq!(done_view.stage_label.as_deref(), Some("已完成"));
        assert_eq!(done_view.business_effect_status, BusinessEffectStatus::FullyApplied);
    }
}
