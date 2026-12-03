//! 新任务的轻量私有上下文与任务同事务保存，不读取上传文件即可识别类型。
use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::BackgroundJobId;
use erp_support::repository::bulk_job::BackgroundJobInput;
use erp_support::{BackgroundJob, BulkJobExt, FileAssetExt};
use persistence_core::{Executor, ReadExecutor};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::access::ReaderJob;
use super::types::Envelope;
use super::{DataTransferProcess, TransferContext, TransferKind};
use crate::Result;

pub(crate) const CONTEXT_FORMAT: &str = "data_transfer_context_v1";
pub(super) const PREVIEW_SUMMARY_FORMAT: &str = "data_transfer_preview_summary_v1";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContextInput {
    pub kind: TransferKind,
    pub input: Value,
    pub expires_at: i64,
}

impl ContextInput {
    pub(super) fn new(source: &Envelope, expires_at: Instant) -> Self {
        let mut input = TransferContext::from_input(source.kind, &source.input).context;
        if let Some(scope) = source.input.get("scope").filter(|value| value.is_string()) {
            input["scope"] = scope.clone();
        }
        // 门户绑定版本只用于当前认证重验，TransferContext 的公开白名单不包含 session。
        if source.kind == TransferKind::PortalBatch {
            input["session"] = source.input["session"].clone();
        }
        Self { kind: source.kind, input, expires_at: expires_at.unix_secs() }
    }

    pub(super) fn record(&self) -> Result<BackgroundJobInput> {
        let bytes = serde_json::to_vec(self)
            .map_err(|_| crate::errors::messages::data_transfer::task_context_unavailable())?;
        Ok(BackgroundJobInput::new(CONTEXT_FORMAT, bytes)?)
    }
}

impl DataTransferProcess {
    // 已有分类直接复用；历史本人任务仅在真实任务资格通过后解密源文件。
    //
    // reader 为已授权任务，actor 为当前读取身份。
    //
    // 任务的轻量业务上下文。
    //
    // 当前资格、文件、有效期或输入格式无效时拒绝。
    pub(super) async fn reader_context(
        &self,
        reader: &ReaderJob,
        actor: &AuditActor,
    ) -> Result<ContextInput> {
        if let Some(context) = &reader.context {
            return Ok(context.clone());
        }

        let job = &reader.job;
        let id = job
            .input_file_asset_id
            .as_ref()
            .ok_or_else(crate::errors::messages::data_transfer::reader_context_task_input_missing)?;
        let (source, asset): (Envelope, _) = self.reader_private(job, id.as_ref(), actor).await?;
        let expires =
            asset.expires_at.ok_or_else(crate::errors::messages::data_transfer::task_input_not_found)?;

        let context = ContextInput::new(&source, expires);
        self.qualify_context(job, &context, actor).await?;
        Ok(context)
    }

    // 仅读取选择固定业务资格所需的任务上下文，不回退到私有文件解密。
    //
    // id 为真实任务，executor 为已核验当前身份的读取快照。
    //
    // 已保存的分类及业务引用；历史任务无独立上下文时返回空。
    //
    // 数据库或上下文损坏时拒绝。
    pub(super) async fn stored_context(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<ContextInput>> {
        self.db
            .bulk_job()
            .strict_job_input(&BackgroundJobId::new(id), CONTEXT_FORMAT, executor)
            .await?
            .map(|bytes| decode_context(&bytes))
            .transpose()
    }

    pub(super) async fn source_expiry(&self, job: &BackgroundJob) -> Result<Instant> {
        let id = job
            .input_file_asset_id
            .as_ref()
            .ok_or_else(crate::errors::messages::data_transfer::reader_context_task_input_missing)?;
        self.db
            .file_assets()
            .find_by_id(id.as_ref(), &mut ReadExecutor::default())
            .await?
            .filter(|asset| asset.created_by == job.requested_by && asset.destroyed_at.is_none())
            .and_then(|asset| asset.expires_at)
            .ok_or_else(crate::errors::messages::data_transfer::task_input_not_found)
    }
}

// 仅保留续办判断需要的标识和状态，原工作簿、报价条款和失败明细仍在受控结果文件中。
pub(super) fn preview_result_summary(kind: TransferKind, result: &Value) -> Option<BackgroundJobInput> {
    let summary = compact_preview_result(kind, result)?;
    // 超出私有上下文容量的结果保留原文件读取链路。
    BackgroundJobInput::new(PREVIEW_SUMMARY_FORMAT, summary.to_string().into_bytes()).ok()
}

fn compact_preview_result(kind: TransferKind, result: &Value) -> Option<Value> {
    match kind {
        TransferKind::InquiryPreview | TransferKind::InquiryCreationPreview => {
            Some(json!({ "preview_id": result["preview_id"] }))
        },
        TransferKind::SupplierQuotePreview => {
            let issues = result["issues"].as_array().is_some_and(|issues| !issues.is_empty());
            let rows: Vec<_> = result["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| {
                    let imported = row["status"] == "已导入";
                    let evidence = if imported { &row["previous"] } else { &row["quote"] };
                    let evidence = json!({ "quote_id": evidence["quote_id"], "revision_no": evidence["revision_no"],
                        "line_id": evidence["line_id"], "supplier_id": evidence["supplier_id"] });
                    if imported {
                        json!({ "status": "已导入", "previous": evidence })
                    } else {
                        json!({ "quote": evidence })
                    }
                })
                .collect();
            Some(json!({ "rows": rows, "issues": if issues { vec![Value::Null] } else { vec![] } }))
        },
        _ => None,
    }
}

