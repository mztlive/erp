//! 登记加密输入和后台任务；相同请求只能重放同一载荷。
use application_core::AuditActor;
use application_core::command::CommandFingerprint;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::internal;
use erp_supplier::dto::import_job::SupplierImportJobRequest;
use erp_support::repository::prelude::*;
use erp_support::{
    BackgroundJob, BackgroundJobAggregate, BackgroundJobAggregateData, BackgroundJobId, BackgroundJobItem,
    BackgroundJobItemDraft, BackgroundJobItemId, BackgroundJobRegistration, BackgroundJobView, BulkJobExt,
    JobType,
};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use super::{SUPPLIER_IMPORT_DOMAIN, SupplierImportProcess};
use crate::{Error, Result};

impl SupplierImportProcess {
    /// 提交供应商批量导入时，把提交人与完整输入纳入来源指纹；加密保存源文件后再原子登记任务和行，不在提交请求内建档。
    ///
    /// `actor`：提交人，参与源内容指纹。
    ///
    /// 返回新建任务；同一提交身份且载荷相同则返回已有任务。
    ///
    /// 请求校验失败、内容超过 10 MB、编码或保存失败、事务失败，或同一提交身份对应不同载荷时返回错误。
    pub async fn submit(
        &self,
        request: SupplierImportJobRequest,
        actor: &AuditActor,
    ) -> Result<BackgroundJobView> {
        request.validate()?;
        let json = serde_json::to_string(&request)
            .map_err(|_| crate::errors::messages::shared::import_code_failed())?;
        if json.len() > 10 * 1024 * 1024 {
            return Err(crate::errors::messages::supplier_import::import_disallowed());
        }

        let source = CommandFingerprint::from_parts([
            hex::encode(self.codec.fingerprint_key()),
            actor.id().to_string(),
            json.clone(),
        ])
        .digest_hex()
        .to_string();
        let (job, items) = build_job(&request, actor.id(), &source)?;
        if let Some(existing) = self.replay(&job, actor).await? {
            return Ok(existing.into());
        }

        let encrypted = self.codec.encrypt(&json)?;
        self.storage
            .save_with_content_type(
                source_key(&source),
                encrypted.as_bytes(),
                Some("application/octet-stream"),
            )
            .await
            .map_err(|_| crate::errors::messages::supplier_import::save_supplier_failed())?;

        self.persist(job, items, actor).await
    }

    // 查询原提交并验证操作者与完整内容；旧记录无指纹时拒绝重放。
    async fn replay(&self, proposed: &BackgroundJob, actor: &AuditActor) -> Result<Option<BackgroundJob>> {
        let db = self.db.clone();
        let authorization = self.job_access.service.clone();
        let proposed = proposed.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    replay_registration(&db, &authorization, &actor, &proposed, executor).await
                })
            })
            .await
    }

    // 源文件保存后登记供应商导入任务及明细；唯一键竞争或提交结果未知时，按原提交身份和指纹查证，不重复登记。
    async fn persist(
        &self,
        job: BackgroundJob,
        items: Vec<BackgroundJobItem>,
        actor: &AuditActor,
    ) -> Result<BackgroundJobView> {
        let authorization = self.job_access.service.clone();
        let operator = actor.clone();
        let db = self.db.clone();
        let copy = job.clone();
        let result = db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(
                    async move { register_job(&db, &authorization, &operator, &copy, items, executor).await },
                )
            })
            .await;

        match result {
            Ok(BackgroundJobRegistration::Created) => Ok(job.into()),
            Ok(BackgroundJobRegistration::ReplaySame(existing)) => {
                ensure_replay(&existing, &job)?;
                Ok(existing.into())
            },
            Ok(BackgroundJobRegistration::ConflictDifferentPayload(_)) => Err(conflict()),
            Err(error) => {
                if let Some(existing) = self.replay(&job, actor).await? {
                    return Ok(existing.into());
                }
                Err(error)
            },
        }
    }
}

// 回放前重验当前入口资格，批次身份与结果读取共用原事务。
async fn replay_registration(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    proposed: &BackgroundJob,
    executor: &mut dyn Executor,
) -> Result<Option<BackgroundJob>> {
    authorization
        .require(actor, &internal::SUPPLIER_IMPORT_SUBMIT, AccessTarget::Operation, executor)
        .await?;
    let existing = db.background_jobs().find_by_request_id(&proposed.request_id, executor).await?;
    if let Some(job) = &existing {
        ensure_replay(job, proposed)?;
    }
    Ok(existing)
}

// S3 写入完成后，在原登记事务重新授权并创建任务及明细。
async fn register_job(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    job: &BackgroundJob,
    items: Vec<BackgroundJobItem>,
    executor: &mut dyn Executor,
) -> Result<BackgroundJobRegistration> {
    authorization
        .require(actor, &internal::SUPPLIER_IMPORT_SUBMIT, AccessTarget::Operation, executor)
        .await?;
    Ok(db.bulk_job().create_job_with_items(job, items, executor).await?)
}

// 用服务端生成的摘要组成加密对象路径，不接受客户端路径。
//
// `source`：源内容摘要的十六进制文本。
//
// 返回 `supplier-import/{source}.enc`。
pub(super) fn source_key(source: &str) -> String {
    format!("supplier-import/{source}.enc")
}

