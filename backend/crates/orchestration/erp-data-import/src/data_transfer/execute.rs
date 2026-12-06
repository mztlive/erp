use std::future::Future;
use std::time::Duration;

use erp_core::common::time::Instant;
use erp_core::ids::BackgroundJobId;
use erp_support::repository::prelude::*;
use erp_support::{BackgroundJob, BulkJobExt, FileAssetExt, JobUpdate};
use futures_util::future::BoxFuture;
use futures_util::{StreamExt, stream};
use persistence_core::{ReadExecutor, Transactional};
use tokio::time::{MissedTickBehavior, interval, sleep};

use super::context_input::preview_result_summary;
use super::outcome::apply as apply_outcome;
use super::submit::DOMAIN;
use super::{DataTransferProcess, TransferKind, TransferResult};
use crate::{Error, Result};

const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(20);
const HEARTBEAT_RETRY_INTERVAL: Duration = Duration::from_secs(2);

impl DataTransferProcess {
    /// Materialize a prior unknown acknowledgement for the integration fixture's own pending supply row.
    #[cfg(feature = "test-support")]
    pub async fn integration_materialize_unknown_supply(&self, id: &str, owner: &str) -> Result<()> {
        use erp_support::JobStatus;
        use serde_json::json;

        let invalid = || Error::ValidationError("expected a new fixture-owned supply batch row".into());
        let mut read = ReadExecutor::default();
        let mut job = self
            .db
            .background_jobs()
            .find_by_id(id, &mut read)
            .await?
            .filter(|job| {
                job.requested_by == owner
                    && job.status == JobStatus::Pending
                    && job.domain_job_type.as_deref() == Some(DOMAIN)
                    && job.result_file_asset_id.is_none()
                    && job.total_count == 1
            })
            .ok_or_else(invalid)?;
        let source = self.source(&job).await?;
        let [row] = source.input["rows"].as_array().map(Vec::as_slice).ok_or_else(invalid)? else {
            return Err(invalid());
        };
        if source.kind != TransferKind::SupplyBatch
            || source.input["mode"] != "availability"
            || row["row_id"] != "it-unknown-supply-row"
            || row["input"]["command"]["idempotency_key"] != "it-unknown-supply-command"
        {
            return Err(invalid());
        }
        if !job.claim_execution(Instant::now())? {
            return Err(invalid());
        }
        self.db.background_jobs().update(&mut job, &mut read).await?;
        let bytes = serde_json::to_vec(&json!({"rows":[{"row_id":row["row_id"],"status":"UNKNOWN",
            "message":"提交结果待核对"}]}))
        .map_err(|_| invalid())?;
        let result = TransferResult::file(
            "供给批量办理结果.json".to_owned(),
            "application/json",
            bytes,
            serde_json::Value::Null,
        )?;
        self.complete(job, None, source.kind, result).await
    }

    /// 独立执行循环每轮最多读取八条、并发执行两条，不阻塞其他业务 worker。
    ///
    /// 扫描到的任务数。
    ///
    /// 查询失败返回错误；单任务失败记录状态或等待执行权恢复。
    pub async fn run_due(&self) -> Result<usize> {
        let jobs = self
            .db
            .background_jobs()
            .claimable_jobs(DOMAIN, Instant::now().unix_secs() - 120, 8, &mut ReadExecutor::default())
            .await?;
        let count = jobs.len();
        stream::iter(jobs)
            .for_each_concurrent(2, |job| async move {
                if self.execute_job(job).await.is_err() {
                    tracing::warn!(event = "data_transfer_recover", "任务未确认完成，保留原任务等待恢复");
                }
            })
            .await;
        Ok(count)
    }
    async fn execute_job(&self, mut job: BackgroundJob) -> Result<()> {
        if !job.claim_execution(Instant::now())? {
            return Ok(());
        }
        self.db.background_jobs().update(&mut job, &mut ReadExecutor::default()).await?;

        let mut pending = None;
        match self.execute_with_heartbeat(&mut job, &mut pending).await {
            Ok(Some((kind, result))) => self.complete(job, pending, kind, result).await,
            Ok(None) => Ok(()),
            Err(error) if error.command_may_have_committed() || storage_unconfirmed(&error) => Err(error),
            Err(error) => {
                if self.heartbeat_before_save(&mut job, &mut pending).await? {
                    job.mark_failed(Some(safe_failure(&error)), Instant::now())?;
                    self.db.background_jobs().update(&mut job, &mut ReadExecutor::default()).await?;
                }
                Ok(())
            },
        }
    }
    async fn execute_with_heartbeat(
        &self,
        job: &mut BackgroundJob,
        pending: &mut Option<BackgroundJob>,
    ) -> Result<Option<(TransferKind, TransferResult)>> {
        let source = self.source(job).await?;
        let actor = source.actor(&job.requested_by, &job.request_id)?;
        let work = self.handler.execute(source.kind, &source.input, &actor);
        work_with_heartbeat(
            work,
            source.kind.is_export(),
            HEARTBEAT_INTERVAL,
            &mut (self, job, pending),
            |(process, job, pending)| Box::pin(process.heartbeat(job, pending)),
        )
        .await?
        .transpose()
        .map(|result| result.map(|result| (source.kind, result)))
    }

