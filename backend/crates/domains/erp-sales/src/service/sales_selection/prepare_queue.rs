//! 持久化准备队列：先占用册版本，再后台执行；过期、重启和迟到结果均有持久化边界。
use std::sync::Arc;

use application_core::AuditActor;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{SalesSelectionBookletId, SalesSelectionPrepareTaskId};
use erp_permissions::sales_selection;
use persistence_core::{Executor, NoTransaction, Transactional};

use super::{IdempotencyStoreInput, SalesSelectionService};
use crate::dto::sales_selection::{PrepareSalesSelectionRequest, SalesSelectionBookletView};
use crate::entity::sales_selection::{
    FirstNonEmptyMemberImage, IdempotencyOperation, PackageImageGenerator, PrepareKind, PrepareStage,
    PrepareTaskStatus, SalesSelectionBooklet, SalesSelectionDisplayItem, SalesSelectionPoolMember,
    SalesSelectionPrepareTask, SalesSelectionPrepareTaskData, TierSearchReport, normalize_idempotency_key,
    request_hash,
};
use crate::ports::sales_selection::{SelectionCatalogPort, SelectionImagePort};
use crate::repository::SalesSelectionExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 完整计算结果仅在通过任务身份、运行代数、册版本和期限检查后提交。
struct Prepared {
    book: SalesSelectionBooklet,
    batch: String,
    items: Vec<SalesSelectionDisplayItem>,
    members: Vec<SalesSelectionPoolMember>,
    reports: Vec<TierSearchReport>,
}

