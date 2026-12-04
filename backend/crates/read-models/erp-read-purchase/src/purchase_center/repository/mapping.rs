//! 提供方公开实体到采购消费事实的逐字段映射；不做筛选、默认值或资格判断。
use erp_catalog::{Product, ProductCategory, ProductRevision, Sku};
use erp_inventory::StockBalance;
use erp_procurement::entity::facts::{
    CurrentRevisionFact, FactIdentity, ProductCategoryFact, ProductFact, ProductRevisionFact,
    SalesOrderBasisFact, SkuFact, StockBalanceFact, VersionedFactIdentity,
};
use erp_sales::entity::sales_order::{CommercialStatus, SalesOrder};

/// 处理采购授权映射时，投影采购依据身份；销售状态资格和 guard CAS 仍由对应调用位置执行。
///
/// # 参数
/// * `order` - 销售单。
///
/// # 返回
/// 返回采购依据身份事实。
pub fn sales_order_basis_fact(order: &SalesOrder) -> SalesOrderBasisFact {
    SalesOrderBasisFact {
        base: FactIdentity { id: order.base.id.clone() },
        is_effective: order.commercial_status == CommercialStatus::Effective,
        order_no: order.order_no.clone(),
        procurement_guard_version: order.procurement_guard_version,
    }
}
// 处理采购授权映射时，SKU缺失由稀疏映射保留，现存值只保留商品引用。
//
// 调用参数：
// * `value` - 现存 SKU。
//
// 返回 SKU 身份及其商品引用。
pub(crate) fn sku_fact(value: Sku) -> SkuFact {
    SkuFact { base: FactIdentity { id: value.base.id }, product_id: value.product_id }
}
// 组装采购授权映射时，保留商品当前修订缺失与稳定类型。
//
// 调用参数：
// * `value` - 商品。
//
// 返回商品身份、当前修订指针和商品种类。
pub(crate) fn product_fact(value: Product) -> ProductFact {
    ProductFact {
        base: FactIdentity { id: value.base.id },
        stable: CurrentRevisionFact { current_revision_id: value.stable.current_revision_id },
        product_kind: value.product_kind,
    }
}
// 处理采购授权映射的版本事实时，投影商品当前修订的分类身份。
//
// 调用参数：
// * `value` - 商品修订。
pub(crate) fn product_revision_fact(value: ProductRevision) -> ProductRevisionFact {
    ProductRevisionFact { category_id: value.category_id }
}
// 组装采购授权映射时，保留分类父级 None 与具体身份，环和完整性由采购规则判断。
//
// 调用参数：
// * `value` - 商品分类。
//
// 返回分类事实；`parent_category_id` 无父级时为 `None`。
pub(crate) fn category_fact(value: ProductCategory) -> ProductCategoryFact {
    ProductCategoryFact { parent_category_id: value.parent_category_id }
}
/// 计算采购授权映射金额时，保留余额版本与数量供原创建依据指纹和上限规则消费。
///
/// # 参数
/// * `value` - 库存余额。
///
/// # 返回
/// 返回余额版本、仓库、SKU 和可用数量。
pub fn stock_balance_fact(value: StockBalance) -> StockBalanceFact {
    StockBalanceFact {
        base: VersionedFactIdentity { id: value.base.id, version: value.base.version },
        warehouse_id: value.warehouse_id,
        sku_id: value.sku_id,
        available_quantity: value.available_quantity,
    }
}
#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_core::common::time::Instant;
    use erp_core::ids::SupplierOfferingId;
    use erp_procurement::entity::facts::AvailabilityStatus;
    use erp_supply::entity::supplier_offering::{
        AvailabilityStatus as SupplyAvailabilityStatus, SupplierOfferingAvailability,
    };

    use super::*;
    use crate::purchase_center::repository::availability_fact;

    #[test]
    fn availability_preserves_unknown_limits_tokens_and_unavailable_statuses() {
        for (status, expected) in [
            (SupplyAvailabilityStatus::Available, AvailabilityStatus::Available),
            (SupplyAvailabilityStatus::Unavailable, AvailabilityStatus::Unavailable),
            (SupplyAvailabilityStatus::Stopped, AvailabilityStatus::Unavailable),
            (SupplyAvailabilityStatus::Stale, AvailabilityStatus::Unavailable),
        ] {
            for (quantity, token) in [(None, None), (Some("2.125".parse().unwrap()), Some("v2".into()))] {
                let mut base = BaseModel::fake();
                base.id = "availability".into();
                base.version = 7;
                let fact = availability_fact(SupplierOfferingAvailability {
                    base,
                    supplier_offering_id: SupplierOfferingId::new("offering"),
                    availability_status: status,
                    available_quantity: quantity,
                    source_updated_at: Some(Instant::from_unix_secs(1)),
                    received_at: Instant::from_unix_secs(2),
                    verified_at: None,
                    valid_until: None,
                    source_revision_token: token.clone(),
                    updated_by: "operator".into(),
                });
                assert_eq!(fact.base.id, "availability");
                assert_eq!(fact.base.version, 7);
                assert_eq!(fact.supplier_offering_id.as_ref(), "offering");
                assert_eq!(fact.availability_status, expected);
                assert_eq!(fact.available_quantity, quantity);
                assert_eq!(fact.source_revision_token, token);
            }
        }
    }
}
