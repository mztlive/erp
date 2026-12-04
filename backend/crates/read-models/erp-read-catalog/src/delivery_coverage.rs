//! SKU 配送覆盖的只读事实和后台刷新计算。

use std::collections::HashMap;

use erp_catalog::repository::prelude::*;
use erp_catalog::{CatalogExt, ProductKind};
use erp_core::common::time::BusinessDate;
use erp_core::delivery_policy::DeliveryPolicy;
use erp_core::ids::SkuId;
use erp_supply::entity::supplier_offering::{SkuDeliveryCoverage, SkuDeliveryCoverageMemo, SkuDeliveryInput};
use erp_supply::repository::supplier_offering::active::ActiveOfferings;
use mongodb::Database;
use persistence_core::{Executor, Result};

/// 调用此入口时，为后台重算生成一批 SKU 配送覆盖记录。
///
/// # 参数
/// * `db` - 供给、商品与配送模板所在数据库。
/// * `sku_ids` - 当前待重算批次的公司 SKU。
/// * `today` - 有效期判定日。
/// * `computed_at` - 记录的计算时间（Unix 秒）。
/// * `memo` - 本轮重算的政策计算缓存。
/// * `executor` - 待重算批次读取及保存使用的原执行器。
///
/// # 返回
/// 返回可按原待重算标记序号保存的覆盖记录；不开放供给事实读取入口。
///
/// # 错误
/// 供给、模板或商品事实读取失败时返回错误。
pub async fn delivery_coverage_refresh_records(
    db: &Database,
    sku_ids: &[String],
    today: BusinessDate,
    computed_at: i64,
    memo: &mut SkuDeliveryCoverageMemo,
    executor: &mut dyn Executor,
) -> Result<Vec<SkuDeliveryCoverage>> {
    let inputs = sku_delivery_inputs(db, sku_ids, today, executor).await?;
    Ok(inputs
        .into_iter()
        .map(|input| {
            let coverage = memo.coverage(&input);
            input.into_record(coverage, computed_at)
        })
        .collect())
}

// 只为当前后台投影批次读取有效供给与商品配送限制。
async fn sku_delivery_inputs(
    db: &Database,
    sku_ids: &[String],
    today: BusinessDate,
    executor: &mut dyn Executor,
) -> Result<Vec<SkuDeliveryInput>> {
    let ids = sku_ids.iter().map(|id| SkuId::new(id.as_str())).collect::<Vec<_>>();
    let facts = ActiveOfferings::for_skus(db, &ids, executor).await?;
    let restricted = restricted_skus(db, &ids, executor).await?;

    let mut supplies = facts.effective_delivery(today);
    Ok(sku_ids
        .iter()
        .map(|sku_id| {
            let supply = supplies.remove(sku_id).unwrap_or_default();
            let mut policies: Vec<DeliveryPolicy> = Vec::new();
            for policy in supply.policies {
                if !policies.contains(&policy) {
                    policies.push(policy);
                }
            }
            SkuDeliveryInput {
                sku_id: sku_id.clone(),
                restricted: restricted.get(sku_id).copied().unwrap_or(true),
                policies,
                supplier_ids: supply.supplier_ids,
                next_change_date: supply.next_change_date,
            }
        })
        .collect())
}

// 处理 SKU 配送覆盖时，读取 SKU 是否为实物商品；虚拟商品、线下服务与卡券不受配送范围限制。
async fn restricted_skus(
    db: &Database,
    sku_ids: &[SkuId],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, bool>> {
    let skus = db.skus().find_by_ids(sku_ids, executor).await?;
    let product_ids = skus.iter().map(|sku| sku.product_id.clone()).collect::<Vec<_>>();
    let products = db.products().find_by_ids(&product_ids, executor).await?;
    let kinds = products
        .into_iter()
        .map(|product| (product.base.id.clone(), product.product_kind))
        .collect::<HashMap<_, _>>();

    Ok(skus
        .into_iter()
        .map(|sku| {
            let kind = kinds.get(&sku.product_id.to_string()).copied();
            (sku.base.id, kind.is_none_or(|kind| kind == ProductKind::Physical))
        })
        .collect())
}
