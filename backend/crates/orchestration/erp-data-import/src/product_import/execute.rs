//! 领取并执行商品导入后台任务。

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use application_core::{AuditActor, ValidationIssues};
use async_trait::async_trait;
use background_runtime::{BackgroundTaskAdapter, TaskResult};
use erp_core::AccountKind;
use erp_core::common::time::Instant;
use erp_core::ids::BackgroundJobId;
use erp_support::repository::prelude::*;
use erp_support::{
    BackgroundJob, BackgroundJobItem, BulkJobExt, FileAssetExt, ItemStatus, JobStatus,
    PRODUCT_IMPORT_DOMAIN_JOB_TYPE,
};
use persistence_core::{ReadExecutor, Transactional};

use super::ProductImportProcess;
use super::images::RowMediaSource;
use super::parse::{ParsedProductRow, ParsedProductSheet, parse_product_quote_xlsx};
use super::resolve::ImportDictionaryCache;
use super::row_manifest::{
    ROW_MANIFEST_INPUT_FORMAT, RowManifest, RowManifestRow, decode_row_manifest, read_row_manifest,
    row_entries_by_number, row_media_from_entry,
};
use crate::background::import_budget::import_budget;
use crate::errors::messages::product_import as feedback;
use crate::{Error, Result};

mod rows;
use rows::{ImportRowExecution, execute_rows};

#[async_trait]
impl BackgroundTaskAdapter for ProductImportProcess {
    fn name(&self) -> &'static str {
        "product_import"
    }

    async fn run_due(&self) -> TaskResult<usize> {
        let jobs = self.sources.poll_jobs(&self.db, PRODUCT_IMPORT_DOMAIN_JOB_TYPE).await?;
        let count = jobs.len();
        for job in jobs {
            if let Err(error) = self.execute_job(&job.base.id).await {
                if is_concurrent_claim(&error) {
                    tracing::info!(job_id = %job.base.id, "商品导入任务已被其他执行器认领，跳过");
                    continue;
                }
                tracing::error!(job_id = %job.base.id, error = %error, "商品导入任务执行失败");
            }
        }
        Ok(count)
    }
}

impl ProductImportProcess {
    /// 执行单个导入任务的一个切片，剩余行留待后续轮询。
    ///
    /// 认领阶段通过乐观锁保证单执行器推进；`Pending` 转 `Running` 冲突时返回 `Ok` 表示已被接管。
    ///
    /// `job_id`：后台任务 ID。
    ///
    /// 无；被其他执行器认领时直接返回，不视为错误。
    ///
    /// 源文件不存在、解析失败或状态迁移失败时返回错误。
    pub async fn execute_job(&self, job_id: &str) -> Result<()> {
        let Some(mut job) = self.claim_job(job_id).await? else {
            self.sources.remove(job_id).await;
            return Ok(());
        };

        let items = self
            .db
            .background_job_items()
            .list_entities_by_job(&BackgroundJobId::new(job.base.id.clone()), &mut ReadExecutor::default())
            .await?;
        let actor = AuditActor::new(job.requested_by.clone(), job.requested_by.clone(), AccountKind::Admin);
        let mut cache = ImportDictionaryCache::default();
        let remaining = items.iter().filter(|item| item.status.is_none()).count();
        if remaining == 0 {
            self.sources.remove(job_id).await;
            if job.processed_count == job.total_count
                && matches!(job.status, JobStatus::Running | JobStatus::PartiallySucceeded)
            {
                job.record_import_result_batch(0, 0, 0, true, Instant::now())?;
                self.db.background_jobs().update(&mut job, &mut ReadExecutor::default()).await?;
            }
            return Ok(());
        }

        let row_source = self
            .sources
            .get_or_load(&job, || async {
                let source = self.load_row_source(&job).await?;
                let bytes = source.input_bytes()?;
                Ok((source, bytes))
            })
            .await?;

        let result = self.execute_pending_items(&mut job, items, &actor, &mut cache, &row_source).await;
        if job.finished_at.is_some() {
            self.sources.remove(job_id).await;
        }
        result
    }

