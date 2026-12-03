//! 统一任务中心聚合四类本人任务，先统计和分页，再补齐当页展示资料。

use std::collections::{HashMap, HashSet};

use application_core::AuditActor;
use erp_contract::{find_summary_owned, list_summaries_by_owner};
use erp_core::common::time::Instant;
use erp_core::ids::{BackgroundJobId, FileAssetId};
use erp_sales::entity::sales_selection::SalesSelectionBooklet;
use erp_sales::repository::{
    SalesSelectionBookletRepositoryExt, SalesSelectionExt, SalesSelectionPrepareTaskRepositoryExt,
};
use erp_supply::catalog_adoption::{
    BatchCounts, batch_counts_by_batches, find_batch_by_actor, list_batches_by_actor,
};
use erp_supply::repository::supplier_api::find_connection_codes_by_ids;
use erp_support::repository::BackgroundJobRow;
use erp_support::repository::prelude::*;
use erp_support::{
    BulkJobExt, FileAssetExt, JobStatus, JobType, PRODUCT_IMPORT_DOMAIN_JOB_TYPE,
    SUPPLIER_CATALOG_SYNC_JOB_TYPE, SUPPLIER_HEALTH_CHECK_JOB_TYPE,
};
use futures_util::stream::{self, StreamExt};
use mongodb::Database;
use persistence_core::NoTransaction;
use validator::Validate;

use super::dto::{TaskCenterItemView, TaskCenterListParams, TaskCenterPageView, TaskCenterSource};
use super::mapper_tier_a::{
    BRAND_IMPORT_DOMAIN_JOB_TYPE, DATA_TRANSFER_DOMAIN_JOB_TYPE, LivePreviewResume,
    SUPPLIER_IMPORT_DOMAIN_JOB_TYPE, TierAEnrichment, job_to_row, map_tier_a, resolve_transfer_kind,
};
use super::mapper_tier_b::{map_catalog_adoption_batch, map_contract_import, map_sales_selection_prepare};
use crate::Result;
use crate::data_transfer::{
    CONTEXT_FORMAT, ContextInput, DataTransferProcess, TransferResumeState, decode_context,
};

/// 跨 Tier A 与 Tier B 聚合当前认证账号的后台任务列表与单条详情。
#[derive(Clone)]
pub struct TaskCenterService {
    db: Database,
    data_transfer: DataTransferProcess,
}

struct TierAState {
    contexts: HashMap<String, ContextInput>,
    live_resumes: HashMap<String, LivePreviewResume>,
    unknown_counts: HashMap<String, u64>,
    now_secs: i64,
}

impl TierAState {
    fn enrichment(&self, row: &BackgroundJobRow) -> TierAEnrichment<'_> {
        TierAEnrichment {
            context: self.contexts.get(&row.id),
            live_resume: self.live_resumes.get(&row.id),
            unknown_count: self.unknown_counts.get(&row.id).copied().unwrap_or(0),
            now_secs: self.now_secs,
            ..Default::default()
        }
    }
}

impl TaskCenterService {
    /// 装配统一任务中心服务，复用共享数据库实例与文件传输流程。
    pub fn new(db: Database, data_transfer: DataTransferProcess) -> Self {
        Self { db, data_transfer }
    }