impl SalesSelectionService {
    /// 选品册发起准备时只在事务内登记可轮询任务并转入准备中；商品池访问与计算留给后台任务。
    /// 返回可轮询的准备中详情；同请求重试返回已建立的任务事实。
    /// 旧版本、非法规则或事务失败时整次拒绝。
    ///
    /// 输入约定：
    /// - `req`：完整准备命令。
    /// - `actor`：当前已认证操作人。
    /// - `_catalog`：本方法不读取；后台任务另行取得商品池。
    /// - `_images`：本方法不读取；后台任务另行取得图片。
    /// - `_generator`：本方法不使用；后台计算另行选择套餐图生成器。
    pub async fn start_prepare(
        &self,
        req: PrepareSalesSelectionRequest,
        actor: &AuditActor,
        _catalog: &dyn SelectionCatalogPort,
        _images: &dyn SelectionImagePort,
        _generator: &dyn PackageImageGenerator,
    ) -> Result<SalesSelectionBookletView> {
        let service = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service
                        .authorize_booklet(
                            &actor,
                            &req.booklet_id,
                            &sales_selection::BOOKLET_PREPARE,
                            executor,
                        )
                        .await?;
                    service.enqueue_prepare(req, actor.id(), executor).await
                })
            })
            .await
    }

    // 在入口持有的事务内以册版本竞争准备资格并登记排队任务，不在持锁期间访问商品池。
    // 返回可轮询的准备中详情；同请求重试返回已建立的任务事实。
    // 旧版本、非法规则或写入失败时整次拒绝。
    //
    // 输入约定：
    // - `req`：完整准备命令
    // - `tx`：当前事务执行器
    pub(super) async fn enqueue_prepare(
        &self,
        req: PrepareSalesSelectionRequest,
        actor: &str,
        tx: &mut dyn Executor,
    ) -> Result<SalesSelectionBookletView> {
        let key = normalize_idempotency_key(&req.idempotency_key)?;
        let json = serde_json::to_string(&req).map_err(|e| Error::Internal(e.to_string()))?;
        let hash = request_hash(&json);
        if let Some(view) =
            self.replay_idempotency(IdempotencyOperation::Prepare, actor, &key, &hash, tx).await?
        {
            return Ok(view);
        }

        let mut book = self.load_booklet(&req.booklet_id, tx).await?;
        book.ensure_version(req.expected_version)
            .map_err(|error| Error::selection_conflict(error.to_string()))?;
        validate_prepare_request(&book, &req)?;

        let id = SalesSelectionPrepareTaskId::new(id_generator::next_id());
        book.begin_prepare(id.as_ref(), req.kind, actor)?;
        self.db.sales_selection_booklets().update(&mut book, tx).await?;
        let task = queued_task(id, &book, &req, actor, json, key, hash);
        self.db.sales_selection_prepare_tasks().create(&task, tx).await?;

        self.queued_view(&book, &task, tx).await
    }

    // 准备任务已排队后装配供调用方轮询的当前册详情，并在同一事务保存原请求的幂等结果。
    async fn queued_view(
        &self,
        book: &SalesSelectionBooklet,
        task: &SalesSelectionPrepareTask,
        tx: &mut dyn Executor,
    ) -> Result<SalesSelectionBookletView> {
        let view = self.detail_view(book, None, tx).await?;
        self.store_idempotency(
            IdempotencyStoreInput {
                operation: IdempotencyOperation::Prepare,
                scope_id: &task.actor_id,
                key: &task.idempotency_key,
                hash: &task.request_hash,
                result: &view,
                token_version: None,
                booklet_id: Some(task.booklet_id.clone()),
            },
            tx,
        )
        .await?;
        Ok(view)
    }

    /// 后台轮询并领取可执行的排队任务；重启遗留的运行中任务只在截止后失败结案，不以新商品快照续跑。
    /// 结果：本次处理的任务和到期关闭数量。
    /// 失败条件：仓储错误返回给 worker；单任务计算失败会原子记录并恢复业务状态。
    ///
    /// 输入约定：
    /// - `catalog`：商品池端口。
    /// - `images`：图片端口。
    pub async fn run_due_prepare_tasks(
        &self,
        catalog: &dyn SelectionCatalogPort,
        images: &dyn SelectionImagePort,
    ) -> Result<u32> {
        let mut tasks = self.db.sales_selection_prepare_tasks().list_active(&mut NoTransaction).await?;
        tasks.sort_by_key(|task| task.deadline_at);
        let mut count = self.close_expired_published().await?;
        for task in tasks {
            count += u32::from(self.run_queued_task(task, catalog, images).await?);
        }
        Ok(count)
    }

    // 后台开始准备前先淘汰过期任务，再以任务版本条件更新竞争领取，避免重复执行同一队列项。
    async fn run_queued_task(
        &self,
        mut task: SalesSelectionPrepareTask,
        catalog: &dyn SelectionCatalogPort,
        images: &dyn SelectionImagePort,
    ) -> Result<bool> {
        if task.is_deadline_passed(Instant::now()) {
            self.fail_task(&task, "准备任务已超过时限，请重新准备选品册").await?;
            return Ok(true);
        }
        if task.status != PrepareTaskStatus::Queued {
            return Ok(false);
        }

        task.mark_running(Instant::now())?;
        match self.db.sales_selection_prepare_tasks().update(&mut task, &mut NoTransaction).await {
            Ok(_) => (),
            Err(persistence_core::Error::OptimisticLockingError) => return Ok(false),
            Err(error) => return Err(error.into()),
        }

        self.execute_task(task, catalog, images).await?;
        Ok(true)
    }

    // 任务领取后在事务外读取外部数据并计算陈列；总截止时间包含先前排队耗时。
    async fn execute_task(
        &self,
        task: SalesSelectionPrepareTask,
        catalog: &dyn SelectionCatalogPort,
        images: &dyn SelectionImagePort,
    ) -> Result<()> {
        let remaining = task.deadline_at.unix_secs().saturating_sub(Instant::now().unix_secs()).max(0) as u64;
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(remaining),
            self.calculate_task(&task, catalog, images),
        )
        .await;

        match outcome {
            Ok(Ok(prepared)) => {
                if let Err(error) = self.commit_task(&task, prepared).await {
                    tracing::warn!(task_id = %task.base.id, error = %error, "准备结果未能提交");
                    self.fail_task(&task, "准备结果未能保存，请重新准备").await?;
                }
            },
            Ok(Err(error)) => {
                tracing::warn!(task_id = %task.base.id, error_kind = ?std::mem::discriminant(&error), "准备选品册失败");
                self.fail_task(&task, prepare_failure_message(&error)).await?;
            },
            Err(_) => self.fail_task(&task, "准备任务已超过时限，请重新准备选品册").await?,
        }
        Ok(())
    }

    // 根据排队时保存的准备命令与当前有效批次计算结果；完成前不把新规则写回选品册。
    async fn calculate_task(
        &self,
        task: &SalesSelectionPrepareTask,
        catalog: &dyn SelectionCatalogPort,
        images: &dyn SelectionImagePort,
    ) -> Result<Prepared> {
        let req: PrepareSalesSelectionRequest = serde_json::from_str(&task.request_json).map_err(|_| {
            Error::selection_prepare_failed(crate::error::messages::sales_selection::TASK_COMMAND_MISSING)
        })?;
        let mut book = self.load_booklet(task.booklet_id.as_ref(), &mut NoTransaction).await?;
        if !book.has_persisted_scope() {
            return Err(Error::selection_prepare_failed(
                crate::error::messages::sales_selection::SELECTION_BOOKLET_OWNER_MISSING,
            ));
        }
        ensure_task_book(task, &book)?;
        if matches!(req.kind, PrepareKind::FirstPrepare | PrepareKind::RePrepare) {
            super::prepare::apply_reprepare_request(&mut book, &req)?;
        }

        let batch = self.resolve_batch_id(&book, req.kind);
        let snapshots = self.freeze_pool(&book, &batch, req.kind, catalog, images).await?;

        self.prepare_progress(&book, PrepareStage::Search, 0).await?;
        let (items, members, reports) =
            self.build_displays(&book, &batch, &snapshots, &req, Arc::new(FirstNonEmptyMemberImage)).await?;

        self.prepare_progress(&book, PrepareStage::Write, reports.len() as u32).await?;
        Ok(Prepared { book, batch, items, members, reports })
    }

    // 对外更新计算阶段前确认任务仍活动且册版本一致，避免旧任务覆盖新进度。
    // 结果：心跳写回成功时返回 `Ok(())`。
    // 失败条件：没有活动任务、任务不存在、任务不可写、册与任务不匹配或仓储更新失败时返回对应错误。
    //
    // 输入约定：
    // - `book`：正在准备的选品册。
    // - `stage`：当前准备阶段。
    // - `completed`：已完成档位数。
    pub(super) async fn prepare_progress(
        &self,
        book: &SalesSelectionBooklet,
        stage: PrepareStage,
        completed: u32,
    ) -> Result<()> {
        let id = book.active_task_id.as_deref().ok_or_else(|| {
            Error::selection_prepare_failed(
                crate::error::messages::sales_selection::PREPARE_PROGRESS_TASK_END_ALREADY_ENDED,
            )
        })?;
        let mut task = self
            .db
            .sales_selection_prepare_tasks()
            .find_by_id(id, &mut NoTransaction)
            .await?
            .ok_or_else(crate::error::messages::sales_selection::task_not_found)?;
        task.ensure_writable_run(task.run_version, Instant::now())?;
        ensure_task_book(&task, book)?;

        task.heartbeat(stage, completed, Instant::now());
        self.db.sales_selection_prepare_tasks().update(&mut task, &mut NoTransaction).await?;
        Ok(())
    }

    // 计算结束时只接受仍然有效的任务结果；迟到、重复或过期结果不能替换当前陈列。
    async fn commit_task(&self, run: &SalesSelectionPrepareTask, prepared: Prepared) -> Result<()> {
        let service = self.clone();
        let run = run.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.commit_task_in(&run, prepared, executor).await })
            })
            .await
    }

    // 提交准备结果时在同一事务重验任务及册的版本，再替换目标批次或档位。
    async fn commit_task_in(
        &self,
        run: &SalesSelectionPrepareTask,
        mut prepared: Prepared,
        tx: &mut dyn Executor,
    ) -> Result<()> {
        let mut task = self
            .db
            .sales_selection_prepare_tasks()
            .find_by_id(&run.base.id, tx)
            .await?
            .ok_or_else(crate::error::messages::sales_selection::task_not_found)?;
        task.ensure_writable_run(run.run_version, Instant::now())?;
        let current = self.load_booklet(run.booklet_id.as_ref(), tx).await?;
        ensure_task_book(&task, &current)?;

        prepared.finish(&mut task)?;
        crate::repository::sales_selection::SalesSelectionDomainRepository::new(&self.db)
            .persist_prepare_success(&task, &mut prepared.book, &prepared.members, &prepared.items, tx)
            .await?;
        Ok(())
    }

    // 准备无法完成时以同一事务结束任务并恢复选品册，使轮询不会看到一半更新。
    async fn fail_task(&self, run: &SalesSelectionPrepareTask, reason: &str) -> Result<()> {
        let service = self.clone();
        let (run, reason) = (run.clone(), reason.to_string());
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.fail_task_in(&run, reason, executor).await })
            })
            .await
    }

    // 为失败任务执行册状态恢复前确认它仍拥有当前准备工作；已完成或已被替代的任务不得改册。
    async fn fail_task_in(
        &self,
        run: &SalesSelectionPrepareTask,
        reason: String,
        tx: &mut dyn Executor,
    ) -> Result<()> {
        let Some(mut task) = self.db.sales_selection_prepare_tasks().find_by_id(&run.base.id, tx).await?
        else {
            return Ok(());
        };
        if !task.status.is_active() || task.run_version != run.run_version {
            return Ok(());
        }

        let mut book = self.load_booklet(task.booklet_id.as_ref(), tx).await?;
        if ensure_task_book(&task, &book).is_ok() && book.has_persisted_scope() {
            let actor = task.actor_id.as_str();
            book.fail_prepare(&reason, if actor.is_empty() { "system" } else { actor })?;
            self.db.sales_selection_booklets().update(&mut book, tx).await?;
        }

        task.mark_failed(reason, Vec::new(), Instant::now());
        self.db.sales_selection_prepare_tasks().update(&mut task, tx).await?;
        Ok(())
    }
}

