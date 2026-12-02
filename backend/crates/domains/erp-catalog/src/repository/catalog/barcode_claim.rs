//! 条码读取与唯一占用写入加入正式 SKU 的同一事务。

use persistence_core::{Executor, mongo_ops};

use super::CatalogRepository;
use crate::Result;
use crate::entity::catalog::SkuRevision;
use crate::entity::catalog::sku_barcode_claim::SkuBarcodeClaim;
use crate::repository::CatalogExt;

impl CatalogRepository<'_> {
    /// 复验已有归属并写入共同唯一条码占用点。
    ///
    /// 空条码不产生占用；同一 SKU 的历次修订复用并更新占用版本。执行器没有事务会话时返回 [`crate::Error::Internal`]；SKU 标识为空或条码、SKU
    /// 标识过长时返回校验错误；其他 SKU 占用或历史歧义时返回冲突错误；唯一键争用、乐观锁或数据库读写失败时返回对应错误。空条码直接返回 `Ok(())`，不建立占用。
    pub async fn claim_sku_barcode(&self, revision: &SkuRevision, executor: &mut dyn Executor) -> Result<()> {
        let Some(barcode) = revision.barcode.as_deref().map(str::trim).filter(|value| !value.is_empty())
        else {
            return Ok(());
        };
        if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
            return Err(crate::error::messages::catalog::sku_reservation_required());
        }

        let owners = self.barcode_owner_sku_ids(barcode, executor).await?;
        let repository = self.db.sku_barcode_claims();
        match repository.find_by_id(barcode, executor).await? {
            Some(mut claim) => {
                claim.ensure_owner(revision.sku_id.as_ref(), &owners)?;
                repository.update(&mut claim, executor).await?;
            },
            None => {
                let claim = SkuBarcodeClaim::new(barcode, revision.sku_id.as_ref())?;
                claim.ensure_owner(revision.sku_id.as_ref(), &owners)?;
                repository.create(&claim, executor).await?;
            },
        }
        Ok(())
    }

    /// 保存已有 SKU 的修订前同事务争用条码身份。
    ///
    /// 唯一归属核对与修订写入成功。条码校验失败、归属冲突、执行器缺少事务会话，或修订写入失败时返回错误。
    pub async fn create_sku_revision(
        &self,
        revision: &SkuRevision,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let sku = self
            .db
            .skus()
            .find_by_id(revision.sku_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::error::messages::catalog::create_sku_revision_sku_not_found)?;
        self.lock_product_match(sku.product_id.as_ref(), executor).await?;
        self.claim_sku_barcode(revision, executor).await?;

        mongo_ops::insert_one(&self.db.sku_revisions().collection(), revision, executor).await?;
        Ok(())
    }
}
