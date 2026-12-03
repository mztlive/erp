//! 健康检查启动与结果事务；外部调用位于两个事务之间。
use std::time::{Duration, Instant as MonotonicInstant};

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::AccountKind;
use erp_core::common::time::Instant;
use erp_identity::{AccessControlExt, AccessTarget};
use erp_permissions::internal;
use erp_supply::entity::failure::SupplierFailureClass;
use erp_supply::entity::supplier_api::{HealthCheckResult, SupplierApiConnection, SupplierHealthCheckRun};
use erp_supply::ports::supplier_api_gateway::{ClassifiedError, SupplierApiGateway};
use erp_supply::repository::SupplierApiExt;
use erp_supply::service::supplier_api::SupplierApiService;
use erp_supply::service::supplier_api::context::digest;
use erp_support::repository::prelude::BackgroundJobRepositoryImportExt;
use erp_support::{BackgroundJob, BulkJobExt, JobStatus, SUPPLIER_HEALTH_CHECK_JOB_TYPE};
use mongodb::Database;
use persistence_core::{Executor, NoTransaction, Transactional};

use super::SupplierConnectionExecutionProcess;
use super::failure::{persist_health_failure_task, settle_health_failure};
use crate::Result;
use crate::errors::messages::supplier_connection_execution as messages;

const HEALTH_CHECK_TIMEOUT: Duration = Duration::from_secs(30);

struct ClaimedHealthJob {
    connection: SupplierApiConnection,
    job: BackgroundJob,
    run: SupplierHealthCheckRun,
    actor: AuditActor,
}

impl SupplierConnectionExecutionProcess {
    /// 领取一项等待中的检查，或结算失联的原检查。网关调用在事务之外执行。
    /// 数据库或业务写入失败时返回原错误，后续轮次按持久化状态继续。
    pub async fn process_due_health_job(&self) -> Result<()> {
        let Some(candidate) = self
            .db
            .background_jobs()
            .claimable_jobs(
                SUPPLIER_HEALTH_CHECK_JOB_TYPE,
                Instant::now().unix_secs() - 120,
                1,
                &mut NoTransaction,
            )
            .await?
            .pop()
        else {
            return Ok(());
        };
        if let Some(claimed) = self.claim_health_job(candidate.base.id).await? {
            let (outcome, latency_ms) =
                invoke_health_check(self.gateway.as_ref(), &claimed.connection, &claimed.run).await;
            self.finish_health_job(claimed, outcome, latency_ms).await?;
        }
        Ok(())
    }

