//! ERP 审批集成仓储：业务对象快照与通知 outbox。

pub mod adjustment_people;
mod outbox;
mod runtime_read;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::bson::{Document, doc};
pub use outbox::ApprovalNotificationOutboxRepositoryExt;
use persistence_core::{Error, Executor, Repository, Result, mongo_ops};
pub use runtime_read::{
    ApprovalRuntimeReadPage, ApprovalRuntimeReadRepository, ApprovalRuntimeReadRow, ApprovalRuntimeReadScope,
    ApprovalRuntimeReadTypeScope,
};

use crate::entity::approval_integration::ApprovalSubjectSnapshot;
use crate::entity::document_registry::DocumentType;
use crate::repository::ApprovalIntegrationExt;

/// 仅保留客户回款中由指定经办人提交过核销审批的单据。
pub fn receipt_settlement_submitter_stages(operators: &[String]) -> Vec<Document> {
    vec![
        doc! { "$lookup": { "from": mongodb::Database::APPROVAL_SUBJECT_SNAPSHOTS, "let": { "linked": "$id" },
        "pipeline": [
            { "$match": { "$and": [
                { "$expr": { "$eq": ["$business_object_id", "$$linked"] } },
                { "document_type": DocumentType::CustomerReceipt.as_str(), "payload.submitted_by": { "$in": operators }, "deleted_at": NOT_DELETED_TIMESTAMP_BSON }
            ] } },
            { "$project": { "id": 1 } }
        ], "as": "scope_operators" } },
        doc! { "$match": { "scope_operators.0": { "$exists": true } } },
    ]
}

// 从 facet `total` 段提取计数（`items`/`total` 两段式分页拼装的共用入口）。
//
// 空页兜底为 0；负数或越界计数失败关闭。重复检查的 stage 定义仍保留在各自调用方。
//
// 返回非负总数。
//
// 计数为负或超出 `u64` 时返回越界错误。
//
// `count`：facet `total` 段首行计数（`None` 表示空页）；`scope`：计数越界时的错误域标签。
pub(crate) fn facet_total_or_empty(count: Option<i64>, scope: &'static str) -> Result<u64> {
    let Some(count) = count else {
        return Ok(0);
    };
    u64::try_from(count).map_err(|_| Error::EntityMetadataOutOfRange(scope))
}

/// 写入与实例一一对应的不可变业务对象快照。
#[allow(async_fn_in_trait)]
pub trait ApprovalSubjectSnapshotRepositoryExt {
    /// 插入启动时冻结的业务对象快照；写后不得再更新。
    /// 插入成功时无返回值。
    ///
    /// 同一实例已有快照或 MongoDB 写入失败时返回错误。
    ///
    /// `snapshot`：启动时冻结的业务对象快照。
    async fn create_immutable_snapshot(
        &self,
        snapshot: &ApprovalSubjectSnapshot,
        executor: &mut dyn Executor,
    ) -> Result<()>;

    /// 按已授权对象批量读取提交快照；调用方仍须校验对象类型和审批版本。
    /// 返回未删除的匹配快照。
    ///
    /// 数据库读取失败时返回错误。
    ///
    /// `objects`：单据类型和业务身份；使用现有类型/对象/版本复合索引；`executor`：调用方事务执行器。
    async fn list_by_business_objects(
        &self,
        objects: &[(crate::entity::document_registry::DocumentType, String)],
        executor: &mut dyn Executor,
    ) -> Result<Vec<ApprovalSubjectSnapshot>>;

    /// 按审批实例读取唯一快照。
    /// 返回该实例的快照；没有时返回 `None`。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    ///
    /// `approval_process_instance_id`：审批实例 ID。
    async fn find_by_process_instance_id(
        &self,
        approval_process_instance_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<ApprovalSubjectSnapshot>>;

    /// 按审批实例批量读取不可变业务对象快照。
    /// 返回全部匹配且未删除的快照；调用方按实例 ID 关联。
    ///
    /// MongoDB 查询或反序列化失败时返回错误。
    ///
    /// `approval_process_instance_ids`：当前列表页内的审批实例 ID。
    async fn find_by_process_instance_ids(
        &self,
        approval_process_instance_ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<Vec<ApprovalSubjectSnapshot>>;
}

impl ApprovalSubjectSnapshotRepositoryExt for Repository<'_, ApprovalSubjectSnapshot> {
    async fn create_immutable_snapshot(
        &self,
        snapshot: &ApprovalSubjectSnapshot,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        mongo_ops::insert_one(&self.collection(), snapshot, executor).await
    }

    async fn list_by_business_objects(
        &self,
        objects: &[(crate::entity::document_registry::DocumentType, String)],
        executor: &mut dyn Executor,
    ) -> Result<Vec<ApprovalSubjectSnapshot>> {
        if objects.is_empty() {
            return Ok(Vec::new());
        }
        let clauses = objects
            .iter()
            .map(|(kind, id)| doc! { "document_type": kind.as_str(), "business_object_id": id })
            .collect::<Vec<_>>();
        self.find_many(doc! { "$or": clauses, "deleted_at": NOT_DELETED_TIMESTAMP_BSON }, executor).await
    }

    async fn find_by_process_instance_id(
        &self,
        approval_process_instance_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<ApprovalSubjectSnapshot>> {
        self.find_one(snapshot_by_process_instance_filter(approval_process_instance_id), executor).await
    }

    async fn find_by_process_instance_ids(
        &self,
        approval_process_instance_ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<Vec<ApprovalSubjectSnapshot>> {
        if approval_process_instance_ids.is_empty() {
            return Ok(Vec::new());
        }
        self.find_many(snapshot_by_process_instances_filter(approval_process_instance_ids), executor).await
    }
}

// 按审批实例 ID 定位其冻结快照，由仓储 `find_one` 统一追加未删除条件。
fn snapshot_by_process_instance_filter(approval_process_instance_id: &str) -> Document {
    doc! { "approval_process_instance_id": approval_process_instance_id }
}

// 给批量实例读取构造实例 ID 集合筛选，只定位这些实例的提交快照。
fn snapshot_by_process_instances_filter(approval_process_instance_ids: &[String]) -> Document {
    doc! {
        "approval_process_instance_id": {
            "$in": approval_process_instance_ids,
        }
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::doc;

    use super::snapshot_by_process_instances_filter;

    #[test]
    fn snapshot_batch_filter_uses_only_requested_instances() {
        let filter = snapshot_by_process_instances_filter(&["inst-1".to_string(), "inst-2".to_string()]);
        assert_eq!(
            filter,
            doc! {
                "approval_process_instance_id": {
                    "$in": ["inst-1", "inst-2"],
                }
            }
        );
    }
}
