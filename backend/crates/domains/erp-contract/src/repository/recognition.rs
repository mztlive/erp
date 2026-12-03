//! 导入任务仓储，所有读写均限定创建人。
use entity_core::{BaseModel, NOT_DELETED_TIMESTAMP_BSON};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Repository, mongo_ops};
use serde::{Deserialize, Serialize};

use super::templates::page;
use crate::entity::recognition::{
    ContractImport, ImportCommand, ImportFailure, ImportSource, ImportStage, ImportStatus,
};
use crate::{PageView, Result, UploadContractView};
pub const IMPORTS: &str = "contract_imports";

/// 合同导入任务摘要投影行（排除大体积 `ocr`、`extraction` 与 `confirmation` 载荷）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractImportSummaryRow {
    #[serde(flatten)]
    pub base: BaseModel,
    pub owner_id: String,
    pub command: ImportCommand,
    pub source: ImportSource,
    pub status: ImportStatus,
    #[serde(default)]
    pub stage: Option<ImportStage>,
    pub started_at: Option<u64>,
    pub failure: Option<ImportFailure>,
    pub result: Option<UploadContractView>,
    #[serde(default)]
    pub customer_id: Option<String>,
}

/// 合同领域拥有导入任务集合。
pub trait ContractImportExt {
    /// 取得合同识别任务集合的仓储，供写入任务状态和按创建人查询；执行器由调用方提供。
    fn contract_imports(&self) -> Repository<'_, ContractImport>;
}
impl ContractImportExt for Database {
    fn contract_imports(&self) -> Repository<'_, ContractImport> {
        Repository::new(self, IMPORTS)
    }
}

/// 在任务详情或命令中，用认证创建人和任务 ID 一起查询，不把单独的 ID 当作凭证。不存在与不可见统一返回 `NotFound`。
pub async fn owned(
    db: &Database,
    owner: &str,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<ContractImport> {
    db.contract_imports()
        .find_one(doc! { "id": id, "owner_id": owner }, executor)
        .await?
        .ok_or_else(crate::error::messages::recognition::import_task_not_found_or_inaccessible)
}

/// 同一创建人重试导入请求时，按其身份及原请求键查原任务。无记录返回 `None`，传播数据库读取错误。
pub async fn replay(
    db: &Database,
    owner: &str,
    key: &str,
    executor: &mut dyn Executor,
) -> Result<Option<ContractImport>> {
    Ok(db
        .contract_imports()
        .find_one(doc! { "owner_id": owner, "command.request_key": key }, executor)
        .await?)
}

/// 按创建人列出识别任务，可用追加归档的目标合同缩小结果。沿用当前执行器倒序分页，页码限制在 1 至 1,000,000，每页 20 条；传播读取错误。
pub async fn list(
    db: &Database,
    owner: &str,
    number: u64,
    revision_contract_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<PageView<ContractImport>> {
    page(
        db.contract_imports(),
        import_filter(owner, revision_contract_id),
        (number.clamp(1, 1_000_000), 20),
        executor,
    )
    .await
}

fn import_filter(owner: &str, revision_contract_id: Option<&str>) -> Document {
    let mut filter = doc! { "owner_id": owner };
    if let Some(id) = revision_contract_id {
        filter.insert("command.revision_target.contract_id", id);
    }
    filter
}

fn summary_projection() -> Document {
    doc! {
        "ocr": 0,
        "extraction": 0,
        "confirmation": 0,
    }
}

/// 按创建人列出合同识别摘要行（排除 `ocr`/`extraction`/`confirmation` 大载荷，按创建时间倒序）。
pub async fn list_summaries_by_owner(
    db: &Database,
    owner: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<ContractImportSummaryRow>> {
    let options = FindOptions::builder()
        .sort(doc! { "created_at": -1, "id": -1 })
        .projection(summary_projection())
        .build();
    Ok(mongo_ops::find_many(
        &db.collection::<ContractImportSummaryRow>(IMPORTS),
        doc! { "owner_id": owner, "deleted_at": NOT_DELETED_TIMESTAMP_BSON },
        options,
        executor,
    )
    .await?)
}

/// 按创建人与任务 ID 读取单条合同识别摘要行（排除 `ocr`/`extraction` 大载荷）。
pub async fn find_summary_owned(
    db: &Database,
    owner: &str,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<ContractImportSummaryRow>> {
    let options = FindOptions::builder().limit(1).projection(summary_projection()).build();
    let mut rows = mongo_ops::find_many(
        &db.collection::<ContractImportSummaryRow>(IMPORTS),
        doc! { "id": id, "owner_id": owner, "deleted_at": NOT_DELETED_TIMESTAMP_BSON },
        options,
        executor,
    )
    .await?;
    Ok(rows.drain(..).next())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::recognition::{ImportCommand, ImportFailure, ImportSource, ImportStatus};
    #[test]
    fn revision_history_always_intersects_owner_and_target_contract() {
        assert_eq!(import_filter("owner-a", None), doc! { "owner_id": "owner-a" });
        assert_eq!(
            import_filter("owner-a", Some("contract-a")),
            doc! {
                "owner_id": "owner-a", "command.revision_target.contract_id": "contract-a",
            }
        );
    }

    #[test]
    fn import_task_round_trips_with_structured_evidence() {
        let task = ContractImport {
            base: entity_core::BaseModel::fake(),
            owner_id: "owner".into(),
            command: ImportCommand {
                request_key: "request-123".into(),
                expected_customer_id: None,
                revision_target: None,
            },
            source: ImportSource {
                file_asset_id: "file1".into(),
                file_name: "contract.pdf".into(),
                sha256: "digest".into(),
                page_count: 1,
            },
            status: ImportStatus::Failed,
            stage: None,
            started_at: Some(100),
            ocr: None,
            extraction: None,
            failure: Some(ImportFailure::new("OCR_NOT_CONFIGURED", "尚未配置")),
            result: None,
            confirmation: None,
            customer_id: None,
        };

        let encoded = mongodb::bson::serialize_to_document(&task).unwrap();
        let restored: ContractImport = mongodb::bson::deserialize_from_document(encoded).unwrap();
        assert_eq!(restored.extraction, task.extraction);
        assert_eq!(restored.source.sha256, "digest");
    }

    #[test]
    fn summary_row_deserializes_without_large_ocr_or_extraction_payloads() {
        let mut task = ContractImport {
            base: entity_core::BaseModel::fake(),
            owner_id: "owner-1".into(),
            command: ImportCommand {
                request_key: "request-123".into(),
                expected_customer_id: None,
                revision_target: None,
            },
            source: ImportSource {
                file_asset_id: "file1".into(),
                file_name: "contract.pdf".into(),
                sha256: "digest".into(),
                page_count: 3,
            },
            status: ImportStatus::Review,
            stage: Some(crate::entity::recognition::ImportStage::PreparingReview),
            started_at: Some(100),
            ocr: None,
            extraction: None,
            failure: None,
            result: None,
            confirmation: None,
            customer_id: Some("cust-1".into()),
        };
        task.base.id = "ci-1".into();
        let mut encoded = mongodb::bson::serialize_to_document(&task).unwrap();
        encoded.remove("ocr");
        encoded.remove("extraction");
        encoded.remove("confirmation");
        let summary: ContractImportSummaryRow = mongodb::bson::deserialize_from_document(encoded).unwrap();
        assert_eq!(summary.base.id, "ci-1");
        assert_eq!(summary.source.file_name, "contract.pdf");
        assert_eq!(summary.status, ImportStatus::Review);
        assert_eq!(summary_projection(), doc! { "ocr": 0, "extraction": 0, "confirmation": 0 });
    }
}
