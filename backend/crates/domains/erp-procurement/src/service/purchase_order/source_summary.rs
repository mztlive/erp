use std::collections::HashMap;

use application_core::dedup_ordered;
use erp_identity::AccessControlExt;
use erp_identity::repository::prelude::*;
use mongodb::Database;
use persistence_core::{Executor, Result};

use crate::entity::purchase_order::PurchaseOrder;

/// 已授权采购单的编号、供应商与采购负责人。
pub struct PurchaseSourceSummary {
    pub purchase_order_no: String,
    pub supplier_name: Option<String>,
    pub owner_user_id: Option<String>,
    pub owner_name: Option<String>,
}

/// 在当前执行器内补齐采购负责人，供应商名称取自调用方提供的当前主体名称。
pub async fn load_purchase_source_summaries(
    db: &Database,
    orders: HashMap<String, PurchaseOrder>,
    supplier_names: &HashMap<String, String>,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, PurchaseSourceSummary>> {
    if orders.is_empty() {
        return Ok(HashMap::new());
    }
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
