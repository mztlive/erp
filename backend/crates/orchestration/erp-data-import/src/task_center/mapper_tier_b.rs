//! Tier B 异步任务（`ContractImport`、`CatalogAdoptionBatch`、`SalesSelectionPrepareTask`）映射。

use erp_contract::ContractImportSummaryRow;
use erp_contract::entity::recognition::{ImportStage, ImportStatus};
use erp_sales::entity::sales_selection::{
    PrepareStage, PrepareTaskStatus, SalesSelectionBooklet, SalesSelectionPrepareTask,
};
use erp_supply::catalog_adoption::{
    BatchCounts, BatchWorkPhase, BatchWorkStatus, CatalogAdoptionBatch, PreparationStatus,
};
use serde_json::json;

use super::dto::{
    BusinessEffectStatus, TaskCenterFamily, TaskCenterItemView, TaskCenterSource, TaskCenterStatus,
};

/// 将合同识别摘要行映射为统一任务中心视图。
pub(crate) fn map_contract_import(row: &ContractImportSummaryRow) -> TaskCenterItemView {
    let task_no = if !row.command.request_key.trim().is_empty() {
        row.command.request_key.clone()
    } else {
        format!("CI-{}", short_id(&row.base.id))
    };
    let status = match row.status {
        ImportStatus::Ready => TaskCenterStatus::Pending,
        ImportStatus::Processing => TaskCenterStatus::Running,
        ImportStatus::Review => TaskCenterStatus::ReviewPending,
        ImportStatus::Succeeded => TaskCenterStatus::Succeeded,
        ImportStatus::Failed => TaskCenterStatus::Failed,
    };
    let is_active = row.status == ImportStatus::Processing;
    let needs_attention =
        matches!(row.status, ImportStatus::Review | ImportStatus::Failed | ImportStatus::Ready);
    let (stage, stage_label) = match row.status {
        ImportStatus::Succeeded => ("confirmed", "已归档生效"),
        ImportStatus::Review => ("review_pending", "待人工核对确认"),
        ImportStatus::Failed => ("failed", "识别失败"),
        ImportStatus::Ready => ("ready", "待开始识别"),
        ImportStatus::Processing => match row.stage {
            Some(ImportStage::ReadingFile) | None => ("reading_file", "读取合同文件"),
            Some(ImportStage::Ocr) => ("ocr", "OCR 识别中"),
            Some(ImportStage::AiExtract) => ("ai_extract", "AI 字段提取中"),
            Some(ImportStage::PreparingReview) => ("preparing_review", "生成核对草稿"),
        },
    };
    let business_effect_status = if row.status == ImportStatus::Succeeded {
        BusinessEffectStatus::FullyApplied
    } else {
        BusinessEffectStatus::NotYetApplied
    };
    let resume_state = match row.status {
        ImportStatus::Ready | ImportStatus::Processing => "pending",
        ImportStatus::Review => "ready",
        ImportStatus::Succeeded => "confirmed",
        ImportStatus::Failed => "invalid",
    };
    let processed_count =
        if matches!(row.status, ImportStatus::Succeeded | ImportStatus::Review | ImportStatus::Failed) {
            1
        } else {
            0
        };
    let success_count = u64::from(row.status == ImportStatus::Succeeded);
    let failed_count = u64::from(row.status == ImportStatus::Failed);
    let finished_at =
        if matches!(row.status, ImportStatus::Succeeded | ImportStatus::Failed | ImportStatus::Review) {
            Some(row.base.updated_at)
        } else {
            None
        };
    let target_route = row
        .result
        .as_ref()
        .map(|res| format!("/sales/contracts/{}", res.id))
        .or_else(|| Some("/sales/contracts".to_string()));

    TaskCenterItemView {
        id: row.base.id.clone(),
        source: TaskCenterSource::ContractImport,
        task_no,
        task_family: TaskCenterFamily::PreviewImport,
        domain_job_type: "CONTRACT_IMPORT".to_string(),
        transfer_kind: None,
        title: format!("合同识别 · {}", row.source.file_name),
        file_name: Some(row.source.file_name.clone()),
        status,
        is_active,
        needs_attention,
        stage: Some(stage.to_string()),
        stage_label: Some(stage_label.to_string()),
        business_effect_status,
        resume_state: Some(resume_state.to_string()),
        can_cancel: false,
        can_recover: false,
        can_download: false,
        total_count: 1,
        processed_count,
        success_count,
        skipped_count: 0,
        failed_count,
        unknown_count: 0,
        error_summary: row.failure.as_ref().map(|f| f.message.clone()),
        target_route,
        result_expires_at: None,
        started_at: row.started_at,
        finished_at,
        created_at: row.base.created_at,
        version: Some(row.base.version),
        detail_meta: Some(json!({
            "page_count": row.source.page_count,
            "expected_customer_id": row.command.expected_customer_id,
            "revision_target": row.command.revision_target,
            "contract_id": row.result.as_ref().map(|r| r.id.as_str()),
            "contract_no": row.result.as_ref().map(|r| r.contract_no.as_str()),
            "failure_code": row.failure.as_ref().map(|f| f.code.as_str()),
        })),
    }
}