    // 加载任务并竞争待执行状态；被接管或已终态的任务不执行。
    async fn claim_job(&self, job_id: &str) -> Result<Option<BackgroundJob>> {
        let mut job = self
            .db
            .background_jobs()
            .find_by_id(job_id, &mut ReadExecutor::default())
            .await?
            .ok_or_else(crate::errors::messages::shared::import_task_not_found)?;
        if job.domain_job_type.as_deref() != Some(PRODUCT_IMPORT_DOMAIN_JOB_TYPE) {
            return Ok(None);
        }

        if job.status == JobStatus::Pending {
            job.start(Instant::now())?;
            if let Err(error) = self.db.background_jobs().update(&mut job, &mut ReadExecutor::default()).await
            {
                if matches!(error, persistence_core::Error::OptimisticLockingError) {
                    return Ok(None);
                }
                return Err(error.into());
            }
        }
        if !matches!(job.status, JobStatus::Running | JobStatus::PartiallySucceeded) {
            return Ok(None);
        }
        Ok(Some(job))
    }

    // 按行执行并立即保存结果；上一行保存完成后才允许执行下一行。
    //
    // `job`：本轮持有并持续推进的任务实体；`items`：任务全部明细；`row_source`：行来源。
    //
    // 无；被其他执行器认领时直接返回。
    //
    // 行状态迁移或结果保存失败时返回错误。
    async fn execute_pending_items(
        &self,
        job: &mut BackgroundJob,
        items: Vec<BackgroundJobItem>,
        actor: &AuditActor,
        cache: &mut ImportDictionaryCache,
        row_source: &JobRowSource,
    ) -> Result<()> {
        let manifest_entries;
        let legacy_workbook;
        let (entries, workbook) = match row_source {
            JobRowSource::Manifest(m) => {
                manifest_entries = row_entries_by_number(m);
                (Some(&manifest_entries), None)
            },
            JobRowSource::Legacy { bytes, parsed } => {
                legacy_workbook = (bytes, parsed);
                (None, Some(&legacy_workbook))
            },
        };
        let workbook_rows =
            workbook.map(|(_, p)| p.rows.iter().map(|row| (row.row_number, row)).collect::<HashMap<_, _>>());
        let mut execution =
            ProductImportRows { process: self, actor, cache, entries, workbook, workbook_rows };
        execute_rows(&mut execution, job, items, import_budget()).await
    }

    // 执行单行的业务写入并转为可持久化结果。
    //
    // `entries`：清单行映射；`workbook`：源文件字节与解析结果；`workbook_rows`：源文件行号到解析行的预建映射。
    //
    // 返回明细状态、原因码与结果对象。
    async fn import_single_row(
        &self,
        row_number: u32,
        entries: Option<&HashMap<u32, &RowManifestRow>>,
        workbook: Option<&(&Arc<Vec<u8>>, &ParsedProductSheet)>,
        workbook_rows: &Option<HashMap<u32, &ParsedProductRow>>,
        actor: &AuditActor,
        cache: &mut ImportDictionaryCache,
    ) -> RecordedOutcome {
        match (entries, workbook) {
            (Some(map), _) => self.import_manifest_row(row_number, map, actor, cache).await,
            (_, Some((bytes, parsed))) => {
                let Some(row) = workbook_rows.as_ref().and_then(|rows| rows.get(&row_number).copied()) else {
                    return record_row_outcome(Err(
                        crate::errors::messages::product_import::import_single_row_name_required(),
                    ));
                };
                let media = RowMediaSource::Workbook { xlsx: bytes, sheet: parsed, row };
                record_row_outcome(self.import_row(row_number, &row.cells, &media, actor, cache).await)
            },
            (None, None) => unreachable!("行来源必为清单或源文件之一"),
        }
    }

