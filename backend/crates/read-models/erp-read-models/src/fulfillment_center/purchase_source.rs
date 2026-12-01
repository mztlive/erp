//! 批量读取履约行的唯一原采购来源，供客户验收投影和售后写入复用。

use std::collections::HashMap;

use erp_core::ids::{PurchaseLineSalesAllocationId, PurchaseOrderId, SalesOrderLineId, StockReservationId};
use erp_fulfillment::entity::fulfillment::{Delivery, DeliveryLine, DeliveryType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use erp_inventory::entity::inventory::{StockReservation, StockReservationSourceType};
use erp_inventory::repository::InventoryExt;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::purchase_center::repository::supplier_names::current_legal_names_by_account_ids;
use crate::support::dedup_ordered;
use crate::{Error, Result};

/// 来自已读取履约实体的采购来源引用。
pub enum FulfillmentPurchaseSource {
    PurchaseOrder(PurchaseOrderId),
    Delivery(DeliveryPurchaseSource),
}

/// 发货行和发货单用于采购溯源的持久化引用。
pub struct DeliveryPurchaseSource {
    fact_id: String,
    sales_order_line_id: SalesOrderLineId,
    delivery_type: DeliveryType,
    purchase_order_id: Option<PurchaseOrderId>,
    allocation_id: Option<PurchaseLineSalesAllocationId>,
    reservation_id: Option<StockReservationId>,
}

impl FulfillmentPurchaseSource {
    /// 从已匹配的发货行与发货单提取采购溯源引用。
    pub fn delivery(delivery: &Delivery, line: &DeliveryLine) -> Self {
        Self::Delivery(DeliveryPurchaseSource {
            fact_id: line.base.id.clone(),
            sales_order_line_id: line.sales_order_line_id.clone(),
            delivery_type: delivery.delivery_type,
            purchase_order_id: delivery.purchase_order_id.clone(),
            allocation_id: line.purchase_line_sales_allocation_id.clone(),
            reservation_id: line.stock_reservation_id.clone(),
        })
    }
}

/// 解析后的行级来源与有效采购单。行级来源顺序与输入一致。
pub struct ResolvedPurchaseSources {
    pub line_sources: Vec<Result<Option<PurchaseOrderId>>>,
    pub orders: HashMap<String, PurchaseOrder>,
}

/// 批量复算原采购来源。行级溯源错误与库存无采购来源分别返回，写入方须拒绝任何溯源错误。
pub async fn resolve_lines_purchase_sources(
    db: &Database,
    facts: &[FulfillmentPurchaseSource],
    executor: &mut dyn Executor,
) -> Result<ResolvedPurchaseSources> {
    let deliveries = facts.iter().filter_map(|fact| match fact {
        FulfillmentPurchaseSource::Delivery(delivery) => Some(delivery),
        FulfillmentPurchaseSource::PurchaseOrder(_) => None,
    });
    let reservation_ids = dedup_ordered(
        deliveries
            .filter(|line| line.delivery_type == DeliveryType::WarehouseShip)
            .filter_map(|line| line.reservation_id.as_ref())
            .map(ToString::to_string),
    );
    let reservations: HashMap<_, _> = db
        .stock_reservations()
        .list_active_by_ids(&reservation_ids, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id.clone(), row))
        .collect();

    let references: Vec<_> = facts.iter().map(|fact| purchase_reference(fact, &reservations)).collect();
    let allocation_orders = load_allocation_orders(db, &references, executor).await?;
    let receipt_orders = load_receipt_orders(db, &references, executor).await?;
    let mut line_sources: Vec<_> = references
        .into_iter()
        .map(|reference| {
            reference.and_then(|reference| reference.resolve(&allocation_orders, &receipt_orders))
        })
        .collect();
    let purchase_ids = dedup_ordered(line_sources.iter().filter_map(|source| match source {
        Ok(Some(id)) => Some(id.to_string()),
        _ => None,
    }));
    let orders: HashMap<_, _> = db
        .purchase_orders()
        .list_active_by_ids(&purchase_ids, executor)
        .await?
        .into_iter()
        .map(|order| (order.base.id.clone(), order))
        .collect();
    for source in &mut line_sources {
        if let Ok(Some(id)) = source
            && !orders.contains_key(id.as_ref())
        {
            *source = Err(Error::BusinessLogicError(format!("来源采购单 {id} 不存在，请核对原履约记录")));
        }
    }
    Ok(ResolvedPurchaseSources { line_sources, orders })
}