    /// 分页查询当前认证账号的统一任务中心列表，并在全量任务上统计 `active_count` 与 `attention_count`。
    pub async fn list(
        &self,
        params: &TaskCenterListParams,
        actor: &AuditActor,
    ) -> Result<TaskCenterPageView> {
        params.validate()?;
        let page = params.resolved_page();
        let page_size = params.resolved_page_size();
        let owner = actor.id();

        let (jobs, contract_rows, adoption_batches, prepare_tasks) = tokio::try_join!(
            fetch_jobs(&self.db, owner),
            fetch_contract_summaries(&self.db, owner),
            fetch_adoption_batches(&self.db, owner),
            fetch_prepare_tasks(&self.db, owner),
        )?;

        let batch_ids: Vec<&str> = adoption_batches.iter().map(|b| b.base.id.as_str()).collect();
        let (tier_a, batch_counts) =
            tokio::try_join!(self.tier_a_state(&jobs, actor), fetch_batch_counts(&self.db, &batch_ids),)?;
        let empty_counts = BatchCounts::default();

        let mut all_items = Vec::with_capacity(
            jobs.len() + contract_rows.len() + adoption_batches.len() + prepare_tasks.len(),
        );
        all_items.extend(jobs.iter().map(|row| map_tier_a(row, &tier_a.enrichment(row))));
        all_items.extend(contract_rows.iter().map(map_contract_import));
        all_items.extend(adoption_batches.iter().map(|batch| {
            let counts = batch_counts.get(&batch.base.id).unwrap_or(&empty_counts);
            map_catalog_adoption_batch(batch, counts, None)
        }));
        all_items.extend(prepare_tasks.iter().map(|task| map_sales_selection_prepare(task, None)));

        let mut page = assemble_page(all_items, params, page, page_size);
        if page.items.is_empty() {
            return Ok(page);
        }

        let visible: HashSet<_> = page.items.iter().map(|item| (item.source, item.id.as_str())).collect();
        let jobs: Vec<_> = jobs
            .iter()
            .filter(|job| visible.contains(&(TaskCenterSource::BackgroundJob, job.id.as_str())))
            .collect();
        let batches: HashMap<_, _> = adoption_batches
            .iter()
            .filter(|batch| {
                visible.contains(&(TaskCenterSource::CatalogAdoptionBatch, batch.base.id.as_str()))
            })
            .map(|batch| (batch.base.id.as_str(), batch))
            .collect();
        let tasks: HashMap<_, _> = prepare_tasks
            .iter()
            .filter(|task| {
                visible.contains(&(TaskCenterSource::SalesSelectionPrepare, task.base.id.as_str()))
            })
            .map(|task| (task.base.id.as_str(), task))
            .collect();
        let connection_ids: Vec<_> = batches.values().map(|b| b.connection_id.as_str()).collect();
        let booklet_ids: Vec<_> = tasks.values().map(|t| t.booklet_id.as_ref()).collect();

        let (job_views, connection_codes, booklets) = tokio::try_join!(
            self.enrich_and_map_tier_a(&jobs, &tier_a),
            fetch_connection_codes(&self.db, &connection_ids),
            fetch_booklets(&self.db, &booklet_ids),
        )?;
        let mut job_views: HashMap<_, _> =
            job_views.into_iter().map(|view| (view.id.clone(), view)).collect();
        let booklet_map: HashMap<_, _> = booklets.iter().map(|b| (b.base.id.as_str(), b)).collect();

        for item in &mut page.items {
            match item.source {
                TaskCenterSource::BackgroundJob => {
                    if let Some(view) = job_views.remove(&item.id) {
                        *item = view;
                    }
                },
                TaskCenterSource::CatalogAdoptionBatch => {
                    let batch = batches[item.id.as_str()];
                    let counts = batch_counts.get(&item.id).unwrap_or(&empty_counts);
                    let code = connection_codes.get(&batch.connection_id).map(String::as_str);
                    *item = map_catalog_adoption_batch(batch, counts, code);
                },
                TaskCenterSource::SalesSelectionPrepare => {
                    let task = tasks[item.id.as_str()];
                    let booklet = booklet_map.get(task.booklet_id.as_ref()).copied();
                    *item = map_sales_selection_prepare(task, booklet);
                },
                TaskCenterSource::ContractImport => {},
            }
        }

        Ok(page)
    }