    // 行来源：清单优先，老任务回退到源文件。
    //
    // 清单由提交时写入，执行阶段只读清单；清单缺失或损坏
    // （部署前创建的老任务）时回退到源文件下载解析。
    //
    // 返回清单或源文件行来源。
    //
    // 私有输入读取失败时保留持久化错误；其余清单与源文件均不可用时返回错误。
    pub(super) async fn load_row_source(&self, job: &BackgroundJob) -> Result<JobRowSource> {
        let job_id = BackgroundJobId::new(job.base.id.clone());
        let input = self
            .db
            .bulk_job()
            .job_input(&job_id, ROW_MANIFEST_INPUT_FORMAT, &mut ReadExecutor::default())
            .await?;
        if let Some(bytes) = input {
            match decode_row_manifest(&bytes, &job.request_id) {
                Ok(manifest) => return Ok(JobRowSource::Manifest(manifest)),
                Err(error) => tracing::info!(job_id = %job.base.id, error = %error,
                    "私有行清单不可用，回退到对象清单链路"),
            }
        }

        match read_row_manifest(&self.storage, &job.request_id).await {
            Ok(manifest) => Ok(JobRowSource::Manifest(manifest)),
            Err(error) => {
                tracing::info!(
                    job_id = %job.base.id,
                    error = %error,
                    "行清单不可用，回退到源文件链路",
                );
                let (bytes, parsed) = self.load_source(job).await?;
                Ok(JobRowSource::Legacy { bytes, parsed })
            },
        }
    }

    // 执行清单中的一行（单元格与媒体均来自清单，不接触源文件）。
    //
    // `entries`：行号到清单行的映射。
    //
    // 返回可持久化的明细结果；清单缺行或图片预提失败记该行失败。
    async fn import_manifest_row(
        &self,
        row_number: u32,
        entries: &HashMap<u32, &RowManifestRow>,
        actor: &AuditActor,
        cache: &mut ImportDictionaryCache,
    ) -> RecordedOutcome {
        let Some(entry) = entries.get(&row_number) else {
            return RecordedOutcome {
                status: ItemStatus::Failed,
                code: Some(feedback::MANIFEST_ROW_MISSING_CODE.into()),
                summary: Some(feedback::MANIFEST_ROW_MISSING.into()),
                object_type: None,
                object_id: None,
            };
        };
        if entry.media_error.is_some() {
            return RecordedOutcome {
                status: ItemStatus::Failed,
                code: Some(feedback::ROW_MEDIA_UNAVAILABLE_CODE.into()),
                summary: Some(feedback::row_media_failure(row_number)),
                object_type: None,
                object_id: None,
            };
        }
        let media = row_media_from_entry(entry);
        let media_source = RowMediaSource::Manifest(&media);
        record_row_outcome(self.import_row(row_number, &entry.cells, &media_source, actor, cache).await)
    }

    // 加载任务源文件并解析报价表（老任务回退链路）。
    //
    // 返回源文件字节与解析后的工作表。
    //
    // 源文件缺失、读取失败或解析失败时返回错误。
    async fn load_source(&self, job: &BackgroundJob) -> Result<(Arc<Vec<u8>>, ParsedProductSheet)> {
        let file_id = job
            .input_file_asset_id
            .as_ref()
            .ok_or_else(crate::errors::messages::product_import::import_task_missing)?;
        let asset = self
            .db
            .file_assets()
            .find_by_id(file_id.as_ref(), &mut ReadExecutor::default())
            .await?
            .ok_or_else(crate::errors::messages::product_import::import_file_not_found)?;

        let bytes = self.storage.read(&asset.storage_object_key).await.map_err(|error| {
            Error::Internal(crate::errors::formatting::product_import!(read_import_failed, error = error))
        })?;

        let bytes = Arc::new(bytes);
        let parse_bytes = bytes.clone();
        let parsed = tokio::task::spawn_blocking(move || parse_product_quote_xlsx(&parse_bytes))
            .await
            .map_err(|_| crate::errors::messages::product_import::parse_import_file_failed())??;
        Ok((bytes, parsed))
    }

    // 在同一事务内保存单行结果和任务进度，返回已推进版本的任务。
    //
    // `job`：本轮持有的任务版本及累计结果；`item`：刚完成的单行结果。
    //
    // 成功后沿用仓储已更新的任务版本，无需额外回读。
    //
    // 取消或并发执行造成的版本冲突、结果写入或提交失败时返回错误。
    async fn persist_progress(&self, job: &mut BackgroundJob, mut item: BackgroundJobItem) -> Result<()> {
        let db = self.db.clone();
        let client = db.client().clone();
        let mut updated = job.clone();
        *job = client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    db.background_job_items().update(&mut item, executor).await?;
                    db.background_jobs().update(&mut updated, executor).await?;
                    Ok::<_, Error>(updated)
                })
            })
            .await?;
        Ok(())
    }
}