    async fn claim_health_job(&self, job_id: String) -> Result<Option<ClaimedHealthJob>> {
        let authorization = self.authorization.clone();
        let db = self.db.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let Some(mut job) = db.background_jobs().find_by_id(&job_id, executor).await? else {
                        return Ok(None);
                    };
                    let at = Instant::now();
                    let pending = job.status == JobStatus::Pending;
                    if !job.claim_execution(at)? {
                        return Ok(None);
                    }
                    let mut run = db
                        .supplier_api()
                        .health_run_for_job(&job.base.id, executor)
                        .await?
                        .ok_or_else(messages::record_not_found)?;
                    if !pending {
                        settle_without_probe(
                            &db,
                            &mut job,
                            &mut run,
                            at,
                            interrupted_health_check(),
                            executor,
                        )
                        .await?;
                        return Ok(None);
                    }

                    run.start(at)?;
                    let actor = health_requester(&db, &job.requested_by, executor).await?;
                    let actor = match actor {
                        Some(actor) => match authorization
                            .require(
                                &actor,
                                &internal::CONNECTION_HEALTH_CHECK,
                                AccessTarget::Operation,
                                executor,
                            )
                            .await
                        {
                            Ok(_) => Some(actor),
                            Err(
                                erp_identity::Error::Forbidden(_) | erp_identity::Error::Unauthenticated(_),
                            ) => None,
                            Err(error) => return Err(error.into()),
                        },
                        None => None,
                    };
                    let Some(actor) = actor else {
                        let failure = ClassifiedError {
                            class: SupplierFailureClass::BusinessRejected,
                            code: "HEALTH_CHECK_AUTHORIZATION_REVOKED".into(),
                            summary: messages::HEALTH_CHECK_AUTHORIZATION_REVOKED.into(),
                        };
                        settle_without_probe(&db, &mut job, &mut run, at, failure, executor).await?;
                        return Ok(None);
                    };
                    let connection = db
                        .supplier_api()
                        .connection(&run.connection_id, executor)
                        .await?
                        .ok_or_else(messages::connection_not_found)?;
                    if connection.technical_config_version != run.technical_config_version {
                        settle_without_probe(&db, &mut job, &mut run, at, changed_health_config(), executor)
                            .await?;
                        return Ok(None);
                    }
                    db.background_jobs().update(&mut job, executor).await?;
                    SupplierApiService::new(db.clone()).persist_health_run(&mut run, executor).await?;
                    Ok(Some(ClaimedHealthJob { connection, job, run, actor }))
                })
            })
            .await
    }

    async fn finish_health_job(
        &self,
        claimed: ClaimedHealthJob,
        outcome: std::result::Result<(), ClassifiedError>,
        latency_ms: u64,
    ) -> Result<()> {
        let db = self.db.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let ClaimedHealthJob { job: claimed_job, actor, .. } = claimed;
                    let mut job = db
                        .background_jobs()
                        .find_by_id(&claimed_job.base.id, executor)
                        .await?
                        .ok_or_else(messages::task_not_found)?;
                    if !is_current_health_claim(&job, &claimed_job) {
                        return Ok(());
                    }
                    let mut run =
                        db.supplier_api().health_run_for_job(&job.base.id, executor).await?.ok_or_else(
                            crate::errors::messages::supplier_connection_execution::record_not_found,
                        )?;
                    let mut connection =
                        db.supplier_api().connection(&run.connection_id, executor).await?.ok_or_else(
                            crate::errors::messages::supplier_connection_execution::connection_not_found,
                        )?;

                    let at = Instant::now();
                    let config_changed = connection.technical_config_version != run.technical_config_version;
                    let service = SupplierApiService::new(db.clone());
                    if config_changed {
                        let error = changed_health_config();
                        settle_health_failure(&mut job, &mut run, at, latency_ms, &error)?;
                        persist_health_failure_task(&db, &connection, &job, &error, &actor, executor).await?;
                    } else if let Err(error) = &outcome {
                        settle_health_failure(&mut job, &mut run, at, latency_ms, error)?;
                        if error.class != SupplierFailureClass::ResultUnknown {
                            connection.record_health(HealthCheckResult::Failed, at);
                            connection.stable.touch(actor.id());
                            service.persist_connection(&mut connection, executor).await?;
                        }
                        persist_health_failure_task(&db, &connection, &job, error, &actor, executor).await?;
                    } else {
                        job.record_progress(1, 0, 0, at)?;
                        job.mark_succeeded(at)?;
                        run.succeed(at, latency_ms)?;
                        connection.record_health(HealthCheckResult::Healthy, at);
                        connection.stable.touch(actor.id());
                        service.persist_connection(&mut connection, executor).await?;
                    }

                    persist_health_result(&db, &mut job, &mut run, &actor, executor).await
                })
            })
            .await
    }
}

