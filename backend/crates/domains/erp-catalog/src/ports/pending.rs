//! 商品命令可持久化的已准备附件批次消费端口。

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use erp_core::ids::FileAssetId;
use mongodb::Database;
use persistence_core::Executor;

use crate::error::Result;

/// Facts and persist hook for files constructed before a catalog business transaction.
///
/// Catalog receives attachment IDs and consume-once checks. It must not receive
/// `FileAsset` entities, S3 clients or audit aggregates. Outer `PendingFileAssets`
/// preparation stays in `erp-processes`.
#[async_trait]
pub trait PendingAttachmentBatch: Send + Sync {
    /// 把临时文件引用替换为本批次的正式资产 ID。
    ///
    /// 完成临时引用替换时返回 `true`；该 ID 不是临时引用时返回 `false`。临时引用无效或不能消费时返回 `erp_core::Error`。
    ///
    /// `id` 为待解析的文件 ID；属于本批次临时引用时就地改为正式 ID。
    fn resolve_id(&self, id: &mut FileAssetId, used: &mut HashSet<String>) -> erp_core::Result<bool>;

    /// 拒绝业务命令未消费的已上传文件。
    ///
    /// 没有遗留文件时无返回值。存在未消费的上传文件时返回 `erp_core::Error`。
    fn ensure_all_used(&self, used: &HashSet<String>) -> erp_core::Result<()>;

    /// 判断正式资产 ID 是否属于本批次。属于本批次时返回 `true`。
    fn contains_id(&self, id: &FileAssetId) -> bool;

    /// 在调用方选定的执行器上持久化已准备的文件元数据。持久化失败时返回商品领域错误。
    async fn persist(&self, db: &Database, executor: &mut dyn Executor) -> Result<()>;

    /// 判断本批次是否没有待持久化的文件。没有待写入文件时返回 `true`。
    fn is_empty(&self) -> bool;
}

/// Empty batch used by single-domain commands that do not register new files.
#[derive(Debug, Default, Clone, Copy)]
pub struct EmptyPendingAttachments;

#[async_trait]
impl PendingAttachmentBatch for EmptyPendingAttachments {
    fn resolve_id(&self, id: &mut FileAssetId, _used: &mut HashSet<String>) -> erp_core::Result<bool> {
        let value = id.as_ref().trim();
        if !value.starts_with("pending-file:") {
            return Ok(false);
        }
        let token = value.strip_prefix("pending-file:").unwrap_or("");
        if token.trim().is_empty() {
            return Err(erp_core::Error::from(crate::error::messages::ports::FILE_MISSING));
        }
        Err(erp_core::Error::from(crate::error::messages::ports::ATTACHMENT_INVALID))
    }

    fn ensure_all_used(&self, used: &HashSet<String>) -> erp_core::Result<()> {
        if used.is_empty() {
            Ok(())
        } else {
            Err(erp_core::Error::from(crate::error::messages::ports::FILE_INVALID))
        }
    }

    fn contains_id(&self, _id: &FileAssetId) -> bool {
        false
    }

    async fn persist(&self, _db: &Database, _executor: &mut dyn Executor) -> Result<()> {
        Ok(())
    }

    fn is_empty(&self) -> bool {
        true
    }
}

#[async_trait]
impl PendingAttachmentBatch for Arc<dyn PendingAttachmentBatch> {
    fn resolve_id(&self, id: &mut FileAssetId, used: &mut HashSet<String>) -> erp_core::Result<bool> {
        (**self).resolve_id(id, used)
    }

    fn ensure_all_used(&self, used: &HashSet<String>) -> erp_core::Result<()> {
        (**self).ensure_all_used(used)
    }

    fn contains_id(&self, id: &FileAssetId) -> bool {
        (**self).contains_id(id)
    }

    async fn persist(&self, db: &Database, executor: &mut dyn Executor) -> Result<()> {
        (**self).persist(db, executor).await
    }

    fn is_empty(&self) -> bool {
        (**self).is_empty()
    }
}