struct RecordedOutcome {
    status: ItemStatus,
    code: Option<String>,
    summary: Option<String>,
    object_type: Option<String>,
    object_id: Option<String>,
}

/// 任务行来源：提交时写入的清单，或老任务的源文件。
pub(super) enum JobRowSource {
    /// 行级清单（含单元格与已上传图片引用）。
    Manifest(RowManifest),
    /// 源文件字节与解析结果（老任务回退）。
    Legacy {
        /// 源文件字节。
        bytes: Arc<Vec<u8>>,
        /// 解析后的工作表。
        parsed: ParsedProductSheet,
    },
}

impl JobRowSource {
    // 清单按 JSON 输入计费；旧工作簿同时计入原文与解析后的单元格字节。
    fn input_bytes(&self) -> Result<usize> {
        match self {
            Self::Manifest(manifest) => serde_json::to_vec(manifest)
                .map(|bytes| bytes.len())
                .map_err(|_| crate::errors::messages::product_import::input_bytes_serialization_failed()),
            Self::Legacy { bytes, parsed } => Ok(bytes.len()
                + parsed.rows.iter().flat_map(|row| &row.cells).map(String::len).sum::<usize>()
                + parsed.image_targets.iter().map(|(key, value)| key.len() + value.len()).sum::<usize>()),
        }
    }
}

/// 并发认领冲突的稳定文案，与持久层乐观锁映射保持一致。
const CONCURRENT_CLAIM_MESSAGE: &str = "当前资料已有更新版本，请刷新核对后再试";

// 判断是否为并发认领冲突。
//
// `error`：待判断的流程错误。
//
// 乐观锁冲突时返回 `true`，其余错误返回 `false`。
fn is_concurrent_claim(error: &Error) -> bool {
    matches!(error, Error::ConflictError(message) if message == CONCURRENT_CLAIM_MESSAGE)
}

// 把单行导入结果转为可持久化的明细结果。
//
// `outcome`：单行导入的业务结果。
//
// 返回明细状态、原因码与结果对象。
fn record_row_outcome(outcome: Result<super::row::RowImportOutcome>) -> RecordedOutcome {
    match outcome {
        Ok(result) if result.skipped => {
            recorded(ItemStatus::Skipped, None, result.message, result.product_id)
        },
        Ok(result) => recorded(ItemStatus::Success, None, result.message, result.product_id),
        Err(error) => {
            let message = match error {
                Error::ValidationError(message)
                | Error::ConflictError(message)
                | Error::BusinessLogicError(message)
                | Error::NotFound(message) => message,
                Error::Forbidden(_) | Error::Unauthenticated(_) => feedback::ROW_IMPORT_FORBIDDEN.into(),
                Error::InvalidInput(issues) => summarize_field_issues(&issues),
                Error::Logic(erp_core::Error::Validation { message, .. }) => message,
                Error::OutcomeUnknown(_) | Error::CommittedResultUnavailable(_) => {
                    feedback::ROW_IMPORT_OUTCOME_UNAVAILABLE.into()
                },
                _ => feedback::ROW_IMPORT_FAILED.into(),
            };
            recorded(ItemStatus::Failed, Some(feedback::IMPORT_FAILED_CODE), message, None)
        },
    }
}

fn summarize_field_issues(issues: &ValidationIssues) -> String {
    // 明细摘要最多保存 512 个字符。逐条加入完整规则，避免因摘要过长使整个任务无法继续。
    const MAX_SUMMARY_CHARS: usize = 512;
    let messages = issues.fields().values().map(|message| message.trim()).collect::<BTreeSet<_>>();
    let mut summary = String::new();
    let mut count = 0;
    for message in messages.into_iter().filter(|message| !message.is_empty()) {
        let separator = if summary.is_empty() { "" } else { "；" };
        let next_count = count + separator.chars().count() + message.chars().count();
        if next_count <= MAX_SUMMARY_CHARS {
            summary.push_str(separator);
            summary.push_str(message);
            count = next_count;
        }
    }
    if summary.is_empty() { feedback::ROW_VALIDATION_FAILED.into() } else { summary }
}