// 构造有界任务聚合；源内容摘要写入任务身份，行明细覆盖全部模板行。
//
// `actor`：提交人账号；`source`：源内容摘要。
//
// 返回待落库的任务和行明细。
//
// 任务聚合构造失败时返回错误。
pub(super) fn build_job(
    request: &SupplierImportJobRequest,
    actor: &str,
    source: &str,
) -> Result<(BackgroundJob, Vec<BackgroundJobItem>)> {
    let drafts = request
        .rows
        .iter()
        .map(|row| BackgroundJobItemDraft {
            id: BackgroundJobItemId::new(next_id()),
            object_type: Some("supplier_import_row".into()),
            object_id: Some(row.cell(1).chars().take(30).collect::<String>())
                .filter(|s| !s.is_empty())
                .or(Some("未填写供应商名称".into())),
            expected_version: None,
            expected_hash: None,
            worksheet_name: Some(request.file_name.chars().take(30).collect()),
            source_row_no: Some(row.row_number),
            source_column_name: None,
        })
        .collect();
    Ok(BackgroundJobAggregate::new(
        BackgroundJobId::new(next_id()),
        BackgroundJobAggregateData {
            job_no: format!(
                "SI-{}",
                CommandFingerprint::from_parts([actor.to_string(), request.request_id.clone()]).digest_hex()
            ),
            job_type: JobType::Import,
            domain_job_type: Some(SUPPLIER_IMPORT_DOMAIN.into()),
            domain_job_id: Some(source.into()),
            selection_snapshot_id: None,
            requested_by: actor.into(),
            request_id: format!(
                "supplier-import:{}",
                CommandFingerprint::from_parts([actor.into(), request.request_id.clone()]).digest_hex()
            ),
            input_file_asset_id: None,
            result_file_asset_id: None,
            declared_total_count: request.rows.len() as u64,
        },
        drafts,
    )?
    .into_parts())
}

// 同一提交身份不得切换操作者、业务类型或源数据；旧记录没有指纹时也拒绝。
//
// `existing`：已落库的任务；`proposed`：本次请求构造的任务。
//
// 操作者、业务类型和请求指纹都一致时返回。
//
// 任一字段不一致或已有任务没有指纹时返回冲突。
pub(super) fn ensure_replay(existing: &BackgroundJob, proposed: &BackgroundJob) -> Result<()> {
    if existing.requested_by != proposed.requested_by
        || existing.domain_job_type != proposed.domain_job_type
        || existing.request_fingerprint.is_none()
        || existing.request_fingerprint != proposed.request_fingerprint
    {
        return Err(conflict());
    }
    Ok(())
}
fn conflict() -> Error {
    crate::errors::messages::shared::submission_import_conflict()
}

#[cfg(test)]
pub(super) mod tests {
    use erp_core::common::time::BusinessDate;
    use erp_supplier::dto::import::SupplierImportRow;

    use super::*;
    pub(crate) fn fixture() -> (BackgroundJob, Vec<BackgroundJobItem>) {
        let request = SupplierImportJobRequest {
            request_id: "req-1".into(),
            file_name: "供应商.xlsx".into(),
            rows: vec![SupplierImportRow {
                row_number: 9,
                cells: vec!["供应商".into(); 23],
                party_no: "PTY-1".into(),
                supplier_no: "SUP-1".into(),
                effective_from: BusinessDate::from_ymd(2026, 9, 11).unwrap(),
                parse_errors: vec![],
            }],
        };
        build_job(&request, "actor-1", &"a".repeat(64)).unwrap()
    }
    // 验证：授权设施拒绝后，回放不读取任务，登记不写入任务或明细。
    #[tokio::test]
    async fn authorization_failure_stops_registration_and_replay_before_database_access() {
        use erp_core::AccountKind;
        use erp_identity::testing::unavailable_authorization;
        use mongodb::Client;
        use persistence_core::testing::SnapshotExecutor;

        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("supplier_import_registration_unit");
        let authorization = unavailable_authorization();
        let actor = AuditActor::new("actor-1".into(), "operator".into(), AccountKind::Admin);
        let (job, items) = fixture();

        let replay_error =
            replay_registration(&db, &authorization, &actor, &job, &mut SnapshotExecutor::default())
                .await
                .expect_err("未授权不能回放");
        let write_error =
            register_job(&db, &authorization, &actor, &job, items, &mut SnapshotExecutor::default())
                .await
                .expect_err("未授权不能登记");

        for error in [replay_error, write_error] {
            assert!(matches!(error, Error::Internal(reason) if reason == "测试授权设施不可用"));
        }
    }

    #[test]
    fn creates_pending_items_and_replays_only_identical_payload() {
        let (job, items) = fixture();
        let (mut same, _) = fixture();
        assert_ne!(job.base.id, same.base.id);
        assert!(ensure_replay(&job, &same).is_ok());
        assert_eq!(items[0].source_row_no, Some(9));
        assert_eq!(job.total_count, 1);
        assert!(items[0].status.is_none());

        same.request_fingerprint = None;
        assert!(ensure_replay(&same, &job).is_err());
        let (mut changed, _) = fixture();
        changed.requested_by = "other".into();
        assert!(ensure_replay(&changed, &job).is_err());
        changed = fixture().0;
        changed.request_fingerprint = Some(CommandFingerprint::from_parts(["changed source".into()]));
        assert!(ensure_replay(&changed, &job).is_err());
    }
}