    async fn heartbeat(&self, job: &mut BackgroundJob, pending: &mut Option<BackgroundJob>) -> Result<bool> {
        let repo = self.db.background_jobs();
        loop {
            let mut next = job.clone();
            if next.heartbeat_execution(Instant::now()).is_err() {
                // 本地收到确认的租约可能已经过期，但上一次未确认的续约仍可能有效。
                if !self.restore_pending_renewal(job, pending).await? {
                    return Ok(false);
                }
                continue;
            }

            let retrying = pending.is_some();
            let attempt = pending.get_or_insert(next);
            match repo.update(attempt, &mut ReadExecutor::default()).await {
                Ok(()) => {
                    *job = attempt.clone();
                    *pending = None;
                    if !retrying {
                        return Ok(true);
                    }
                },
                Err(persistence_core::Error::OptimisticLockingError) if retrying => {
                    if !self.restore_pending_renewal(job, pending).await? {
                        return Ok(false);
                    }
                },
                Err(persistence_core::Error::OptimisticLockingError) => return Ok(false),
                Err(error) => return Err(error.into()),
            }
        }
    }

    async fn restore_pending_renewal(
        &self,
        job: &mut BackgroundJob,
        pending: &mut Option<BackgroundJob>,
    ) -> Result<bool> {
        let Some(attempt) = pending.as_ref() else {
            return Ok(false);
        };
        if attempt.clone().heartbeat_execution(Instant::now()).is_err() {
            return Ok(false);
        }
        let current =
            self.db.background_jobs().find_by_id(&job.base.id, &mut ReadExecutor::default()).await?;
        let Some(current) = current.filter(|current| matches_pending_renewal(attempt, current)) else {
            return Ok(false);
        };
        *job = current;
        *pending = None;
        Ok(true)
    }

    async fn heartbeat_before_save(
        &self,
        job: &mut BackgroundJob,
        pending: &mut Option<BackgroundJob>,
    ) -> Result<bool> {
        loop {
            match self.heartbeat(job, pending).await {
                Err(error) if storage_unconfirmed(&error) => sleep(HEARTBEAT_RETRY_INTERVAL).await,
                result => return result,
            }
        }
    }

    async fn complete(
        &self,
        mut job: BackgroundJob,
        mut pending: Option<BackgroundJob>,
        kind: TransferKind,
        result: TransferResult,
    ) -> Result<()> {
        if !self.heartbeat_before_save(&mut job, &mut pending).await? {
            return Ok(());
        }
        let key = format!("data-transfer/{}/result-{}.enc", job.base.id, job.base.version);
        let mut asset = self.save_private(&key, &result, &job.requested_by).await?;
        let source_expiry = self.source_expiry(&job).await?;
        asset.expires_at = asset.expires_at.map(|expires| expires.min(source_expiry));

        if !self.heartbeat_before_save(&mut job, &mut pending).await? {
            return Ok(());
        }
        let mut items = self
            .db
            .background_job_items()
            .list_entities_by_job(&BackgroundJobId::new(&job.base.id), &mut ReadExecutor::default())
            .await?;
        let preview_summary = apply_outcome(&mut job, &mut items, &result)?
            .and_then(|decoded| preview_result_summary(kind, &decoded));
        job.update(JobUpdate {
            result_file_asset_id: Some(asset.base.id.clone().into()),
            result_expires_at: asset.expires_at,
        });

        let db = self.db.clone();
        db.client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    db.file_assets().create(&asset, executor).await?;
                    for item in &mut items {
                        db.background_job_items().update(item, executor).await?;
                    }
                    db.background_jobs().update(&mut job, executor).await?;
                    if let Some(summary) = preview_summary {
                        db.bulk_job()
                            .record_job_summary(&BackgroundJobId::new(&job.base.id), &summary, executor)
                            .await?;
                    }
                    Ok::<_, Error>(())
                })
            })
            .await
    }
}