// 组装明细结果记录。
//
// `status`：明细状态；`code`：失败原因码，成功或跳过时为空；`summary`：结果说明；`product_id`：成功或跳过时关联的商品 ID。
//
// 返回可写入明细实体的结果。
fn recorded(
    status: ItemStatus,
    code: Option<&str>,
    summary: String,
    product_id: Option<String>,
) -> RecordedOutcome {
    let (object_type, object_id) = match product_id {
        Some(id) => (Some("product".to_string()), Some(id)),
        None => (None, None),
    };
    RecordedOutcome { status, code: code.map(str::to_string), summary: Some(summary), object_type, object_id }
}

#[cfg(test)]
mod outcome_tests {
    use erp_catalog::PRODUCT_IMPORT_HEADERS;

    use super::*;
    use crate::product_import::supply_input::SupplyImportInput;

    #[test]
    fn joint_import_records_all_missing_required_columns() {
        let mut cells = vec![String::new(); PRODUCT_IMPORT_HEADERS.len()];
        cells[10] = "140".into();
        cells[13] = "SUP-001".into();
        cells[14] = "ORDER-001".into();
        cells[15] = "13".into();
        let today = "2026-12-01".parse().unwrap();

        for (order_code, expected) in [
            ("ORDER-001", "J 列「供应商代发成本价（含税，元）」不能为空"),
            ("", "J 列「供应商代发成本价（含税，元）」不能为空；O 列「供应商订货编码」不能为空"),
        ] {
            cells[14] = order_code.into();
            let Err(error) = SupplyImportInput::from_cells(&cells, today) else {
                panic!("代发成本价为空的行应校验失败");
            };
            let outcome = record_row_outcome(Err(error));
            assert_eq!(outcome.status, ItemStatus::Failed);
            assert_eq!(outcome.code.as_deref(), Some("import_failed"));
            assert_eq!(outcome.summary.as_deref(), Some(expected));
        }
    }

    #[test]
    fn row_result_displays_public_validation_reason() {
        let issues = ValidationIssues::field("skus[0].name", "SKU名称不能为空");
        let outcome = record_row_outcome(Err(Error::InvalidInput(issues)));
        assert_eq!(outcome.summary.as_deref(), Some("SKU名称不能为空"));
    }

    #[test]
    fn row_result_does_not_copy_unstructured_internal_detail() {
        let outcome =
            record_row_outcome(Err(erp_core::Error::from("storage endpoint private.example").into()));
        assert!(!outcome.summary.unwrap().contains("private.example"));
    }
}

/// 本轮导入的行来源与字典缓存；执行和保存由逐行编排统一控制。
struct ProductImportRows<'a> {
    process: &'a ProductImportProcess,
    actor: &'a AuditActor,
    cache: &'a mut ImportDictionaryCache,
    entries: Option<&'a HashMap<u32, &'a RowManifestRow>>,
    workbook: Option<&'a (&'a Arc<Vec<u8>>, &'a ParsedProductSheet)>,
    workbook_rows: Option<HashMap<u32, &'a ParsedProductRow>>,
}

#[async_trait]
impl ImportRowExecution for ProductImportRows<'_> {
    async fn prepare(&mut self, job: &BackgroundJob) -> Result<bool> {
        let current = self
            .process
            .db
            .background_jobs()
            .find_by_id(&job.base.id, &mut ReadExecutor::default())
            .await?
            .ok_or_else(crate::errors::messages::shared::import_task_not_found)?;
        Ok(current.base.version == job.base.version && current.finished_at.is_none())
    }

    // 使用本轮行来源与字典缓存执行单行导入。返回该行的状态、原因码、摘要和可选商品身份。导入失败记在结果里，不中断返回。
    async fn import(&mut self, row_number: u32) -> RecordedOutcome {
        self.process
            .import_single_row(
                row_number,
                self.entries,
                self.workbook,
                &self.workbook_rows,
                self.actor,
                self.cache,
            )
            .await
    }

    // 将当前行结果与累计任务进度交给原事务边界保存。
    //
    // - `job`：当前导入任务；保存成功后反映已推进的版本。
    // - `item`：当前行结果明细。
    //
    // 明细与任务进度已保存。
    //
    // 版本冲突、明细或任务写入、事务提交失败时返回对应错误。
    async fn persist(&mut self, job: &mut BackgroundJob, item: BackgroundJobItem) -> Result<()> {
        self.process.persist_progress(job, item).await
    }
}