fn prepare_failure_message(error: &Error) -> &str {
    match error {
        Error::SelectionPrepareFailed(message)
        | Error::SelectionLimitExceeded(message)
        | Error::ValidationError(message) => message,
        _ => "暂未能准备好选品册，请刷新后重新准备；如仍失败，请联系支持人员",
    }
}

// 占用册版本之前校验任务类型、档位范围和新准备规则，非法请求不建队列项。
fn validate_prepare_request(book: &SalesSelectionBooklet, req: &PrepareSalesSelectionRequest) -> Result<()> {
    if req.kind == PrepareKind::RegeneratedTiers
        && (req.tier_ids.is_empty()
            || req.tier_ids.iter().any(|id| !book.tiers.iter().any(|tier| &tier.tier_id == id)))
    {
        return Err(crate::error::messages::sales_selection::selection_generate_invalid());
    }
    if req.kind.reuses_current_batch()
        && (req.pool_filter.is_some() || req.sku_ids.is_some() || !req.tiers.is_empty())
    {
        return Err(crate::error::messages::sales_selection::generate_product_disallowed());
    }
    if matches!(req.kind, PrepareKind::FirstPrepare | PrepareKind::RePrepare) {
        super::prepare::apply_reprepare_request(&mut book.clone(), req)?;
    }
    Ok(())
}