    /// 按来源与主键读取单条属于当前认证账号的任务视图；缺失或非本人统一返回 `NotFound`。
    pub async fn detail(
        &self,
        source: TaskCenterSource,
        id: &str,
        actor: &AuditActor,
    ) -> Result<TaskCenterItemView> {
        let owner = actor.id();
        match source {
            TaskCenterSource::BackgroundJob => {
                let Some(job) = self.db.background_jobs().find_by_id(id, &mut NoTransaction).await? else {
                    return Err(crate::errors::messages::shared::task_not_found());
                };
                if job.requested_by != owner {
                    return Err(crate::errors::messages::shared::task_not_found());
                }
                let rows = [job_to_row(job)];
                let state = self.tier_a_state(&rows, actor).await?;
                let mut mapped = self.enrich_and_map_tier_a(&[&rows[0]], &state).await?;
                mapped.pop().ok_or_else(crate::errors::messages::shared::task_not_found)
            },
            TaskCenterSource::ContractImport => {
                let row = find_summary_owned(&self.db, owner, id, &mut NoTransaction)
                    .await?
                    .ok_or_else(crate::errors::messages::shared::task_not_found)?;
                Ok(map_contract_import(&row))
            },
            TaskCenterSource::CatalogAdoptionBatch => {
                let batch = find_batch_by_actor(&self.db, owner, id, &mut NoTransaction)
                    .await?
                    .ok_or_else(crate::errors::messages::shared::task_not_found)?;
                let batch_id = [batch.base.id.as_str()];
                let conn_id = [batch.connection_id.as_str()];
                let (counts_map, conn_codes) = tokio::try_join!(
                    fetch_batch_counts(&self.db, &batch_id),
                    fetch_connection_codes(&self.db, &conn_id),
                )?;
                let counts = counts_map.get(&batch.base.id).cloned().unwrap_or_default();
                let conn_code = conn_codes.get(&batch.connection_id).map(String::as_str);
                Ok(map_catalog_adoption_batch(&batch, &counts, conn_code))
            },
            TaskCenterSource::SalesSelectionPrepare => {
                let task = self
                    .db
                    .sales_selection_prepare_tasks()
                    .find_by_actor(owner, id, &mut NoTransaction)
                    .await?
                    .ok_or_else(crate::errors::messages::shared::task_not_found)?;
                let booklet_ids = [task.booklet_id.as_ref()];
                let booklets =
                    self.db.sales_selection_booklets().find_by_ids(&booklet_ids, &mut NoTransaction).await?;
                Ok(map_sales_selection_prepare(&task, booklets.first()))
            },
        }
    }

    async fn tier_a_state(&self, jobs: &[BackgroundJobRow], actor: &AuditActor) -> Result<TierAState> {
        let now_secs = Instant::now().unix_secs();

        let data_transfer_ids: Vec<BackgroundJobId> = jobs
            .iter()
            .filter(|j| j.domain_job_type.as_deref() == Some(DATA_TRANSFER_DOMAIN_JOB_TYPE))
            .map(|j| BackgroundJobId::new(j.id.clone()))
            .collect();
        let unknown_job_ids: Vec<BackgroundJobId> = jobs
            .iter()
            .filter(|j| j.job_type != JobType::Export)
            .map(|j| BackgroundJobId::new(j.id.clone()))
            .collect();
        let (raw_inputs, unknown_counts) = tokio::try_join!(
            fetch_job_inputs(&self.db, &data_transfer_ids),
            fetch_unknown_counts(&self.db, &unknown_job_ids),
        )?;
        let contexts: HashMap<String, ContextInput> = raw_inputs
            .into_iter()
            .filter_map(|(id, bytes)| decode_context(&bytes).ok().map(|ctx| (id, ctx)))
            .collect();

        // 待处理计数需要实时续办状态；新任务以事务内保存的轻量结果摘要核验。
        let preview_candidates: Vec<_> = jobs
            .iter()
            .filter(|row| {
                let kind = resolve_transfer_kind(row, contexts.get(&row.id));
                kind.is_some_and(|kind| kind.is_preview())
                    && row.finished_at.is_some()
                    && matches!(row.status, JobStatus::Succeeded | JobStatus::PartiallySucceeded)
                    && row.result_expires_at.is_none_or(|exp| now_secs < 0 || exp > now_secs as u64)
            })
            .map(|row| (row.id.clone(), row.result_expires_at))
            .collect();
        let live_resumes = stream::iter(preview_candidates)
            .map(|(id, expires_at)| {
                resolve_preview_resume(self.data_transfer.clone(), id, expires_at, actor.clone(), now_secs)
            })
            .buffer_unordered(8)
            .collect()
            .await;

        Ok(TierAState { contexts, live_resumes, unknown_counts, now_secs })
    }