/// 将供应目录入库批次及聚合状态计数映射为统一任务中心视图。
pub(crate) fn map_catalog_adoption_batch(
    batch: &CatalogAdoptionBatch,
    counts: &BatchCounts,
    connection_code: Option<&str>,
) -> TaskCenterItemView {
    let prep = batch.preparation.as_ref();
    let work = batch.work.as_ref();

    let prep_active =
        prep.is_some_and(|p| matches!(p.status, PreparationStatus::Queued | PreparationStatus::Preparing));
    let work_active = work.is_some_and(|w| w.status == BatchWorkStatus::Running);
    let is_active = prep_active || work_active || batch.execution_pending || counts.processing > 0;

    let status = if let Some(p) = prep.filter(|p| p.status == PreparationStatus::Queued) {
        let _ = p;
        TaskCenterStatus::Pending
    } else if prep.is_some_and(|p| p.status == PreparationStatus::Preparing) {
        TaskCenterStatus::Running
    } else if prep.is_some_and(|p| p.status == PreparationStatus::Failed) {
        TaskCenterStatus::Failed
    } else if prep.is_some_and(|p| p.status == PreparationStatus::Cancelled) {
        TaskCenterStatus::Cancelled
    } else if work_active || batch.execution_pending || counts.processing > 0 {
        TaskCenterStatus::Running
    } else if work.is_some_and(|w| w.status == BatchWorkStatus::Failed) {
        TaskCenterStatus::Failed
    } else if !batch.submitted {
        TaskCenterStatus::ReviewPending
    } else if counts.unknown > 0 || (counts.failed > 0 && counts.succeeded > 0) {
        TaskCenterStatus::PartiallySucceeded
    } else if counts.failed > 0 {
        TaskCenterStatus::Failed
    } else {
        TaskCenterStatus::Succeeded
    };

    let business_effect_status = if counts.unknown > 0 {
        BusinessEffectStatus::UnknownNeedsReconcile
    } else if status == TaskCenterStatus::Succeeded
        && batch.submitted
        && counts.succeeded > 0
        && counts.draft == 0
        && counts.ready == 0
        && counts.failed == 0
        && counts.unknown == 0
        && !is_active
        && !batch.work.as_ref().is_some_and(|w| w.status == BatchWorkStatus::Failed)
    {
        BusinessEffectStatus::FullyApplied
    } else if counts.succeeded > 0 {
        BusinessEffectStatus::PartiallyApplied
    } else {
        BusinessEffectStatus::NotYetApplied
    };

    let needs_attention = !is_active
        && (matches!(status, TaskCenterStatus::Failed | TaskCenterStatus::ReviewPending)
            || counts.unknown > 0
            || counts.failed > 0);

    let (stage, stage_label) = if prep_active
        || prep.is_some_and(|p| matches!(p.status, PreparationStatus::Failed | PreparationStatus::Cancelled))
    {
        ("preparation", "准备商品范围")
    } else if let Some(w) = work.filter(|w| w.status != BatchWorkStatus::Completed) {
        match w.phase {
            BatchWorkPhase::Saving => ("saving", "保存草稿"),
            BatchWorkPhase::Reviewing => ("reviewing", "生成预览"),
            BatchWorkPhase::Finalizing => ("finalizing", "执行入库"),
        }
    } else if !batch.submitted {
        ("reviewing", "待确认入库")
    } else if counts.unknown > 0 {
        ("reconcile_required", "结果待核对")
    } else {
        ("completed", "处理完成")
    };

    let can_cancel = is_active
        && prep.is_some_and(|p| matches!(p.status, PreparationStatus::Queued | PreparationStatus::Preparing));
    let can_recover = !is_active && counts.unknown > 0;

    let total_count = counts.total.max(batch.selected_count) as u64;
    let processed_count = if let Some(p) = prep.filter(|_| prep_active) {
        p.completed as u64
    } else if let Some(w) = work.filter(|_| work_active) {
        w.completed as u64
    } else {
        (counts.succeeded + counts.failed + counts.unknown + counts.skipped + counts.excluded) as u64
    };
    let success_count = counts.succeeded as u64;
    let skipped_count = (counts.skipped + counts.excluded) as u64;
    let failed_count = (counts.failed + counts.unknown) as u64;
    let unknown_count = counts.unknown as u64;
    let error_summary = work.and_then(|w| w.error.clone()).or_else(|| prep.and_then(|p| p.error.clone()));
    let finished_at = if !is_active
        && (batch.submitted
            || prep.is_some_and(|p| {
                matches!(p.status, PreparationStatus::Cancelled | PreparationStatus::Failed)
            })) {
        Some(batch.base.updated_at)
    } else {
        None
    };

    TaskCenterItemView {
        id: batch.base.id.clone(),
        source: TaskCenterSource::CatalogAdoptionBatch,
        task_no: batch.batch_no.clone(),
        task_family: TaskCenterFamily::BatchWrite,
        domain_job_type: "CATALOG_ADOPTION_BATCH".to_string(),
        transfer_kind: None,
        title: format!("目录入库 · {}", connection_code.unwrap_or(&batch.batch_no)),
        file_name: None,
        status,
        is_active,
        needs_attention,
        stage: Some(stage.to_string()),
        stage_label: Some(stage_label.to_string()),
        business_effect_status,
        resume_state: None,
        can_cancel,
        can_recover,
        can_download: false,
        total_count,
        processed_count,
        success_count,
        skipped_count,
        failed_count,
        unknown_count,
        error_summary,
        target_route: Some(format!(
            "/supplier-api/catalog/adoptions/{}?connectionId={}",
            batch.base.id, batch.connection_id
        )),
        result_expires_at: None,
        started_at: batch.draft_started_at.and_then(|ts| u64::try_from(ts).ok()),
        finished_at,
        created_at: batch.base.created_at,
        version: Some(batch.base.version),
        detail_meta: Some(json!({
            "connection_id": batch.connection_id,
            "connection_code": connection_code,
            "supplier_id": batch.supplier_id,
            "submitted": batch.submitted,
            "prep_status": prep.map(|p| p.status),
            "work_phase": work.map(|w| w.phase),
            "work_status": work.map(|w| w.status),
            "ready_count": counts.ready,
            "draft_count": counts.draft,
        })),
    }
}

