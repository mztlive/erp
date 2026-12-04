//! 同一份准备批次直接实现商品附件 Port。

use std::collections::HashSet;

use async_trait::async_trait;
use erp_core::ids::FileAssetId;
use erp_support::PendingAttachmentBatch as SupportBatch;
use mongodb::Database;
use persistence_core::Executor;

use crate::PendingFileAssets;

#[async_trait]
impl erp_catalog::PendingAttachmentBatch for PendingFileAssets {
    fn resolve_id(&self, id: &mut FileAssetId, used: &mut HashSet<String>) -> erp_core::Result<bool> {
        SupportBatch::resolve_id(self, id, used)
    }

    fn ensure_all_used(&self, used: &HashSet<String>) -> erp_core::Result<()> {
        SupportBatch::ensure_all_used(self, used)
    }

    fn contains_id(&self, id: &FileAssetId) -> bool {
        SupportBatch::contains_id(self, id)
    }

    async fn persist(&self, db: &Database, executor: &mut dyn Executor) -> erp_catalog::Result<()> {
        SupportBatch::persist(self, db, executor).await
    }

    fn is_empty(&self) -> bool {
        SupportBatch::is_empty(self)
    }
}
