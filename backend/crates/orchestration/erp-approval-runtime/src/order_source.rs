//! 工作项与审批沿所属领域的活动实体外键解析订单身份。
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::repository::PurchaseOrderExt;
use erp_returns::repository::ReturnsExt;
use erp_sales::repository::{SalesOrderExt, SalesReviewExt};
use erp_workflow::ports::{ObjectKind, OrderTaskSource};
use mongodb::Database;
use persistence_core::{Executor, Repository};

/// 沿当前主体的真实外键读取关联的订单身份，沿用调用方执行器。
pub async fn load(
    db: &Database,
    kind: ObjectKind,
    id: &str,
    executor: &mut dyn Executor,
) -> persistence_core::Result<Option<OrderTaskSource>> {
    Ok(match kind {
        ObjectKind::SalesOrder => db
            .sales_orders()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Sales(row.base.id.to_string())),
        ObjectKind::PurchaseOrder => db
            .purchase_orders()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Purchase(row.base.id.to_string())),
        ObjectKind::SalesChangeOrder => db
            .sales_change_orders()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Sales(row.sales_order_id.to_string())),
        ObjectKind::PurchaseChangeOrder => db
            .purchase_change_orders()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Purchase(row.purchase_order_id.to_string())),
        ObjectKind::SalesReturnCase => Repository::find_by_id(&db.sales_return_cases(), id, executor)
            .await?
            .map(|row| OrderTaskSource::Sales(row.sales_order_id.to_string())),
        ObjectKind::PurchaseReturnOrder => Repository::find_by_id(&db.purchase_return_orders(), id, executor)
            .await?
            .map(|row| OrderTaskSource::Purchase(row.purchase_order_id.to_string())),
        ObjectKind::Delivery => db
            .deliveries()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Sales(row.sales_order_id.to_string())),
        ObjectKind::PurchaseReceipt => db
            .purchase_receipts()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Purchase(row.purchase_order_id.to_string())),
        ObjectKind::ElectronicDelivery => db
            .electronic_deliveries()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Purchase(row.purchase_order_id.to_string())),
        ObjectKind::ServiceFulfillment => db
            .service_fulfillments()
            .find_by_id(id, executor)
            .await?
            .map(|row| OrderTaskSource::Purchase(row.purchase_order_id.to_string())),
        _ => None,
    })
}