pub(crate) fn decode_context(bytes: &[u8]) -> Result<ContextInput> {
    let input: ContextInput = serde_json::from_slice(bytes)
        .map_err(|_| crate::errors::messages::data_transfer::task_context_corrupt())?;
    if !input.input.is_object() || input.expires_at <= 0 {
        return Err(crate::errors::messages::data_transfer::task_context_corrupt());
    }
    Ok(input)
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;

    use super::*;

    #[test]
    fn preview_summary_preserves_only_resume_evidence() {
        let reply = json!({
            "issues": [{"message": "private error details"}],
            "rows": [{"status":"已导入", "previous": {"quote_id":"q1", "revision_no":2,
                "line_id":"l1", "supplier_id":"s1", "terms": {"price":"private"}},
                "quote":{"quote_id":"not-yet-written"}},
                {"status":"新增", "quote":{"quote_id":"q2", "revision_no":1,
                    "line_id":"l2", "supplier_id":"s2", "internal_note":"private"}}]
        });
        let summary = compact_preview_result(TransferKind::SupplierQuotePreview, &reply).unwrap();
        assert_eq!(
            summary,
            json!({"issues":[null], "rows":[
                {"status":"已导入", "previous":{"quote_id":"q1", "revision_no":2, "line_id":"l1", "supplier_id":"s1"}},
                {"quote":{"quote_id":"q2", "revision_no":1, "line_id":"l2", "supplier_id":"s2"}}
            ]})
        );
        assert_eq!(
            compact_preview_result(TransferKind::InquiryPreview, &json!({"preview_id":"id", "rows":[1]})),
            Some(json!({"preview_id": "id"})),
        );
    }

    #[test]
    fn compact_context_retains_private_portal_binding_without_file_or_command_content() {
        let source = Envelope {
            kind: TransferKind::PortalBatch,
            account: "portal".into(),
            account_kind: AccountKind::Supplier,
            input: json!({"session":{"account":"portal","account_version":2,"binding_version":3},
                "request":{"rows":[{"input":{"secret":"SECRET"}}]},"content_base64":"SECRET"}),
        };
        let snapshot = ContextInput::new(&source, Instant::from_unix_secs(200));
        assert_eq!(snapshot.input["session"]["binding_version"], 3);
        assert_eq!(snapshot.expires_at, 200);
        assert!(!serde_json::to_string(&snapshot).unwrap().contains("SECRET"));
        assert!(TransferContext::from_input(snapshot.kind, &snapshot.input).context.get("session").is_none());
    }

    #[test]
    fn malformed_compact_records_fail_without_mutating_non_object_json() {
        for value in [
            json!({"kind":"sales_orders","input":"invalid","expires_at":200}),
            json!({"kind":"sales_orders","input":{},"expires_at":0}),
            json!({"kind":"unknown","input":{},"expires_at":200}),
        ] {
            assert!(decode_context(&serde_json::to_vec(&value).unwrap()).is_err());
        }
    }
}
