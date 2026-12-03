use std::time::Duration;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_support::{
    BackgroundJob, BackgroundJobView, FileAsset, FileAssetExt, FileAssetId, JobStatus,
    RegisterFileAssetRequest, RetentionClass, SensitivityClass, content_fingerprint,
};
use id_generator::next_id;
use persistence_core::{Executor, ReadExecutor, Transactional};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use tokio::time::timeout;

use super::access::same_job;
use super::types::Envelope;
use super::{DataTransferProcess, TransferResult};
use crate::Result;

impl DataTransferProcess {
    /// 查询本人任务，供业务页在无全局任务管理权限时恢复进度。
    ///
    /// 当前认证人及任务 ID。
    ///
    /// 本人文件任务状态。
    ///
    /// 越权或不存在时拒绝。
    pub async fn status(&self, id: &str, actor: &AuditActor) -> Result<BackgroundJobView> {
        Ok(self.owned_job(id, actor).await?.into())
    }

    pub(super) async fn save_private<T: Serialize>(
        &self,
        key: &str,
        value: &T,
        actor: &str,
    ) -> Result<FileAsset> {
        let json = serde_json::to_string(value)
            .map_err(|_| crate::errors::messages::data_transfer::task_code_failed())?;
        if json.len() > 96 * 1024 * 1024 {
            return Err(crate::errors::messages::data_transfer::task_invalid());
        }

        let encrypted = self.codec.encrypt(&json)?;
        let byte_size = u64::try_from(encrypted.len())
            .map_err(|_| crate::errors::messages::data_transfer::file_overflow())?;
        timeout(
            Duration::from_secs(60),
            self.storage.save_owned_with_content_type(
                key.to_string(),
                encrypted.into_bytes(),
                Some("application/octet-stream"),
            ),
        )
        .await
        .map_err(|_| crate::errors::messages::data_transfer::task_file_save_failed())?
        .map_err(|_| crate::errors::messages::data_transfer::task_file_failed())?;

        let expires = Instant::now().unix_secs() + 7 * 86400;
        Ok(FileAsset::new(
            FileAssetId::new(next_id()),
            RegisterFileAssetRequest {
                storage_object_key: key.into(),
                file_name: "后台任务私有文件.enc".into(),
                content_type: "application/octet-stream".into(),
                byte_size,
                content_hmac: content_fingerprint(&json, self.codec.fingerprint_key()),
                sensitivity_class: SensitivityClass::HighlySensitive,
                retention_class: RetentionClass::SevenDays,
                expires_at: Some(
                    u64::try_from(expires)
                        .map_err(|_| crate::errors::messages::data_transfer::file_invalid())?,
                ),
            }
            .into_data(actor)?,
        )?)
    }
    // 后台执行使用的私有文件读取；外部入口通过 reader_private 完成资格检查。
    //
    // id、owner 为执行任务绑定的文件及原提交人。
    //
    // 完整性检查通过的私有内容。
    //
    // 归属、有效期、存储、密文或内容格式无效时拒绝。
    pub(super) async fn read_private<T: DeserializeOwned>(&self, id: &str, owner: &str) -> Result<T> {
        let asset = self.private_asset(id, owner, &mut ReadExecutor::default()).await?;
        self.decrypt_private(&asset).await
    }