// 任务写进度或结果前核对活动任务身份和进入准备中后的册版本，阻止过期结果写入目标册。
fn ensure_task_book(task: &SalesSelectionPrepareTask, book: &SalesSelectionBooklet) -> Result<()> {
    if book.active_task_id.as_deref() != Some(task.base.id.as_str())
        || book.base.version != task.booklet_version
    {
        return Err(Error::selection_prepare_failed(
            crate::error::messages::sales_selection::TASK_SELECTION_PREPARE_FAILED,
        ));
    }
    Ok(())
}

// 用进入准备中后的册版本和完整命令构造队列记录，供后台执行及提交时重验。
fn queued_task(
    id: SalesSelectionPrepareTaskId,
    book: &SalesSelectionBooklet,
    req: &PrepareSalesSelectionRequest,
    actor: &str,
    json: String,
    key: String,
    hash: String,
) -> SalesSelectionPrepareTask {
    let mut task = SalesSelectionPrepareTask::queued(
        id,
        SalesSelectionPrepareTaskData {
            booklet_id: SalesSelectionBookletId::new(&req.booklet_id),
            booklet_version: book.base.version,
            kind: req.kind,
            tier_ids: req.tier_ids.clone(),
            idempotency_key: key,
            request_hash: hash,
            seed: req.seed,
            now: Instant::now(),
        },
    );
    task.request_json = json;
    task.actor_id = actor.to_string();
    task
}