    async fn enrich_and_map_tier_a(
        &self,
        jobs: &[&BackgroundJobRow],
        state: &TierAState,
    ) -> Result<Vec<TaskCenterItemView>> {
        if jobs.is_empty() {
            return Ok(Vec::new());
        }
        let file_asset_ids: Vec<FileAssetId> = jobs
            .iter()
            .filter(|j| {
                j.domain_job_type.as_deref() == Some(PRODUCT_IMPORT_DOMAIN_JOB_TYPE)
                    || j.domain_job_type.is_none()
            })
            .filter_map(|j| j.input_file_asset_id.as_ref().map(|id| FileAssetId::new(id.clone())))
            .collect();
        let worksheet_job_ids: Vec<BackgroundJobId> = jobs
            .iter()
            .filter(|j| {
                matches!(
                    j.domain_job_type.as_deref(),
                    Some(BRAND_IMPORT_DOMAIN_JOB_TYPE | SUPPLIER_IMPORT_DOMAIN_JOB_TYPE)
                )
            })
            .map(|j| BackgroundJobId::new(j.id.clone()))
            .collect();
        let connection_ids: Vec<&str> = jobs
            .iter()
            .filter(|j| {
                matches!(
                    j.domain_job_type.as_deref(),
                    Some(SUPPLIER_HEALTH_CHECK_JOB_TYPE | SUPPLIER_CATALOG_SYNC_JOB_TYPE)
                )
            })
            .filter_map(|j| j.domain_job_id.as_deref())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();

        let (file_assets, first_worksheets, connection_codes) = tokio::try_join!(
            fetch_file_assets(&self.db, &file_asset_ids),
            fetch_first_worksheets(&self.db, &worksheet_job_ids),
            fetch_connection_codes(&self.db, &connection_ids),
        )?;
        let file_name_map: HashMap<String, String> =
            file_assets.into_iter().map(|asset| (asset.base.id, asset.file_name)).collect();

        Ok(jobs
            .iter()
            .map(|row| {
                let enrichment = TierAEnrichment {
                    input_file_name: row
                        .input_file_asset_id
                        .as_ref()
                        .and_then(|id| file_name_map.get(id))
                        .map(String::as_str),
                    first_worksheet: first_worksheets.get(&row.id).map(String::as_str),
                    connection_code: row
                        .domain_job_id
                        .as_ref()
                        .and_then(|id| connection_codes.get(id))
                        .map(String::as_str),
                    ..state.enrichment(row)
                };
                map_tier_a(row, &enrichment)
            })
            .collect())
    }
}

async fn fetch_jobs(db: &Database, owner: &str) -> Result<Vec<BackgroundJobRow>> {
    let mut tx = NoTransaction;
    Ok(db.background_jobs().list_by_requester(owner, None, &mut tx).await?)
}

async fn fetch_contract_summaries(
    db: &Database,
    owner: &str,
) -> Result<Vec<erp_contract::ContractImportSummaryRow>> {
    let mut tx = NoTransaction;
    Ok(list_summaries_by_owner(db, owner, &mut tx).await?)
}

async fn fetch_adoption_batches(
    db: &Database,
    owner: &str,
) -> Result<Vec<erp_supply::catalog_adoption::CatalogAdoptionBatch>> {
    let mut tx = NoTransaction;
    Ok(list_batches_by_actor(db, owner, &mut tx).await?)
}

