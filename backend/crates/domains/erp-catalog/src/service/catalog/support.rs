use erp_permissions::catalog as catalog_permissions;
use persistence_core::Executor;

use super::CatalogService;
use crate::entity::catalog::product::Product;
use crate::entity::catalog::product_brand::ProductBrand;
use crate::entity::catalog::product_category::ProductCategory;
use crate::entity::catalog::unit_of_measure::UnitOfMeasure;
use crate::entity::catalog::{ProductBrandId, UnitOfMeasureId};
use crate::error::Result;
use crate::repository::CatalogExt;

impl CatalogService {
    // 解析创建维护人及其主属组织，并校验写范围。
    //
    // 返回维护人 ID 与业务组织。缺主属组织或当前范围不允许创建时拒绝。
    //
    // 沿用调用方的执行器，不另开事务。
    //
    // `requested` 为请求维护人；空则使用操作人。
    pub(super) async fn bind_create_maintainer(
        &self,
        requested: Option<&str>,
        actor: &application_core::AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<(String, String)> {
        let access = self.access();
        access.ensure_writable(actor, &catalog_permissions::PRODUCT_PRODUCT_CREATE, executor).await?;
        access.maintainer_org(requested, actor, executor).await
    }

    // ---------- 私有加载与写入辅助 ----------

    // 按 ID 加载未删除分类。分类不存在时返回 `NotFound`。
    //
    // 沿用调用方的执行器，不另开事务。
    pub(super) async fn load_category(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<ProductCategory> {
        self.db
            .product_categories()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::catalog::ensure_product_dictionaries_product_not_found)
    }

    // 按 ID 加载未删除品牌。品牌不存在时返回 `NotFound`。
    //
    // 沿用调用方的执行器，不另开事务。
    pub(super) async fn load_brand(&self, id: &str, executor: &mut dyn Executor) -> Result<ProductBrand> {
        self.db
            .product_brands()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::catalog::catalog_product_not_found)
    }

    // 按 ID 加载未删除计量单位。单位不存在时返回 `NotFound`。
    //
    // 沿用调用方的执行器，不另开事务。
    pub(super) async fn load_unit(&self, id: &str, executor: &mut dyn Executor) -> Result<UnitOfMeasure> {
        self.db
            .unit_of_measures()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::catalog::unit_not_found)
    }

    // 按 ID 加载未删除商品。商品不存在时返回 `NotFound`。
    //
    // 沿用调用方的执行器，不另开事务。
    pub(super) async fn load_product(&self, id: &str, executor: &mut dyn Executor) -> Result<Product> {
        self.db
            .products()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::error::messages::catalog::product_sku_revisions_product_not_found)
    }

    // 校验品牌存在、每个基础单位存在且启用（不要求分类已落库，供卡券类目原子创建复用——此时分类可能是本次事务内才新建的草稿）。
    //
    // 合法时返回 `Ok(())`。品牌/单位不存在或单位已停用时返回错误。
    pub(super) async fn ensure_brand_and_unit_ok<'a>(
        &self,
        brand_id: &ProductBrandId,
        base_unit_ids: impl Iterator<Item = &'a UnitOfMeasureId>,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.load_brand(brand_id.as_ref(), executor).await?;
        for unit_id in base_unit_ids {
            let unit = self.load_unit(unit_id.as_ref(), executor).await?;
            if !unit.is_active() {
                return Err(crate::error::messages::catalog::unit_blocked());
            }
        }
        Ok(())
    }
}

// 校验期望版本与当前版本一致（乐观锁语义）。
//
// 一致时返回 `Ok(())`。不一致时返回 `ConflictError`（HTTP 409）。
pub(super) fn ensure_version(current: u64, expected: u64) -> Result<()> {
    if current != expected {
        return Err(crate::error::messages::catalog::update_revision_conflict());
    }
    Ok(())
}