/// 将销售选品准备任务映射为统一任务中心视图。
pub(crate) fn map_sales_selection_prepare(
    task: &SalesSelectionPrepareTask,
    booklet: Option<&SalesSelectionBooklet>,
) -> TaskCenterItemView {
    let status = match task.status {
        PrepareTaskStatus::Queued => TaskCenterStatus::Pending,
        PrepareTaskStatus::Running => TaskCenterStatus::Running,
        PrepareTaskStatus::Succeeded => TaskCenterStatus::Succeeded,
        PrepareTaskStatus::Failed => TaskCenterStatus::Failed,
    };
    let is_active = task.status.is_active();
    let needs_attention = task.status == PrepareTaskStatus::Failed;
    let stage = match task.stage {
        PrepareStage::Queued => "queued",
        PrepareStage::Snapshot => "snapshot",
        PrepareStage::Search => "search",
        PrepareStage::Images => "images",
        PrepareStage::Write => "write",
    };
    let business_effect_status = if task.status == PrepareTaskStatus::Succeeded {
        BusinessEffectStatus::FullyApplied
    } else {
        BusinessEffectStatus::NotYetApplied
    };
    let total_count = booklet.map_or(1, |b| b.tiers.len().max(1) as u64);
    let completed = (task.completed_tier_count as u64).min(total_count);
    let (processed_count, success_count) = if task.status == PrepareTaskStatus::Succeeded {
        (total_count, total_count)
    } else {
        (completed, completed)
    };
    let failed_count = u64::from(task.status == PrepareTaskStatus::Failed);
    let title = match booklet {
        Some(b) => format!("选品册准备 · {}", b.customer_name),
        None => "选品册准备".to_string(),
    };

    TaskCenterItemView {
        id: task.base.id.clone(),
        source: TaskCenterSource::SalesSelectionPrepare,
        task_no: format!("SEL-{}", short_id(&task.base.id)),
        task_family: TaskCenterFamily::BusinessTask,
        domain_job_type: "SALES_SELECTION_PREPARE".to_string(),
        transfer_kind: None,
        title,
        file_name: None,
        status,
        is_active,
        needs_attention,
        stage: Some(stage.to_string()),
        stage_label: Some(task.stage.label().to_string()),
        business_effect_status,
        resume_state: None,
        can_cancel: false,
        can_recover: false,
        can_download: false,
        total_count,
        processed_count,
        success_count,
        skipped_count: 0,
        failed_count,
        unknown_count: 0,
        error_summary: task.failure_reason.clone(),
        target_route: Some(format!("/sales/selection/{}", task.booklet_id)),
        result_expires_at: None,
        started_at: Some(task.base.created_at),
        finished_at: task.finished_at.map(|at| at.unix_secs().max(0) as u64),
        created_at: task.base.created_at,
        version: Some(task.base.version),
        detail_meta: Some(json!({
            "booklet_id": task.booklet_id.as_ref(),
            "customer_name": booklet.map(|b| b.customer_name.as_str()),
            "booklet_status": booklet.map(|b| b.status),
            "kind": task.kind,
            "result_batch_id": task.result_batch_id.as_deref(),
            "tier_reports_count": task.tier_reports.len(),
        })),
    }
}