async fn fetch_prepare_tasks(
    db: &Database,
    owner: &str,
) -> Result<Vec<erp_sales::entity::sales_selection::SalesSelectionPrepareTask>> {
    let mut tx = NoTransaction;
    Ok(db.sales_selection_prepare_tasks().list_by_actor(owner, &mut tx).await?)
}

async fn fetch_batch_counts(db: &Database, batch_ids: &[&str]) -> Result<HashMap<String, BatchCounts>> {
    let mut tx = NoTransaction;
    Ok(batch_counts_by_batches(db, batch_ids, &mut tx).await?)
}

async fn fetch_connection_codes(db: &Database, ids: &[&str]) -> Result<HashMap<String, String>> {
    let mut tx = NoTransaction;
    Ok(find_connection_codes_by_ids(db, ids, &mut tx).await?)
}

async fn fetch_booklets(db: &Database, ids: &[&str]) -> Result<Vec<SalesSelectionBooklet>> {
    let mut tx = NoTransaction;
    Ok(db.sales_selection_booklets().find_by_ids(ids, &mut tx).await?)
}

async fn fetch_job_inputs(db: &Database, ids: &[BackgroundJobId]) -> Result<HashMap<String, Vec<u8>>> {
    let mut tx = NoTransaction;
    Ok(db.bulk_job().find_job_inputs(ids, CONTEXT_FORMAT, &mut tx).await?)
}

async fn fetch_file_assets(db: &Database, ids: &[FileAssetId]) -> Result<Vec<erp_support::FileAsset>> {
    let mut tx = NoTransaction;
    Ok(db.file_assets().find_by_ids(ids, &mut tx).await?)
}

async fn fetch_unknown_counts(db: &Database, ids: &[BackgroundJobId]) -> Result<HashMap<String, u64>> {
    let mut tx = NoTransaction;
    Ok(db.background_job_items().count_unknown_by_jobs(ids, &mut tx).await?)
}

async fn fetch_first_worksheets(db: &Database, ids: &[BackgroundJobId]) -> Result<HashMap<String, String>> {
    let mut tx = NoTransaction;
    Ok(db.background_job_items().first_worksheets_by_jobs(ids, &mut tx).await?)
}

async fn resolve_preview_resume(
    data_transfer: DataTransferProcess,
    row_id: String,
    result_expires_at: Option<u64>,
    actor: AuditActor,
    now_secs: i64,
) -> (String, LivePreviewResume) {
    let resume = match data_transfer.preview_context(&row_id, &actor).await {
        Ok(ctx) => LivePreviewResume {
            resume_state: ctx.resume_state,
            resume_reason: ctx.resume_reason,
            preview_expires_at: ctx.preview_expires_at,
            inquiry_id: ctx.context["inquiry_id"].as_str().map(str::to_string),
            inquiry_no: ctx.context["inquiry_no"].as_str().map(str::to_string),
            task_id: ctx.context["task_id"].as_str().map(str::to_string),
            customer_id: ctx.context["customer_id"].as_str().map(str::to_string),
        },
        Err(_) => {
            let expired = result_expires_at.is_some_and(|exp| now_secs >= 0 && exp <= now_secs as u64);
            LivePreviewResume {
                resume_state: if expired {
                    TransferResumeState::Expired
                } else {
                    TransferResumeState::Unavailable
                },
                resume_reason: Some(if expired {
                    "任务文件及业务预览已过期，请返回原业务页重新提交".to_string()
                } else {
                    "当前无法读取业务预览状态，请返回原业务页核对".to_string()
                }),
                preview_expires_at: None,
                inquiry_id: None,
                inquiry_no: None,
                task_id: None,
                customer_id: None,
            }
        },
    };
    (row_id, resume)
}