async fn health_requester(
    db: &Database,
    user_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<AuditActor>> {
    db.accounts()
        .find_by_id(user_id, executor)
        .await?
        .filter(|account| account.is_active_backoffice())
        .map(|account| {
            AuditActor::new(account.base.id.clone(), account.secret.account().into(), account.kind)
                .with_actor_name_snapshot(Some(account.name))
                .map_err(Into::into)
        })
        .transpose()
}

fn is_current_health_claim(job: &BackgroundJob, claimed: &BackgroundJob) -> bool {
    job.status == JobStatus::Running && job.finished_at.is_none() && job.base.version == claimed.base.version
}

fn changed_health_config() -> ClassifiedError {
    ClassifiedError {
        class: SupplierFailureClass::ResultUnknown,
        code: "TECHNICAL_CONFIG_CHANGED".into(),
        summary: messages::CONNECTION_CHANGED_DURING_HEALTH_CHECK.into(),
    }
}

fn interrupted_health_check() -> ClassifiedError {
    ClassifiedError {
        class: SupplierFailureClass::ResultUnknown,
        code: "HEALTH_CHECK_INTERRUPTED".into(),
        summary: messages::HEALTH_CHECK_INTERRUPTED.into(),
    }
}

// 失联检查可能已调用外部接口。登记原任务结果未知并保留最后确认的连接健康状态。
async fn settle_without_probe(
    db: &Database,
    job: &mut BackgroundJob,
    run: &mut SupplierHealthCheckRun,
    at: Instant,
    failure: ClassifiedError,
    executor: &mut dyn Executor,
) -> Result<()> {
    settle_health_failure(job, run, at, 0, &failure)?;
    let worker = "system:supplier-health-check";
    let actor = AuditActor::new(worker.into(), worker.into(), AccountKind::Admin);
    persist_health_result(db, job, run, &actor, executor).await
}

async fn persist_health_result(
    db: &Database,
    job: &mut BackgroundJob,
    run: &mut SupplierHealthCheckRun,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    db.background_jobs().update(job, executor).await?;
    SupplierApiService::new(db.clone()).persist_health_run(run, executor).await?;

    let audit = actor.clone().resource_log_with_id(
        format!("w20-health-audit-{}", digest(&[&job.base.id])),
        "supplier_api_connection.health_check.settle",
        "supplier_api_connection",
        run.connection_id.to_string(),
        Some(format!("job_id={};status={}", job.base.id, job.status.as_str())),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

async fn invoke_health_check(
    gateway: &dyn SupplierApiGateway,
    connection: &SupplierApiConnection,
    run: &SupplierHealthCheckRun,
) -> (std::result::Result<(), ClassifiedError>, u64) {
    let started_at = MonotonicInstant::now();
    let outcome =
        tokio::time::timeout(HEALTH_CHECK_TIMEOUT, gateway.health_check(connection, run.check_type))
            .await
            .unwrap_or_else(|_| {
                Err(ClassifiedError {
                    class: SupplierFailureClass::ResultUnknown,
                    code: "HEALTH_CHECK_TIMEOUT".into(),
                    summary: messages::HEALTH_CHECK_TIMEOUT.into(),
                })
            });
    let latency_ms = u64::try_from(started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
    (outcome, latency_ms)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Mutex;

    use erp_core::ids::{BackgroundJobId, SupplierAccountId, SupplierApiConnectionId};
    use erp_supply::entity::supplier_api::{
        SupplierApiConnectionData, SupplierApiConnectionStatus, SupplierConnectorType,
        SupplierHealthCheckRunData, SupplierHealthCheckStatus, SupplierHealthCheckType,
    };
    use erp_support::{SupplierGovernanceJobKind, SupplierGovernanceJobSpec};

    use super::*;

    struct TypedHealthGateway(Mutex<Vec<(String, SupplierHealthCheckType)>>);
    impl SupplierApiGateway for TypedHealthGateway {
        fn health_check<'a>(
            &'a self,
            connection: &'a SupplierApiConnection,
            check_type: SupplierHealthCheckType,
        ) -> Pin<Box<dyn Future<Output = std::result::Result<(), ClassifiedError>> + Send + 'a>> {
            Box::pin(async move {
                self.0.lock().unwrap().push((connection.base.id.clone(), check_type));
                if check_type == SupplierHealthCheckType::CapabilityMetadata {
                    return Err(ClassifiedError {
                        class: SupplierFailureClass::CapabilityGap,
                        code: "DGSS_CAPABILITY_METADATA_UNSUPPORTED".into(),
                        summary: "能力元数据未核验".into(),
                    });
                }
                Ok(())
            })
        }
    }

    fn started(
        check_type: SupplierHealthCheckType,
    ) -> (SupplierApiConnection, BackgroundJob, SupplierHealthCheckRun) {
        let connection = SupplierApiConnection::new(
            SupplierApiConnectionId::new("conn-1"),
            SupplierApiConnectionData {
                supplier_id: SupplierAccountId::new("supplier-1"),
                connection_code: "dgss-test".into(),
                connector_type: SupplierConnectorType::Dangaoshushu,
                endpoint_reference: "unbound".into(),
                credential_reference: None,
                rate_limit_policy: None,
                status: SupplierApiConnectionStatus::Disabled,
            },
            "actor",
        )
        .unwrap();
        let mut job = BackgroundJob::for_supplier_governance(SupplierGovernanceJobSpec {
            job_id: BackgroundJobId::new("job-1"),
            connection_id: "conn-1".into(),
            kind: SupplierGovernanceJobKind::HealthCheck,
            requested_by: "actor".into(),
            idempotency_hash: "1234567890abcdef".into(),
        })
        .unwrap();
        let mut run = SupplierHealthCheckRun::new(
            "run-1",
            SupplierHealthCheckRunData {
                connection_id: SupplierApiConnectionId::new("conn-1"),
                background_job_id: job.base.id.clone(),
                check_type,
                technical_config_version: connection.technical_config_version,
                capability_versions: vec![],
                requested_by: "actor".into(),
                idempotency_key_hash: "1234567890abcdef".into(),
                request_fingerprint: "1234567890abcdef".into(),
            },
        )
        .unwrap();

        job.start(Instant::now()).unwrap();
        run.start(Instant::now()).unwrap();
        (connection, job, run)
    }

    #[tokio::test]
    async fn health_invoke_preserves_started_check_type_and_metadata_failure_is_not_success() {
        let gateway = TypedHealthGateway(Mutex::new(vec![]));
        for check_type in [
            SupplierHealthCheckType::Connectivity,
            SupplierHealthCheckType::Authentication,
            SupplierHealthCheckType::CapabilityMetadata,
        ] {
            let mut started = started(check_type);
            let (outcome, latency_ms) = invoke_health_check(&gateway, &started.0, &started.2).await;
            if check_type == SupplierHealthCheckType::CapabilityMetadata {
                let error = outcome.unwrap_err();
                assert_eq!(error.class, SupplierFailureClass::CapabilityGap);
                assert_eq!(error.code, "DGSS_CAPABILITY_METADATA_UNSUPPORTED");
                settle_health_failure(&mut started.1, &mut started.2, Instant::now(), latency_ms, &error)
                    .unwrap();
                assert_eq!(started.1.status, JobStatus::Failed);
                assert_eq!(started.2.status, SupplierHealthCheckStatus::Failed);
                assert_ne!(started.0.last_health_result, Some(HealthCheckResult::Healthy));
            } else {
                assert!(outcome.is_ok());
            }
        }

        assert_eq!(
            *gateway.0.lock().unwrap(),
            [
                ("conn-1".into(), SupplierHealthCheckType::Connectivity),
                ("conn-1".into(), SupplierHealthCheckType::Authentication),
                ("conn-1".into(), SupplierHealthCheckType::CapabilityMetadata),
            ]
        );
    }

    #[test]
    fn recovering_an_expired_probe_marks_the_original_unknown_and_fences_its_result() {
        let (_, mut job, mut run) = started(SupplierHealthCheckType::Authentication);
        let initial = job.last_progress_at.unwrap().unix_secs();
        let original_claim = job.clone();
        assert!(!job.claim_execution(Instant::from_unix_secs(initial + 119)).unwrap());
        assert!(is_current_health_claim(&job, &original_claim));
        let mut superseded = job.clone();
        superseded.base.version += 1;
        assert!(!is_current_health_claim(&superseded, &original_claim));

        let recovered_at = Instant::from_unix_secs(initial + 120);
        assert!(job.claim_execution(recovered_at).unwrap());
        settle_health_failure(&mut job, &mut run, recovered_at, 0, &interrupted_health_check()).unwrap();
        assert_eq!(job.base.id, original_claim.base.id);
        assert_eq!(job.status, JobStatus::Failed);
        assert_eq!(run.status, SupplierHealthCheckStatus::Unknown);
        assert!(!is_current_health_claim(&job, &original_claim));
    }
}