fn short_id(id: &str) -> &str {
    let mut end = id.len().min(8);
    while end > 0 && !id.is_char_boundary(end) {
        end -= 1;
    }
    &id[..end]
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_contract::UploadContractView;
    use erp_contract::entity::recognition::{ImportCommand, ImportFailure, ImportSource};
    use erp_core::common::time::Instant;
    use erp_core::ids::{CustomerAccountId, SalesSelectionBookletId, SalesSelectionPrepareTaskId, SkuId};
    use erp_sales::entity::sales_selection::{
        BookletStatus, PoolSource, PoolSourceKind, PrepareKind, SalesSelectionBooklet,
        SalesSelectionBookletData, SalesSelectionPrepareTaskData, SelectionForm, SubmitMode, TierRule,
    };
    use erp_supply::catalog_adoption::{
        BatchDefaults, BatchPreparation, BatchPricing, BatchWork, CatalogAdoptionBatch, FillPolicy,
    };

    use super::*;

    fn contract_summary(status: ImportStatus, stage: Option<ImportStage>) -> ContractImportSummaryRow {
        let mut base = BaseModel::new("ci-1234567890".into());
        base.created_at = 100;
        base.updated_at = 200;
        ContractImportSummaryRow {
            base,
            owner_id: "user-1".into(),
            command: ImportCommand {
                request_key: "req-key-001".into(),
                expected_customer_id: None,
                revision_target: None,
            },
            source: ImportSource {
                file_asset_id: "fa-1".into(),
                file_name: "年度协议.pdf".into(),
                sha256: "abc".into(),
                page_count: 5,
            },
            status,
            stage,
            started_at: Some(110),
            failure: None,
            result: None,
            customer_id: None,
        }
    }

    #[test]
    fn contract_import_review_is_not_yet_applied_until_confirmed() {
        let processing =
            map_contract_import(&contract_summary(ImportStatus::Processing, Some(ImportStage::AiExtract)));
        assert!(processing.is_active);
        assert_eq!(processing.business_effect_status, BusinessEffectStatus::NotYetApplied);
        assert_eq!(processing.stage.as_deref(), Some("ai_extract"));

        let review =
            map_contract_import(&contract_summary(ImportStatus::Review, Some(ImportStage::PreparingReview)));
        assert!(!review.is_active);
        assert!(review.needs_attention);
        assert_eq!(review.status, TaskCenterStatus::ReviewPending);
        assert_eq!(review.business_effect_status, BusinessEffectStatus::NotYetApplied);
        assert_eq!(review.resume_state.as_deref(), Some("ready"));

        let mut confirmed_row = contract_summary(ImportStatus::Succeeded, None);
        confirmed_row.result = Some(UploadContractView {
            id: "contract-9".into(),
            contract_no: "HT-009".into(),
            revision_id: "rev-1".into(),
            revision_no: 1,
            file_asset_id: "fa-1".into(),
            file_name: "年度协议.pdf".into(),
            created_at: 200,
        });
        let confirmed = map_contract_import(&confirmed_row);
        assert!(!confirmed.is_active);
        assert!(!confirmed.needs_attention);
        assert_eq!(confirmed.business_effect_status, BusinessEffectStatus::FullyApplied);
        assert_eq!(confirmed.target_route.as_deref(), Some("/sales/contracts/contract-9"));

        let mut failed_row = contract_summary(ImportStatus::Failed, Some(ImportStage::Ocr));
        failed_row.failure = Some(ImportFailure::new("OCR_ERR", "PDF 无法读取"));
        let failed = map_contract_import(&failed_row);
        assert!(!failed.is_active);
        assert!(failed.needs_attention);
        assert_eq!(failed.error_summary.as_deref(), Some("PDF 无法读取"));
    }

    #[test]
    fn catalog_adoption_batch_maps_unknown_and_preparation_states() {
        let mut batch = CatalogAdoptionBatch {
            base: BaseModel::new("batch-1".into()),
            batch_no: "AB-001".into(),
            connection_id: "conn-1".into(),
            supplier_id: "sup-1".into(),
            actor_id: "user-1".into(),
            selection_filter: None,
            selected_count: 10,
            excluded_ids: vec![],
            rules: BatchPricing::default(),
            fill_policy: FillPolicy::default(),
            defaults: BatchDefaults::default(),
            step: "done".into(),
            preview_version: Some(1),
            submitted: true,
            selection_complete: true,
            preparation: Some(BatchPreparation::new("rk".into(), "fp".into())),
            work: Some(BatchWork {
                id: "w1".into(),
                claimed: true,
                actor_id: "user-1".into(),
                phase: BatchWorkPhase::Finalizing,
                status: BatchWorkStatus::Completed,
                completed: 10,
                total: 10,
                after: "10".into(),
                generation: 1,
                previous_preview: Some(1),
                review_after_save: false,
                error: None,
            }),
            execution_pending: false,
            confirmations: vec![],
            draft_operation: None,
            draft_started_at: None,
            inactive_pricing: None,
            published_operations: vec![],
        };
        if let Some(prep) = batch.preparation.as_mut() {
            prep.status = PreparationStatus::Ready;
        }
        let counts = BatchCounts { total: 10, succeeded: 8, unknown: 2, ..Default::default() };
        let view = map_catalog_adoption_batch(&batch, &counts, Some("CN-A"));
        assert!(!view.is_active);
        assert!(view.needs_attention);
        assert!(view.can_recover);
        assert!(!view.can_cancel);
        assert_eq!(view.status, TaskCenterStatus::PartiallySucceeded);
        assert_eq!(view.business_effect_status, BusinessEffectStatus::UnknownNeedsReconcile);
        assert_eq!(view.unknown_count, 2);
        assert_eq!(view.title, "目录入库 · CN-A");
        assert_eq!(
            view.target_route.as_deref(),
            Some("/supplier-api/catalog/adoptions/batch-1?connectionId=conn-1")
        );

        batch.preparation.as_mut().unwrap().status = PreparationStatus::Preparing;
        let prep_view = map_catalog_adoption_batch(&batch, &BatchCounts::default(), None);
        assert!(prep_view.is_active);
        assert!(prep_view.can_cancel);
        assert_eq!(prep_view.stage.as_deref(), Some("preparation"));
    }

    #[test]
    fn catalog_adoption_batch_requires_submitted_succeeded_and_no_draft_for_fully_applied() {
        let mut batch = CatalogAdoptionBatch {
            base: BaseModel::new("batch-2".into()),
            batch_no: "AB-002".into(),
            connection_id: "conn-1".into(),
            supplier_id: "sup-1".into(),
            actor_id: "user-1".into(),
            selection_filter: None,
            selected_count: 5,
            excluded_ids: vec![],
            rules: BatchPricing::default(),
            fill_policy: FillPolicy::default(),
            defaults: BatchDefaults::default(),
            step: "done".into(),
            preview_version: Some(1),
            submitted: true,
            selection_complete: true,
            preparation: Some(BatchPreparation::new("rk".into(), "fp".into())),
            work: Some(BatchWork {
                id: "w2".into(),
                claimed: true,
                actor_id: "user-1".into(),
                phase: BatchWorkPhase::Finalizing,
                status: BatchWorkStatus::Completed,
                completed: 5,
                total: 5,
                after: "5".into(),
                generation: 1,
                previous_preview: Some(1),
                review_after_save: false,
                error: None,
            }),
            execution_pending: false,
            confirmations: vec![],
            draft_operation: None,
            draft_started_at: None,
            inactive_pricing: None,
            published_operations: vec![],
        };
        if let Some(prep) = batch.preparation.as_mut() {
            prep.status = PreparationStatus::Ready;
        }

        // 1. counts.draft > 0 with counts.succeeded > 0 => PartiallyApplied
        let draft_counts = BatchCounts { total: 5, succeeded: 3, draft: 2, ..Default::default() };
        let draft_view = map_catalog_adoption_batch(&batch, &draft_counts, Some("CN-B"));
        assert_eq!(draft_view.business_effect_status, BusinessEffectStatus::PartiallyApplied);

        // 2. !batch.submitted with counts.succeeded > 0 => PartiallyApplied (ReviewPending)
        let mut unsubmitted = batch.clone();
        unsubmitted.submitted = false;
        let full_counts = BatchCounts { total: 5, succeeded: 5, ..Default::default() };
        let unsubmitted_view = map_catalog_adoption_batch(&unsubmitted, &full_counts, Some("CN-B"));
        assert_eq!(unsubmitted_view.status, TaskCenterStatus::ReviewPending);
        assert_eq!(unsubmitted_view.business_effect_status, BusinessEffectStatus::PartiallyApplied);

        // 3. BatchWorkStatus::Failed with counts.succeeded > 0 => PartiallyApplied (Failed)
        let mut failed_work = batch.clone();
        failed_work.work.as_mut().unwrap().status = BatchWorkStatus::Failed;
        let failed_view = map_catalog_adoption_batch(&failed_work, &full_counts, Some("CN-B"));
        assert_eq!(failed_view.status, TaskCenterStatus::Failed);
        assert_eq!(failed_view.business_effect_status, BusinessEffectStatus::PartiallyApplied);

        // 4. Clean submitted + completed + zero draft/ready/failed/unknown => FullyApplied
        let clean_view = map_catalog_adoption_batch(&batch, &full_counts, Some("CN-B"));
        assert_eq!(clean_view.status, TaskCenterStatus::Succeeded);
        assert_eq!(clean_view.business_effect_status, BusinessEffectStatus::FullyApplied);
    }

    #[test]
    fn sales_selection_prepare_maps_stage_tiers_and_booklet_route() {
        let mut task = SalesSelectionPrepareTask::queued(
            SalesSelectionPrepareTaskId::new("prep-1234567890"),
            SalesSelectionPrepareTaskData {
                booklet_id: SalesSelectionBookletId::new("booklet-7"),
                booklet_version: 1,
                kind: PrepareKind::FirstPrepare,
                tier_ids: vec![],
                idempotency_key: "idem-1".into(),
                request_hash: "hash-1".into(),
                seed: 1,
                now: Instant::from_unix_secs(100),
            },
        );
        task.mark_running(Instant::from_unix_secs(105)).unwrap();
        task.stage = PrepareStage::Search;
        task.completed_tier_count = 1;

        let booklet = SalesSelectionBooklet::new(
            SalesSelectionBookletId::new("booklet-7"),
            SalesSelectionBookletData {
                customer_id: CustomerAccountId::new("cust-1"),
                customer_no: "C001".into(),
                customer_name: "测试客户".into(),
                sales_owner_user_id: "user-1".into(),
                business_org_unit_id: "org-1".into(),
                form: SelectionForm::Package,
                submit_mode: SubmitMode::ByQuantity,
                access_password_hash: None,
                pool_source: PoolSource {
                    kind: PoolSourceKind::Selection,
                    filter: None,
                    sku_ids: Some(vec![SkuId::new("sku-1")]),
                },
                tiers: vec![
                    TierRule {
                        tier_id: "t1".into(),
                        name: "A".into(),
                        target_amount: "100".parse().unwrap(),
                        tolerance: "10".parse().unwrap(),
                        expected_count: 1,
                        sku_count: 2,
                    },
                    TierRule {
                        tier_id: "t2".into(),
                        name: "B".into(),
                        target_amount: "200".parse().unwrap(),
                        tolerance: "10".parse().unwrap(),
                        expected_count: 1,
                        sku_count: 2,
                    },
                ],
                created_by: "user-1".into(),
            },
        )
        .unwrap();

        let view = map_sales_selection_prepare(&task, Some(&booklet));
        assert!(view.is_active);
        assert!(!view.needs_attention);
        assert_eq!(view.status, TaskCenterStatus::Running);
        assert_eq!(view.stage.as_deref(), Some("search"));
        assert_eq!(view.stage_label.as_deref(), Some("组合搜索"));
        assert_eq!(view.total_count, 2);
        assert_eq!(view.processed_count, 1);
        assert_eq!(view.title, "选品册准备 · 测试客户");
        assert_eq!(view.target_route.as_deref(), Some("/sales/selection/booklet-7"));
        assert_eq!(view.business_effect_status, BusinessEffectStatus::NotYetApplied);
        assert_eq!(booklet.status, BookletStatus::Draft);
    }

    #[test]
    fn catalog_adoption_batch_failed_preparation_is_not_cancellable() {
        let mut prep = BatchPreparation::new("rk-fail".into(), "fp-fail".into());
        prep.status = PreparationStatus::Failed;
        prep.error = Some("外部目录拉取失败".into());

        let batch = CatalogAdoptionBatch {
            base: BaseModel::new("batch-prep-fail".into()),
            batch_no: "AB-FAIL".into(),
            connection_id: "conn-1".into(),
            supplier_id: "sup-1".into(),
            actor_id: "user-1".into(),
            selection_filter: None,
            selected_count: 10,
            excluded_ids: vec![],
            rules: BatchPricing::default(),
            fill_policy: FillPolicy::default(),
            defaults: BatchDefaults::default(),
            step: "prepare".into(),
            preview_version: None,
            submitted: false,
            selection_complete: false,
            preparation: Some(prep),
            work: None,
            execution_pending: false,
            confirmations: vec![],
            draft_operation: None,
            draft_started_at: None,
            inactive_pricing: None,
            published_operations: vec![],
        };

        let view = map_catalog_adoption_batch(&batch, &BatchCounts::default(), Some("CN-F"));
        assert!(!view.is_active);
        assert!(view.needs_attention);
        assert_eq!(view.status, TaskCenterStatus::Failed);
        assert!(!view.can_cancel);
    }
}