/// 在全量任务上计算 `active_count` / `attention_count`，再应用筛选、排序与分页切片。
pub(crate) fn assemble_page(
    all_items: Vec<TaskCenterItemView>,
    params: &TaskCenterListParams,
    page: u64,
    page_size: u32,
) -> TaskCenterPageView {
    let active_count = all_items.iter().filter(|item| item.is_active).count() as u64;
    let attention_count =
        all_items.iter().filter(|item| !item.is_active && item.needs_attention).count() as u64;

    let filtered = all_items
        .into_iter()
        .filter(|item| !params.active_only || item.is_active)
        .filter(|item| !params.attention_only.unwrap_or(false) || (!item.is_active && item.needs_attention))
        .filter(|item| params.family.is_none_or(|family| item.task_family == family));
    if params.counts_only {
        let total = i64::try_from(filtered.count()).unwrap_or(i64::MAX);
        return TaskCenterPageView {
            items: Vec::new(),
            total,
            page,
            page_size,
            active_count,
            attention_count,
        };
    }

    let mut filtered: Vec<_> = filtered.collect();
    filtered.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.id.cmp(&a.id)));

    let total = i64::try_from(filtered.len()).unwrap_or(i64::MAX);
    let start =
        usize::try_from(page.saturating_sub(1).saturating_mul(u64::from(page_size))).unwrap_or(usize::MAX);
    let page_items = if start >= filtered.len() {
        Vec::new()
    } else {
        let end = start.saturating_add(page_size as usize).min(filtered.len());
        filtered[start..end].to_vec()
    };

    TaskCenterPageView { items: page_items, total, page, page_size, active_count, attention_count }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_center::dto::{BusinessEffectStatus, TaskCenterFamily, TaskCenterStatus};

    fn sample_item(
        id: &str,
        created_at: u64,
        family: TaskCenterFamily,
        is_active: bool,
        needs_attention: bool,
    ) -> TaskCenterItemView {
        TaskCenterItemView {
            id: id.into(),
            source: TaskCenterSource::BackgroundJob,
            task_no: id.into(),
            task_family: family,
            domain_job_type: "DATA_TRANSFER".into(),
            transfer_kind: None,
            title: id.into(),
            file_name: None,
            status: if is_active {
                TaskCenterStatus::Running
            } else if needs_attention {
                TaskCenterStatus::ReviewPending
            } else {
                TaskCenterStatus::Succeeded
            },
            is_active,
            needs_attention,
            stage: None,
            stage_label: None,
            business_effect_status: BusinessEffectStatus::NoneReadonly,
            resume_state: None,
            can_cancel: false,
            can_recover: false,
            can_download: false,
            total_count: 1,
            processed_count: 1,
            success_count: 1,
            skipped_count: 0,
            failed_count: 0,
            unknown_count: 0,
            error_summary: None,
            target_route: None,
            result_expires_at: None,
            started_at: None,
            finished_at: None,
            created_at,
            version: Some(1),
            detail_meta: None,
        }
    }

    #[test]
    fn assemble_page_counts_globally_before_filtering_and_sorts_created_desc_id_desc() {
        let items = vec![
            sample_item("a", 100, TaskCenterFamily::Export, false, false),
            sample_item("b", 200, TaskCenterFamily::PreviewImport, false, true),
            sample_item("c", 200, TaskCenterFamily::Export, true, false),
            sample_item("d", 300, TaskCenterFamily::BatchWrite, false, true),
        ];

        let filtered = assemble_page(
            items.clone(),
            &TaskCenterListParams {
                page: Some(1),
                page_size: Some(2),
                active_only: true,
                attention_only: None,
                family: None,
                counts_only: false,
            },
            1,
            2,
        );
        assert_eq!(filtered.active_count, 1);
        assert_eq!(filtered.attention_count, 2);
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["c"]);

        let paged = assemble_page(items, &TaskCenterListParams::default(), 1, 3);
        assert_eq!(paged.total, 4);
        assert_eq!(paged.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["d", "c", "b"]);
    }

    #[test]
    fn assemble_page_cross_source_truncation_and_filters() {
        let mut bg_active = sample_item("bg-1", 100, TaskCenterFamily::Export, true, false);
        bg_active.source = TaskCenterSource::BackgroundJob;

        let mut ctr_attention = sample_item("ctr-2", 100, TaskCenterFamily::PreviewImport, false, true);
        ctr_attention.source = TaskCenterSource::ContractImport;

        let mut adp_attention = sample_item("adp-3", 200, TaskCenterFamily::BatchWrite, false, true);
        adp_attention.source = TaskCenterSource::CatalogAdoptionBatch;

        let mut sel_active = sample_item("sel-4", 200, TaskCenterFamily::BusinessTask, true, false);
        sel_active.source = TaskCenterSource::SalesSelectionPrepare;

        let mut newer_done_1 = sample_item("z-done-1", 300, TaskCenterFamily::Export, false, false);
        newer_done_1.source = TaskCenterSource::BackgroundJob;

        let mut newer_done_2 = sample_item("z-done-2", 300, TaskCenterFamily::BatchWrite, false, false);
        newer_done_2.source = TaskCenterSource::CatalogAdoptionBatch;

        let mut newer_done_3 = sample_item("z-done-3", 400, TaskCenterFamily::BusinessTask, false, false);
        newer_done_3.source = TaskCenterSource::SalesSelectionPrepare;

        // 即使先放较新终态任务超过单页上限，active_only / attention_only / family 仍能检索全部来源。
        let items = vec![
            bg_active,
            ctr_attention,
            adp_attention,
            sel_active,
            newer_done_1,
            newer_done_2,
            newer_done_3,
        ];

        let active_page = assemble_page(
            items.clone(),
            &TaskCenterListParams {
                page: Some(1),
                page_size: Some(2),
                active_only: true,
                attention_only: None,
                family: None,
                counts_only: false,
            },
            1,
            2,
        );
        assert_eq!(active_page.active_count, 2);
        assert_eq!(active_page.attention_count, 2);
        assert_eq!(active_page.total, 2);
        assert_eq!(
            active_page.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["sel-4", "bg-1"]
        );

        let attention_page = assemble_page(
            items.clone(),
            &TaskCenterListParams {
                page: Some(1),
                page_size: Some(2),
                active_only: false,
                attention_only: Some(true),
                family: None,
                counts_only: false,
            },
            1,
            2,
        );
        assert_eq!(attention_page.active_count, 2);
        assert_eq!(attention_page.attention_count, 2);
        assert_eq!(attention_page.total, 2);
        assert_eq!(
            attention_page.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["adp-3", "ctr-2"]
        );

        let batch_family_page = assemble_page(
            items.clone(),
            &TaskCenterListParams {
                page: Some(1),
                page_size: Some(10),
                active_only: false,
                attention_only: None,
                family: Some(TaskCenterFamily::BatchWrite),
                counts_only: false,
            },
            1,
            10,
        );
        assert_eq!(batch_family_page.active_count, 2);
        assert_eq!(batch_family_page.attention_count, 2);
        assert_eq!(batch_family_page.total, 2);
        assert_eq!(
            batch_family_page.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            vec!["z-done-2", "adp-3"]
        );

        let page_2 = assemble_page(items, &TaskCenterListParams::default(), 2, 2);
        assert_eq!(page_2.total, 7);
        assert_eq!(page_2.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), vec!["z-done-1", "sel-4"]);
    }

    #[test]
    fn counts_only_keeps_global_and_filtered_totals_without_a_display_page() {
        let items = vec![
            sample_item("active", 100, TaskCenterFamily::Export, true, false),
            sample_item("attention", 200, TaskCenterFamily::PreviewImport, false, true),
        ];
        let params = TaskCenterListParams { active_only: true, counts_only: true, ..Default::default() };
        let counts = assemble_page(items, &params, 1, 1);

        assert_eq!((counts.total, counts.active_count, counts.attention_count), (1, 1, 1));
        assert!(counts.items.is_empty());
    }
}
