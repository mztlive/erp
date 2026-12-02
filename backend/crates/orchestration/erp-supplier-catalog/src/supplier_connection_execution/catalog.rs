//! 目录同步启动与结果事务；保留与健康检查不同的读取时点。
use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_identity::AccessTarget;
use erp_permissions::supplier_api;
use erp_supply::catalog_membership::repository as memberships;
use erp_supply::entity::supplier_api::SupplierApiConnection;
use erp_supply::ports::supplier_api_gateway::ClassifiedError;
use erp_supply::repository::supplier_catalog::SupplierCatalogExt;
use erp_supply::service::supplier_api::SupplierApiService;
use erp_supply::service::supplier_api::context::digest;
use erp_support::{BackgroundJob, BulkJobExt, JobStatus};
use persistence_core::Transactional;

use super::SupplierConnectionExecutionProcess;
use super::execution::{ConnectionJobExecutionPort, execute};
use super::failure::persist_health_failure_task;
use crate::Result;

impl SupplierConnectionExecutionProcess {
    // 连接目录任务在启动事务重验采集权限、加载连接并标记开始；提交后才访问网关，再用独立事务记录结果。
    // 缺连接 ID、加载失败或启动、结果事务失败时返回错误；网关失败交给结果事务登记。
    pub(super) async fn process_catalog_job(&self, job: BackgroundJob, actor: &AuditActor) -> Result<()> {
        execute(&CatalogExecution { process: self, actor }, job, actor).await
    }

    async fn start_background_job(
        &self,
        job: BackgroundJob,
        actor: &AuditActor,
    ) -> Result<(SupplierApiConnection, BackgroundJob)> {
        let (authorization, actor) = (self.authorization.clone(), actor.clone());
        let db = self.db.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    authorization
                        .require(&actor, &supplier_api::ADOPTIONS_PREVIEW, AccessTarget::Operation, executor)
                        .await?;

                    let mut job = db
                        .background_jobs()
                        .find_by_id(&job.base.id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::supplier_connection_execution::start_background_job_task_not_found)?;
                    if job.status != JobStatus::Pending {
                        return Err(crate::errors::messages::supplier_connection_execution::task_start_end_already_ended());
                    }
                    let connection_id = job.domain_job_id.as_deref().ok_or_else(crate::errors::messages::supplier_connection_execution::catalog_task_missing)?;
                    let connection =
                        SupplierApiService::new(db.clone()).load_connection(connection_id, executor).await?;

                    job.start(Instant::now())?;
                    db.background_jobs().update(&mut job, executor).await?;
                    Ok((connection, job))
                })
            })
            .await
    }

    async fn finish_catalog_job(
        &self,
        job: BackgroundJob,
        connection: SupplierApiConnection,
        outcome: std::result::Result<(), ClassifiedError>,
        actor: &AuditActor,
    ) -> Result<()> {
        let db = self.db.clone();
        let client = db.client().clone();
        let actor = actor.clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let mut job = db
                        .background_jobs()
                        .find_by_id(&job.base.id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::supplier_connection_execution::catalog_task_not_found)?;
                    if job.is_terminal() {
                        memberships::abort_scan(&db, &job.base.id, executor).await?;
                        return Ok(());
                    }

                    let mut run = db
                        .supplier_catalog_runs()
                        .find_by_id(&job.base.id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::supplier_connection_execution::finish_catalog_job_record_not_found)?;

                    let at = Instant::now();
                    run.resume_requested =
                        outcome.as_ref().is_err_and(|error| error.code == "CATALOG_SHUTDOWN");
                    if let Err(error) = &outcome {
                        job.record_progress(0, 0, 1, at)?;
                        job.mark_failed(Some(format!("{}: {}", error.code, error.summary)), at)?;
                        if !run.resume_requested {
                            memberships::abort_scan(&db, &job.base.id, executor).await?;
                            persist_health_failure_task(&db, &connection, &job, error, &actor, executor)
                                .await?;
                        }
                    } else {
                        job.record_progress(1, 0, 0, at)?;
                        job.mark_succeeded(at)?;
                        run.complete()?;
                    }

                    db.supplier_catalog_runs().update(&mut run, executor).await?;
                    db.background_jobs().update(&mut job, executor).await?;

                    let audit = actor.clone().resource_log_with_id(
                        format!("w20-catalog-audit-{}", digest(&[&job.base.id])),
                        "supplier_api_connection.catalog_sync.settle",
                        "supplier_api_connection",
                        connection.base.id,
                        Some(format!("job_id={};status={}", job.base.id, job.status.as_str())),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    Ok(())
                })
            })
            .await
    }
}

/// 生产适配器：启动事务授权并读取连接，结果事务保留外呼结果证据。
struct CatalogExecution<'a> {
    process: &'a SupplierConnectionExecutionProcess,
    actor: &'a AuditActor,
}
impl ConnectionJobExecutionPort for CatalogExecution<'_> {
    type Job = BackgroundJob;
    type Started = (SupplierApiConnection, BackgroundJob);
    type Outcome = std::result::Result<(), ClassifiedError>;
    async fn start(&self, job: Self::Job) -> Result<Self::Started> {
        self.process.start_background_job(job, self.actor).await
    }
    async fn invoke(&self, started: &Self::Started) -> Self::Outcome {
        self.process.scan_catalog(&started.0, &started.1, self.actor).await
    }
    async fn finish(&self, started: Self::Started, outcome: Self::Outcome, actor: &AuditActor) -> Result<()> {
        self.process.finish_catalog_job(started.1, started.0, outcome, actor).await
    }
}
