use std::collections::HashMap;

use erp_core::ids::SkuId;
use mongodb::Database;
use mongodb::bson::doc;
use persistence_core::{Executor, Result};

use crate::repository::prelude::*;
use crate::{CatalogExt, Product, Sku};

/// 商品行引用的 SKU、商品与基础单位数量精度。
pub struct SkuProductUnits {
    /// SKU 主键到 SKU。
    pub skus: HashMap<String, Sku>,
    /// 商品主键到商品。
    pub products: HashMap<String, Product>,
    /// SKU 主键到基础单位数量精度。
    pub quantity_scales: HashMap<String, u8>,
}

/// 批量读取 SKU、基础单位与商品，各一次查询。
///
/// 调用参数：
/// * `sku_ids` - 销售商品行引用的 SKU
///
/// 返回 SKU、商品与单位精度；缺失的 SKU、商品或单位不写入结果。
///
/// MongoDB 查询或反序列化失败时返回错误。
pub async fn sku_product_units(
    db: &Database,
    sku_ids: &[SkuId],
    executor: &mut dyn Executor,
) -> Result<SkuProductUnits> {
    let skus = db
        .skus()
        .find_by_ids(sku_ids, executor)
        .await?
        .into_iter()
        .map(|sku| (sku.base.id.clone(), sku))
        .collect::<HashMap<_, _>>();

    let unit_ids = skus.values().map(|sku| sku.base_unit_id.to_string()).collect::<Vec<_>>();
    let units = db
        .unit_of_measures()
        .find_many(
            doc! { "id": { "$in": unit_ids }, "deleted_at": entity_core::NOT_DELETED_TIMESTAMP_BSON },
            executor,
        )
        .await?;
    let unit_scales =
        units.into_iter().map(|unit| (unit.base.id, unit.quantity_scale)).collect::<HashMap<_, _>>();
    let quantity_scales = skus
        .iter()
        .filter_map(|(id, sku)| unit_scales.get(sku.base_unit_id.as_ref()).map(|scale| (id.clone(), *scale)))
        .collect();

    let product_ids = skus.values().map(|sku| sku.product_id.clone()).collect::<Vec<_>>();
    let products = db
        .products()
        .find_by_ids(&product_ids, executor)
        .await?
        .into_iter()
        .map(|product| (product.base.id.clone(), product))
        .collect::<HashMap<_, _>>();

    Ok(SkuProductUnits { skus, products, quantity_scales })
}