fn purchase_reference<'a>(
    fact: &'a FulfillmentPurchaseSource,
    reservations: &'a HashMap<String, StockReservation>,
) -> Result<PurchaseReference<'a>> {
    let line = match fact {
        FulfillmentPurchaseSource::PurchaseOrder(id) => return Ok(PurchaseReference::Order(id)),
        FulfillmentPurchaseSource::Delivery(line) => line,
    };
    if line.delivery_type == DeliveryType::SupplierDirect {
        let order = line
            .purchase_order_id
            .as_ref()
            .ok_or_else(|| source_error(&line.fact_id, "直发单缺少原采购单"))?;
        return Ok(PurchaseReference::Direct(order, line.allocation_id.as_ref(), &line.fact_id));
    }

    let reservation = line
        .reservation_id
        .as_ref()
        .and_then(|id| reservations.get(id.as_ref()))
        .filter(|row| row.sales_order_line_id == line.sales_order_line_id)
        .ok_or_else(|| source_error(&line.fact_id, "仓发行缺少有效库存预占"))?;
    match reservation.source_type {
        StockReservationSourceType::ExistingStock => Ok(PurchaseReference::ExistingStock),
        StockReservationSourceType::PurchaseReceipt => {
            if let Some(id) = &reservation.purchase_line_sales_allocation_id {
                return Ok(PurchaseReference::Allocation(id.as_ref(), &line.fact_id));
            }
            let receipt_line = reservation
                .source_receipt_line_id
                .as_ref()
                .ok_or_else(|| source_error(&line.fact_id, "采购入库预占缺少采购分配及来源入库行"))?;
            Ok(PurchaseReference::ReceiptLine(receipt_line.as_ref(), &line.fact_id))
        },
    }
}

