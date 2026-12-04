//! 在已授权执行器中收集当前修订、覆盖数量及采购引用的历史销售行。
use erp_catalog::repository::catalog::sku_product_units::sku_product_units;
use erp_catalog::{Product, Sku};
use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
use erp_inventory::{InventoryExt, StockReservation};
use erp_procurement::entity::facts::{
    CurrentRevisionFact, ExistingStockReservationFact, FactIdentity, ProductFact, SalesContractSnapshotFact,
    SalesCustomerSnapshotFact, SalesGoodsLineFact, SalesLineType, SalesRevisionFact, SalesRevisionLineFact,
    SkuFact,
};
use erp_procurement::entity::purchase_order::{
    HistoricalSalesLineFact, ProcurementCoverageFacts, PurchaseDeliveryAllocation,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::service::purchase_order::return_quantities::{PostedReturnLine, by_current_line};
use erp_returns::repository::purchase_return_quantities::load_confirmed_purchase_return_lines;
use erp_returns::service::sales_return_quantities::load_for_sales_order;
use erp_sales::entity::sales_order::{
    LineType, SalesOrderGoodsServiceLineRevision, SalesOrderRevision, SalesOrderRevisionLine,
};
use erp_sales::repository::sales_order::sourcing::{historical_goods, sourcing_revision};
use erp_sales::service::sales_order::revision_decreases::revision_line_decreases;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

pub(super) async fn load_procurement_coverage_facts(
    db: &Database,
    revision_id: &SalesOrderRevisionId,
    order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<ProcurementCoverageFacts> {
    let Some(targets) = sourcing_revision(db, revision_id, executor).await? else {
        return Ok(ProcurementCoverageFacts::default());
    };
    let catalog = sku_product_units(db, &targets.sku_ids(), executor).await?;
    let sources = db.purchase_order().coverage_sources(order_id, executor).await?;
    let (mut returned, claims) = load_for_sales_order(db, order_id, executor).await?;
    let decreases =
        revision_line_decreases(db, order_id, &claims.keys().cloned().collect::<Vec<_>>(), executor).await?;
    returned.deduct_revision_decreases(claims, &decreases)?;
    let posted = load_confirmed_purchase_return_lines(db, &sources.revisioned_order_ids(), executor)
        .await?
        .into_iter()
        .map(|row| PostedReturnLine {
            purchase_order_id: row.purchase_order_id,
            revision_line_id: row.revision_line_id,
            quantity: row.quantity,
            warehouse_outbound: row.warehouse_outbound,
        })
        .collect::<Vec<_>>();
    let purchase_returned =
        by_current_line(db, &sources.purchase_orders, &sources.purchase_revision_lines, &posted, executor)
            .await?
            .total;
    let reservations = db
        .inventory()
        .existing_stock_reservations_for_sales_lines(&targets.goods_line_ids(), executor)
        .await?;
    let (revisions, maintained_sales_revisions) =
        db.purchase_order().historical_sales_revisions(order_id, &sources.purchase_orders, executor).await?;
    let historical_sales_lines = historical_goods(db, revision_id.as_ref(), revisions, executor)
        .await?
        .into_iter()
        .map(|(line, goods)| {
            let id = line.base.id.clone();
            let sales_order_revision_id = line.sales_order_revision_id.to_string();
            (
                id,
                HistoricalSalesLineFact {
                    sales_order_revision_id,
                    revision_line: sales_line_fact(line),
                    goods_line: sales_goods_fact(goods),
                },
            )
        })
        .collect();
    Ok(ProcurementCoverageFacts {
        quantity_scales: catalog.quantity_scales,
        revision: Some(sales_revision_fact(targets.revision)),
        revision_lines: targets.lines.into_iter().map(sales_line_fact).collect(),
        goods_lines: targets.goods.into_iter().map(sales_goods_fact).collect(),
        skus: catalog.skus.into_iter().map(|(id, value)| (id, sku_fact(value))).collect(),
        products: catalog.products.into_iter().map(|(id, value)| (id, product_fact(value))).collect(),
        reservations: reservations.into_iter().map(reservation_fact).collect(),
        sales_returned: returned.confirmed_by_sales_line,
        historical_sales_lines,
        maintained_sales_revisions,
        purchase_returned,
        ..sources.into_facts()
    })
}

fn sales_revision_fact(value: SalesOrderRevision) -> SalesRevisionFact {
    SalesRevisionFact {
        base: FactIdentity { id: value.base.id },
        customer_snapshot: SalesCustomerSnapshotFact { customer_name: value.customer_snapshot.customer_name },
        contract_snapshot: value
            .contract_snapshot
            .map(|snapshot| SalesContractSnapshotFact { contract_no: snapshot.contract_no }),
    }
}
fn sales_line_fact(value: SalesOrderRevisionLine) -> SalesRevisionLineFact {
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
fn sales_goods_fact(value: SalesOrderGoodsServiceLineRevision) -> SalesGoodsLineFact {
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
fn sku_fact(value: Sku) -> SkuFact {
    SkuFact { base: FactIdentity { id: value.base.id }, product_id: value.product_id }
}
fn product_fact(value: Product) -> ProductFact {
    ProductFact {
        base: FactIdentity { id: value.base.id },
        stable: CurrentRevisionFact { current_revision_id: value.stable.current_revision_id },
        product_kind: value.product_kind,
    }
}
fn reservation_fact(value: StockReservation) -> ExistingStockReservationFact {
    ExistingStockReservationFact {
        sales_order_line_id: value.sales_order_line_id,
        reserved_quantity: value.reserved_quantity,
        consumed_quantity: value.consumed_quantity,
    }
}
