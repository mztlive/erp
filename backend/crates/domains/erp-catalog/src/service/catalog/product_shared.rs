use std::collections::HashSet;

use erp_support::FileAssetExt;
use erp_support::repository::prelude::FileAssetRepositoryExt;
use id_generator::next_id;
use persistence_core::Executor;

use super::CatalogService;
use crate::dto::{ProductMediaInput, ProductSkuInput};
use crate::entity::catalog::product_revision_media::{
    MediaRole, ProductRevisionMedia, ProductRevisionMediaData, ensure_unique_media_sort_orders,
};
use crate::entity::catalog::{
    ProductBrandId, ProductCategoryId, ProductKind, ProductRevisionId, ProductRevisionMediaId, UnitOfMeasure,
    UnitOfMeasureId,
};
use crate::error::Result;
use crate::ports::PendingAttachmentBatch;
use crate::repository::CatalogExt;

impl CatalogService {
    // 校验商品创建/编辑引用的字典（分类/品牌/基础单位）与分类-商品类型兼容性。
    //
    // 合法时返回 `Ok(())`。字典不存在/停用或分类不允许商品类型时返回错误。
    //
    // 沿用调用方的执行器，不另开事务。
    //
    // `skus` 为 SKU 行（校验每个基础单位存在且启用）。
    pub(super) async fn ensure_product_dictionaries(
        &self,
        category_id: &ProductCategoryId,
        brand_id: &ProductBrandId,
        skus: &[ProductSkuInput],
        product_kind: ProductKind,
        pending_assets: &dyn PendingAttachmentBatch,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let unit_ids = skus.iter().map(|sku| sku.base_unit_id.clone()).collect::<Vec<_>>();
        let references = self
            .db
            .catalog()
            .catalog_reference_data(Some(category_id), brand_id, &unit_ids, executor)
            .await?;

        let category = references
            .category
            .ok_or_else(crate::error::messages::catalog::ensure_product_dictionaries_product_not_found)?;
        if category.product_kind != product_kind {
            return Err(crate::error::messages::catalog::ensure_product_dictionaries_product_disallowed());
        }
        if references.brand.is_none() {
            return Err(crate::error::messages::catalog::catalog_product_not_found());
        }
        ensure_units_available(&unit_ids, &references.units)?;

        let asset_ids = skus
            .iter()
            .filter_map(|sku| sku.main_image_asset_id.as_ref())
            .filter(|asset_id| !pending_assets.contains_id(asset_id))
            .cloned()
            .collect::<Vec<_>>();
        if !self.db.file_assets().missing_file_asset_ids(&asset_ids, executor).await?.is_empty() {
            return Err(
                crate::error::messages::catalog::ensure_product_dictionaries_product_specification_not_found(
                ),
            );
        }
        Ok(())
    }

    // 按轮播图、详情图的顺序校验引用并构造商品媒体行。
    pub(super) async fn build_spu_media(
        &self,
        revision_id: &ProductRevisionId,
        carousel_media: &[ProductMediaInput],
        detail_media: &[ProductMediaInput],
        pending_assets: &dyn PendingAttachmentBatch,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ProductRevisionMedia>> {
        let carousel = self
            .build_media_rows(revision_id, carousel_media, MediaRole::Carousel, pending_assets, executor)
            .await?;
        let detail = self
            .build_media_rows(revision_id, detail_media, MediaRole::Detail, pending_assets, executor)
            .await?;
        Ok(carousel.into_iter().chain(detail).collect())
    }

    // 构造媒体行（校验 `file_asset` 引用存在，媒体角色与顺序落位）。
    //
    // 返回媒体实体集合。媒体文件不存在或同用途顺序重复时返回错误。
    //
    // 沿用调用方的执行器，不另开事务。
    //
    // `role` 为媒体用途。
    async fn build_media_rows(
        &self,
        revision_id: &ProductRevisionId,
        inputs: &[ProductMediaInput],
        role: MediaRole,
        pending_assets: &dyn PendingAttachmentBatch,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ProductRevisionMedia>> {
        let asset_ids = inputs
            .iter()
            .map(|input| &input.file_asset_id)
            .filter(|asset_id| !pending_assets.contains_id(asset_id))
            .cloned()
            .collect::<Vec<_>>();
        if !self.db.file_assets().missing_file_asset_ids(&asset_ids, executor).await?.is_empty() {
            return Err(crate::error::messages::catalog::file_not_found());
        }

        let rows = inputs
            .iter()
            .map(|input| {
                ProductRevisionMedia::new(
                    ProductRevisionMediaId::new(next_id()),
                    ProductRevisionMediaData {
                        product_revision_id: revision_id.clone(),
                        file_asset_id: input.file_asset_id.clone(),
                        media_role: role,
                        sort_order: input.sort_order,
                        alt_text: input.alt_text.clone(),
                    },
                )
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        ensure_unique_media_sort_orders(&rows)?;
        Ok(rows)
    }
}

// 解析商品命令中全部临时文件引用，并返回实际被引用的临时键集合。
//
// 返回被实际解析到的临时键集合。临时引用无法解析时，下层错误映射为 `Error::Logic`。
//
// - `carousel_media`：轮播图输入；临时引用会被就地替换。
// - `detail_media`：详情图输入；临时引用会被就地替换。
// - `skus`：SKU 输入；主图临时引用会被就地替换。
pub(super) fn resolve_product_file_references(
    carousel_media: &mut [ProductMediaInput],
    detail_media: &mut [ProductMediaInput],
    skus: &mut [ProductSkuInput],
    pending_assets: &dyn PendingAttachmentBatch,
) -> Result<HashSet<String>> {
    let mut used = HashSet::new();
    for media in carousel_media.iter_mut().chain(detail_media.iter_mut()) {
        pending_assets.resolve_id(&mut media.file_asset_id, &mut used)?;
    }

    for sku in skus {
        if let Some(asset_id) = sku.main_image_asset_id.as_mut() {
            pending_assets.resolve_id(asset_id, &mut used)?;
        }
    }
    Ok(used)
}

// 校验批量读取的基础单位完整且全部启用。
//
// 每个引用均存在且启用时返回 `Ok(())`。任一单位缺失时返回 `NotFound`，停用时返回业务逻辑错误。
pub(super) fn ensure_units_available(
    expected_ids: &[UnitOfMeasureId],
    units: &[UnitOfMeasure],
) -> Result<()> {
    for unit_id in expected_ids {
        let unit = units
            .iter()
            .find(|unit| unit.base.id == unit_id.as_ref())
            .ok_or_else(crate::error::messages::catalog::unit_not_found)?;
        if !unit.is_active() {
            return Err(crate::error::messages::catalog::unit_blocked());
        }
    }
    Ok(())
}