enum PurchaseReference<'a> {
    ExistingStock,
    Order(&'a PurchaseOrderId),
    Direct(&'a PurchaseOrderId, Option<&'a PurchaseLineSalesAllocationId>, &'a str),
    Allocation(&'a str, &'a str),
    ReceiptLine(&'a str, &'a str),
}

impl<'a> PurchaseReference<'a> {
    fn allocation_id(&self) -> Option<&str> {
        match self {
            Self::Direct(_, Some(id), _) => Some(id.as_ref()),
            Self::Allocation(id, _) => Some(id),
            _ => None,
        }
    }

    fn resolve(
        self,
        allocation_orders: &HashMap<String, PurchaseOrderId>,
        receipt_orders: &HashMap<String, PurchaseOrderId>,
    ) -> Result<Option<PurchaseOrderId>> {
        let order = match self {
            Self::ExistingStock => return Ok(None),
            Self::Order(order) | Self::Direct(order, None, _) => order,
            Self::Direct(order, Some(allocation), fact_id) => {
                if allocation_orders.get(allocation.as_ref()) != Some(order) {
                    return Err(source_error(fact_id, "直发单与采购分配的原采购单不一致或采购分配无效"));
                }
                order
            },
            Self::Allocation(id, fact_id) => allocation_orders
                .get(id)
                .ok_or_else(|| source_error(fact_id, "库存预占的采购分配无法追溯原采购单"))?,
            Self::ReceiptLine(id, fact_id) => receipt_orders
                .get(id)
                .ok_or_else(|| source_error(fact_id, "库存预占的入库行无法追溯原采购单"))?,
        };
        Ok(Some(order.clone()))
    }
}

async fn load_allocation_orders(
    db: &Database,
    references: &[Result<PurchaseReference<'_>>],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, PurchaseOrderId>> {
    let ids = dedup_ordered(
        references
            .iter()
            .filter_map(|reference| reference.as_ref().ok().and_then(PurchaseReference::allocation_id))
            .map(str::to_owned),
    );
    let allocations = db.purchase_line_sales_allocations().list_active_by_ids(&ids, executor).await?;
    let line_ids =
        dedup_ordered(allocations.iter().map(|row| row.purchase_order_revision_line_id.to_string()));
    let lines = db.purchase_order_revision_lines().list_active_by_ids(&line_ids, executor).await?;
    let revision_ids = dedup_ordered(lines.iter().map(|row| row.purchase_order_revision_id.to_string()));
    let revisions: HashMap<_, _> = db
        .purchase_order_revisions()
        .list_active_by_ids(&revision_ids, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, row.purchase_order_id))
        .collect();
    let line_orders: HashMap<_, _> = lines
        .into_iter()
        .filter_map(|line| {
            revisions.get(line.purchase_order_revision_id.as_ref()).map(|order| (line.base.id, order))
        })
        .collect();
    Ok(allocations
        .into_iter()
        .filter_map(|row| {
            line_orders
                .get(row.purchase_order_revision_line_id.as_ref())
                .map(|order| (row.base.id, (*order).clone()))
        })
        .collect())
}

async fn load_receipt_orders(
    db: &Database,
    references: &[Result<PurchaseReference<'_>>],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, PurchaseOrderId>> {
    let ids = dedup_ordered(references.iter().filter_map(|reference| match reference {
        Ok(PurchaseReference::ReceiptLine(id, _)) => Some((*id).to_owned()),
        _ => None,
    }));
    let lines = db.purchase_receipt_lines().list_active_by_ids(&ids, executor).await?;
    let receipt_ids = dedup_ordered(lines.iter().map(|row| row.purchase_receipt_id.to_string()));
    let receipts: HashMap<_, _> = db
        .purchase_receipts()
        .list_active_by_ids(&receipt_ids, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, row.purchase_order_id))
        .collect();
    Ok(lines
        .into_iter()
        .filter_map(|line| {
            receipts.get(line.purchase_receipt_id.as_ref()).cloned().map(|order| (line.base.id, order))
        })
        .collect())
}

fn source_error(fact_id: &str, reason: &str) -> Error {
    Error::BusinessLogicError(format!("履约批次 {fact_id} 的采购来源无法确认：{reason}"))
}

pub(crate) struct PurchaseSourceSummary {
    pub purchase_order_no: String,
    pub supplier_name: Option<String>,
    pub owner_user_id: Option<String>,
    pub owner_name: Option<String>,
}

// 仅补齐已授权业务视图中引用的采购单摘要。
pub(crate) async fn load_purchase_source_summaries(
    db: &Database,
    orders: HashMap<String, PurchaseOrder>,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, PurchaseSourceSummary>> {
    if orders.is_empty() {
        return Ok(HashMap::new());
    }
    let suppliers = dedup_ordered(orders.values().map(|order| order.supplier_id.clone()));
    let supplier_names = current_legal_names_by_account_ids(db, &suppliers, executor).await?;
    let owners = dedup_ordered(
        orders.values().filter_map(|order| order.owner_user_id.clone()).filter(|id| !id.trim().is_empty()),
    );
    let owner_names = db.accounts().names_by_ids(&owners, executor).await?;
    Ok(orders
        .into_iter()
        .map(|(id, order)| {
            let summary = PurchaseSourceSummary {
                purchase_order_no: order.purchase_no,
                supplier_name: supplier_names.get(order.supplier_id.as_ref()).cloned(),
                owner_name: order.owner_user_id.as_ref().and_then(|id| owner_names.get(id)).cloned(),
                owner_user_id: order.owner_user_id.filter(|id| !id.trim().is_empty()),
            };
            (id, summary)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_core::ids::{PurchaseReceiptLineId, SkuId, WarehouseId};
    use erp_inventory::entity::inventory::ReservationStatus;

    use super::*;

    #[test]
    fn warehouse_purchase_reservation_resolves_allocation_then_legacy_receipt() {
        let sales_line = SalesOrderLineId::new("sales-line");
        let fact = FulfillmentPurchaseSource::Delivery(DeliveryPurchaseSource {
            fact_id: "warehouse-line".into(),
            sales_order_line_id: sales_line.clone(),
            delivery_type: DeliveryType::WarehouseShip,
            purchase_order_id: None,
            allocation_id: None,
            reservation_id: Some(StockReservationId::new("reservation")),
        });
        let allocation_id = PurchaseLineSalesAllocationId::new("allocation");
        let receipt_line_id = PurchaseReceiptLineId::new("receipt-line");
        let mut reservations = HashMap::from([(
            "reservation".into(),
            StockReservation {
                base: BaseModel::new("reservation".into()),
                warehouse_id: WarehouseId::new("warehouse"),
                sku_id: SkuId::new("sku"),
                sales_order_line_id: sales_line,
                source_type: StockReservationSourceType::PurchaseReceipt,
                purchase_line_sales_allocation_id: Some(allocation_id),
                source_receipt_line_id: Some(receipt_line_id),
                source_allocation_id: None,
                reserved_quantity: "1".parse().unwrap(),
                consumed_quantity: "0".parse().unwrap(),
                released_quantity: "0".parse().unwrap(),
                status: ReservationStatus::Active,
            },
        )]);
        let allocated_po = PurchaseOrderId::new("allocated-po");
        let receipt_po = PurchaseOrderId::new("receipt-po");
        let allocations = HashMap::from([("allocation".into(), allocated_po.clone())]);
        let receipts = HashMap::from([("receipt-line".into(), receipt_po.clone())]);

        let reference = purchase_reference(&fact, &reservations).unwrap();
        assert_eq!(reference.resolve(&allocations, &receipts).unwrap(), Some(allocated_po));
        let reference = purchase_reference(&fact, &reservations).unwrap();
        assert!(matches!(reference.resolve(&HashMap::new(), &receipts), Err(Error::BusinessLogicError(_))));

        reservations.get_mut("reservation").unwrap().purchase_line_sales_allocation_id = None;
        let legacy = purchase_reference(&fact, &reservations).unwrap();
        assert_eq!(legacy.resolve(&allocations, &receipts).unwrap(), Some(receipt_po));

        let reservation = reservations.get_mut("reservation").unwrap();
        reservation.source_receipt_line_id = None;
        assert!(matches!(purchase_reference(&fact, &reservations), Err(Error::BusinessLogicError(_))));

        reservations.get_mut("reservation").unwrap().source_type = StockReservationSourceType::ExistingStock;
        let existing_stock = purchase_reference(&fact, &reservations).unwrap();
        assert_eq!(existing_stock.resolve(&allocations, &receipts).unwrap(), None);
        assert!(matches!(purchase_reference(&fact, &HashMap::new()), Err(Error::BusinessLogicError(_))));
    }

    #[test]
    fn direct_delivery_cross_checks_its_allocation_and_electronic_or_service_use_their_order() {
        let po = PurchaseOrderId::new("po");
        let allocation = PurchaseLineSalesAllocationId::new("allocation");
        let wrong_po = PurchaseOrderId::new("wrong");
        let empty = HashMap::new();
        let direct = || PurchaseReference::Direct(&po, Some(&allocation), "direct-line");
        assert_eq!(
            direct().resolve(&HashMap::from([("allocation".to_owned(), po.clone())]), &empty).unwrap(),
            Some(po.clone())
        );
        assert!(matches!(
            direct().resolve(&HashMap::from([("allocation".to_owned(), wrong_po)]), &empty),
            Err(Error::BusinessLogicError(_))
        ));
        assert!(matches!(direct().resolve(&empty, &empty), Err(Error::BusinessLogicError(_))));
        assert_eq!(PurchaseReference::Order(&po).resolve(&empty, &empty).unwrap(), Some(po));
    }
}