impl Prepared {
    // 成功准备后才落新规则；按档重生成沿用商品冻结时点，整册重新准备使用本次时点。
    fn finish(&mut self, task: &mut SalesSelectionPrepareTask) -> Result<()> {
        let date = self
            .book
            .eligibility_as_of
            .filter(|_| task.kind.reuses_current_batch())
            .unwrap_or_else(BusinessDate::today);
        let frozen_at =
            self.book.prepared_at.filter(|_| task.kind.reuses_current_batch()).unwrap_or_else(Instant::now);
        self.book.complete_prepare(&self.batch, date, frozen_at, &task.actor_id)?;
        task.mark_succeeded(self.batch.clone(), std::mem::take(&mut self.reports), Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use erp_core::ids::CustomerAccountId;

    use super::*;
    use crate::entity::sales_selection::{
        PoolFilterSnapshot, PoolSource, PoolSourceKind, SalesSelectionBookletData, SelectionForm, SubmitMode,
    };

    #[test]
    fn prepare_failure_keeps_business_guidance_without_exposing_internal_details() {
        let business = Error::selection_prepare_failed("请调整档位金额后重新准备");
        assert_eq!(prepare_failure_message(&business), "请调整档位金额后重新准备");

        let internal = Error::Internal("storage endpoint unavailable".into());
        assert_eq!(
            prepare_failure_message(&internal),
            "暂未能准备好选品册，请刷新后重新准备；如仍失败，请联系支持人员"
        );
    }

    // 组装无外部依赖的有效单品册。
    fn book() -> SalesSelectionBooklet {
        SalesSelectionBooklet::new(
            SalesSelectionBookletId::new("book"),
            SalesSelectionBookletData {
                customer_id: CustomerAccountId::new("customer"),
                customer_no: "C1".into(),
                customer_name: "客户".into(),
                sales_owner_user_id: "sales-1".into(),
                business_org_unit_id: "org-1".into(),
                form: SelectionForm::SingleSku,
                submit_mode: SubmitMode::ByQuantity,
                access_password_hash: None,
                pool_source: PoolSource::new(
                    PoolSourceKind::Filter,
                    Some(PoolFilterSnapshot::default()),
                    None,
                )
                .unwrap(),
                tiers: vec![],
                created_by: "sales".into(),
            },
        )
        .unwrap()
    }

    // 为准备队列测试构造操作请求，客户端期望版本取自实际读到的册。
    fn request() -> PrepareSalesSelectionRequest {
        serde_json::from_value(serde_json::json!({"booklet_id":"book","idempotency_key":"key","expected_version":1,"kind":"FIRST_PREPARE"})).unwrap()
    }

    #[test]
    fn queued_command_keeps_original_rules_and_fences_changed_book() {
        let mut book = book();
        let req = request();
        let source = book.pool_source.clone();
        validate_prepare_request(&book, &req).unwrap();
        book.begin_prepare("task", req.kind, "sales").unwrap();
        let task = queued_task(
            SalesSelectionPrepareTaskId::new("task"),
            &book,
            &req,
            "sales",
            serde_json::to_string(&req).unwrap(),
            "key".into(),
            "hash".into(),
        );

        assert_eq!(book.pool_source, source);
        assert!(ensure_task_book(&task, &book).is_ok());

        book.base.version += 1;
        assert!(ensure_task_book(&task, &book).is_err());
        book.base.version -= 1;
        book.active_task_id = Some("new-task".into());
        assert!(ensure_task_book(&task, &book).is_err());
    }

    #[test]
    fn first_prepare_from_create_is_valid_for_draft() {
        let book = book();
        let req = PrepareSalesSelectionRequest::first_prepare("book", book.base.version, "key");
        assert!(validate_prepare_request(&book, &req).is_ok());
    }

    #[test]
    fn regeneration_rejects_empty_target_and_source_changes() {
        let book = book();
        let mut req = request();
        req.kind = PrepareKind::RegeneratedTiers;
        assert!(validate_prepare_request(&book, &req).is_err());
        req.tier_ids = vec!["foreign-tier".into()];
        assert!(validate_prepare_request(&book, &req).is_err());
        req.kind = PrepareKind::RegeneratedAll;
        req.pool_filter = Some(PoolFilterSnapshot::default());
        assert!(validate_prepare_request(&book, &req).is_err());
    }
}