    pub(super) async fn private_asset(
        &self,
        id: &str,
        owner: &str,
        executor: &mut dyn Executor,
    ) -> Result<FileAsset> {
        let asset = self
            .db
            .file_assets()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::errors::messages::data_transfer::task_file_not_found)?;
        if asset.created_by != owner
            || asset.destroyed_at.is_some()
            || asset.expires_at.is_none_or(|at| at <= Instant::now())
        {
            return Err(crate::errors::messages::data_transfer::task_file_expired());
        }
        Ok(asset)
    }

    async fn decrypt_private<T: DeserializeOwned>(&self, asset: &FileAsset) -> Result<T> {
        let bytes = timeout(Duration::from_secs(60), self.storage.read(&asset.storage_object_key))
            .await
            .map_err(|_| crate::errors::messages::data_transfer::decrypt_private_task_file_failed())?
            .map_err(|_| crate::errors::messages::data_transfer::task_file_read_failed())?;
        if asset.expires_at.is_none_or(|at| at <= Instant::now()) {
            return Err(crate::errors::messages::data_transfer::task_file_expired());
        }

        let text = std::str::from_utf8(&bytes)
            .map_err(|_| crate::errors::messages::data_transfer::task_file_corrupt())?;
        let json = self.codec.decrypt(text)?;
        if content_fingerprint(&json, self.codec.fingerprint_key()) != asset.content_hmac.as_str() {
            return Err(crate::errors::messages::data_transfer::task_file_validation_failed());
        }
        serde_json::from_str(&json).map_err(|_| crate::errors::messages::data_transfer::task_file_invalid())
    }

    // 文件元数据与当前任务资格共用快照；外部下载解密在提交后执行。
    //
    // job 为原任务，id 为其私有文件，actor 为本次读取身份。
    //
    // 已解密内容及同快照文件元数据。
    //
    // 当前资格失效、任务变化、过期或私有文件不可用时拒绝。
    pub(super) async fn reader_private<T: DeserializeOwned>(
        &self,
        job: &BackgroundJob,
        id: &str,
        actor: &AuditActor,
    ) -> Result<(T, FileAsset)> {
        let process = self.clone();
        let job = job.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        let asset = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let current = process.reader(&job.base.id, &actor, true, executor).await?;
                    same_job(&job, &current.job)?;
                    process.private_asset(&id, &job.requested_by, executor).await
                })
            })
            .await?;

        Ok((self.decrypt_private(&asset).await?, asset))
    }
    pub(super) async fn source(&self, job: &BackgroundJob) -> Result<Envelope> {
        let id = job
            .input_file_asset_id
            .as_ref()
            .ok_or_else(crate::errors::messages::data_transfer::reader_context_task_input_missing)?;
        self.read_private(id.as_ref(), &job.requested_by).await
    }
    /// 返回未过期且仍获授权的结果；工作台开票任务仅供本人下载。
    ///
    /// 后台任务 ID 和当前认证人。
    ///
    /// 受控文件或导入预览结果。
    ///
    /// 非本人读取导入、未完成、过期、撤权、范围变化或文件不可用时拒绝。
    pub async fn result(&self, id: &str, actor: &AuditActor) -> Result<TransferResult> {
        let reader = self.reader_snapshot(id, actor, true).await?;
        let job = &reader.job;
        if !matches!(job.status, JobStatus::Succeeded | JobStatus::Failed | JobStatus::PartiallySucceeded)
            || job.finished_at.is_none()
            || job.result_expires_at.is_none_or(|at| at <= Instant::now())
        {
            return Err(crate::errors::messages::data_transfer::task_result_incomplete());
        }

        let compact = self.reader_context(&reader, actor).await?;
        let source_id = job
            .input_file_asset_id
            .as_ref()
            .ok_or_else(crate::errors::messages::data_transfer::reader_context_task_input_missing)?;
        let (source, _): (Envelope, _) = self.reader_private(job, source_id.as_ref(), actor).await?;
        if source.kind != compact.kind {
            return Err(crate::errors::messages::data_transfer::task_context_failed());
        }

        let asset = job
            .result_file_asset_id
            .as_ref()
            .ok_or_else(crate::errors::messages::data_transfer::task_result_not_found)?;
        let (mut result, _): (TransferResult, _) = self.reader_private(job, asset.as_ref(), actor).await?;
        self.handler.authorize_result(source.kind, &source.input, &result.authorization, actor).await?;

        if !result.metadata.is_object() {
            result.metadata = json!({});
        }
        result.metadata["completed_at"] = json!(job.finished_at);
        result.metadata["expires_at"] = json!(job.result_expires_at);

        let decoded = if result.content_type == "application/json" {
            Some(
                serde_json::from_slice(&result.bytes()?)
                    .map_err(|_| crate::errors::messages::data_transfer::task_result_invalid())?,
            )
        } else {
            None
        };
        let mut context = self.handler.context(compact.kind, &compact.input, decoded.as_ref(), actor).await?;
        if !reader.owned {
            context.retain_classification();
        }
        result.metadata["kind"] = json!(source.kind);
        result.metadata["context"] = context.context;

        self.validate_reader(job, actor).await?;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use erp_party::SensitiveDataCodec;

    use super::*;

    #[test]
    fn private_envelope_codec_roundtrips_and_detects_tampered_fingerprint() {
        let codec = SensitiveDataCodec::from_secret(b"test-secret-at-least-32-bytes-long");
        let payload = serde_json::json!({ "ok": true, "rows": [1, 2, 3] }).to_string();
        let digest = content_fingerprint(&payload, codec.fingerprint_key());
        let cipher = codec.encrypt(&payload).unwrap();
        let restored = codec.decrypt(&cipher).unwrap();
        assert_eq!(restored, payload);
        assert_eq!(content_fingerprint(&restored, codec.fingerprint_key()), digest);
        assert_ne!(content_fingerprint("tampered", codec.fingerprint_key()), digest);
    }
}