async fn work_with_heartbeat<T, State>(
    work: impl Future<Output = T>,
    stop_on_lease_loss: bool,
    heartbeat_interval: Duration,
    state: &mut State,
    mut renew: impl for<'a> FnMut(&'a mut State) -> BoxFuture<'a, Result<bool>>,
) -> Result<Option<T>> {
    tokio::pin!(work);
    let mut heartbeat = interval(heartbeat_interval);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            result = &mut work => return Ok(Some(result)),
            _ = heartbeat.tick() => match renew(state).await {
                Ok(true) => {},
                Err(error) if storage_unconfirmed(&error) => {},
                lost => {
                    // 可能写入业务的命令仍须等原事务与回执收尾。
                    if !stop_on_lease_loss {
                        work.await;
                    }
                    return lost.map(|_| None);
                }
            }
        }
    }
}

fn storage_unconfirmed(error: &Error) -> bool {
    matches!(
        error,
        Error::RepositoryError(persistence_core::Error::DatabaseError(_)) | Error::TransientTransaction(_)
    )
}

fn matches_pending_renewal(attempt: &BackgroundJob, current: &BackgroundJob) -> bool {
    if attempt.base.version.checked_add(1) != Some(current.base.version) {
        return false;
    }
    let mut expected = attempt.clone();
    expected.base.version = current.base.version;
    expected.base.updated_at = current.base.updated_at;
    expected == *current
}

fn safe_failure(error: &Error) -> String {
    match error {
        Error::Forbidden(_) | Error::Unauthenticated(_) => {
            "当前账号权限或可处理范围已变化，请联系管理员核对权限，再返回业务页提交".into()
        },
        Error::ValidationError(message)
        | Error::BusinessLogicError(message)
        | Error::ConflictError(message) => message.chars().take(400).collect::<String>(),
        Error::InvalidInput(_) => "字段校验未通过，请返回业务页面核对输入".into(),
        _ => "处理未完成，请查询原任务状态后再决定是否重新提交".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::data_transfer::submit::test_batch;

    #[tokio::test]
    async fn transient_heartbeat_failure_keeps_original_work_and_result() {
        let (finished, signal) = tokio::sync::oneshot::channel();
        let renewals = AtomicUsize::new(0);
        let executions = AtomicUsize::new(0);
        let work = async {
            executions.fetch_add(1, Ordering::Relaxed);
            signal.await.unwrap();
            "original result"
        };

        let outcome = work_with_heartbeat(
            work,
            false,
            Duration::from_millis(1),
            &mut (Some(finished), &renewals),
            |(finished, renewals)| {
                Box::pin(async move {
                    if renewals.fetch_add(1, Ordering::Relaxed) == 0 {
                        return Err(persistence_core::Error::DatabaseError(mongodb::error::Error::custom(
                            "temporary renewal failure",
                        ))
                        .into());
                    }
                    if let Some(finished) = finished.take() {
                        finished.send(()).unwrap();
                    }
                    Ok(true)
                })
            },
        )
        .await
        .unwrap();

        assert_eq!(outcome, Some("original result"));
        assert_eq!(executions.load(Ordering::Relaxed), 1);
        assert!(renewals.load(Ordering::Relaxed) >= 2);
    }

    #[test]
    fn ambiguous_renewal_accepts_only_the_original_attempt() {
        let (mut confirmed, _) = test_batch();
        confirmed.claim_execution(Instant::from_unix_secs(100)).unwrap();
        let mut attempt = confirmed.clone();
        attempt.heartbeat_execution(Instant::from_unix_secs(120)).unwrap();

        let mut persisted = attempt.clone();
        persisted.base.version += 1;
        persisted.base.updated_at = 121;
        assert!(matches_pending_renewal(&attempt, &persisted));

        let recovery_time = Instant::from_unix_secs(225);
        assert!(confirmed.heartbeat_execution(recovery_time).is_err());
        assert!(persisted.clone().heartbeat_execution(recovery_time).is_ok());

        persisted.last_progress_at = Some(Instant::from_unix_secs(220));
        assert!(!matches_pending_renewal(&attempt, &persisted));
        assert!(!matches_pending_renewal(&attempt, &attempt));
    }
}
