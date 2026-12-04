use erp_catalog::{Product, Sku};
use erp_inventory::StockReservation;
use erp_procurement::entity::facts::{
    CurrentRevisionFact, ExistingStockReservationFact, FactIdentity, ProductFact, SalesContractSnapshotFact,
    SalesCustomerSnapshotFact, SalesGoodsLineFact, SalesLineType, SalesRevisionFact, SalesRevisionLineFact,
    SkuFact,
};
use erp_procurement::entity::purchase_order::PurchaseDeliveryAllocation;
use erp_sales::entity::sales_order::{
    LineType, SalesOrderGoodsServiceLineRevision, SalesOrderRevision, SalesOrderRevisionLine,
};

// 处理采购授权映射的版本事实时，保留选定销售修订的客户和可选合同快照。
//
// 调用参数：
// * `value` - 销售修订。
//
// 返回客户名称和可选合同号快照。
pub(super) fn sales_revision_fact(value: SalesOrderRevision) -> SalesRevisionFact {
    SalesRevisionFact {
        base: FactIdentity { id: value.base.id },
        customer_snapshot: SalesCustomerSnapshotFact { customer_name: value.customer_snapshot.customer_name },
        contract_snapshot: value
            .contract_snapshot
            .map(|snapshot| SalesContractSnapshotFact { contract_no: snapshot.contract_no }),
    }
}
// 组装采购授权映射时，保留公共销售行身份、类型与显示快照，缺子行仍由采购规则判定。
//
// 调用参数：
// * `value` - 销售版本公共行。
//
// 返回公共行身份、类型与显示快照。
pub(super) fn sales_line_fact(value: SalesOrderRevisionLine) -> SalesRevisionLineFact {
    SalesRevisionLineFact {
        base: FactIdentity { id: value.base.id },
        sales_order_line_id: value.sales_order_line_id,
        line_no: value.line_no,
        line_type: match value.line_type {
            LineType::GoodsService => SalesLineType::GoodsService,
            LineType::Voucher => SalesLineType::Voucher,
        },
        item_name_snapshot: value.item_name_snapshot,
        spec_snapshot: value.spec_snapshot,
        unit_snapshot: value.unit_snapshot,
    }
}
// 处理采购授权映射时，投影当前商品子行；数量和期限保留原值类型。
//
// 调用参数：
// * `value` - 实物服务子行修订。
//
// 返回 SKU、数量、单位和履约期限。
pub(super) fn sales_goods_fact(value: SalesOrderGoodsServiceLineRevision) -> SalesGoodsLineFact {
    SalesGoodsLineFact {
        revision_line_id: value.revision_line_id,
        sku_id: value.sku_id,
        sku_revision_id: value.sku_revision_id,
        quantity: value.quantity,
        base_unit_code: value.base_unit_code,
        fulfillment_due_at: value.fulfillment_due_at,
        delivery_allocations: value
            .delivery_allocations
            .into_iter()
            .map(|row| PurchaseDeliveryAllocation {
                recipient: row.recipient,
                phone: row.phone,
                region_code: row.region_code,
                region_name: row.region_name,
                address: row.address,
                quantity: row.quantity,
            })
            .collect(),
        assigned_delivery_allocations: Vec::new(),
    }
}
// 处理采购授权映射时，SKU缺失由稀疏映射保留，现存值只保留商品引用。
//
// 调用参数：
// * `value` - 现存 SKU。
//
// 返回 SKU 身份及其商品引用。
pub(super) fn sku_fact(value: Sku) -> SkuFact {
    SkuFact { base: FactIdentity { id: value.base.id }, product_id: value.product_id }
}
// 组装采购授权映射时，保留商品当前修订缺失与稳定类型。
//
// 调用参数：
// * `value` - 商品。
//
// 返回商品身份、当前修订指针和商品种类。
pub(super) fn product_fact(value: Product) -> ProductFact {
    ProductFact {
        base: FactIdentity { id: value.base.id },
        stable: CurrentRevisionFact { current_revision_id: value.stable.current_revision_id },
        product_kind: value.product_kind,
    }
}
// 处理采购授权映射时，提供方已筛选的现有库存预占事实不计 released 数量。
//
// 调用参数：
// * `value` - 现有库存预占。
//
// 返回销售行、预占数量和已消耗数量。
pub(super) fn reservation_fact(value: StockReservation) -> ExistingStockReservationFact {
    ExistingStockReservationFact {
        sales_order_line_id: value.sales_order_line_id,
        reserved_quantity: value.reserved_quantity,
        consumed_quantity: value.consumed_quantity,
    }
}
