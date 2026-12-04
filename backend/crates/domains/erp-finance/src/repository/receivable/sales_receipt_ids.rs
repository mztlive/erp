//! 从销售单追踪应收账户、应收分录和核销分配，仅投影回款 ID。
use std::collections::HashSet;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::SalesOrderId;
use mongodb::Database;
use mongodb::bson::doc;
use mongodb::options::FindOptions;
use persistence_core::{Executor, Result, mongo_ops};
use serde::Deserialize;

use super::{ReceivableAccountRepositoryExt, ReceivableExt, ReceivableRepository};
#[derive(Deserialize)]
struct EntryId {
    id: String,
}
#[derive(Deserialize)]
struct ReceiptIdRefRow {
    customer_receipt_id: String,
}
impl ReceivableRepository<'_> {
    /// 沿全部有效应收账户与分录读取发生过核销分配的回款 ID。
    pub async fn receipt_ids_for_sales_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<String>> {
        let accounts =
            self.db.receivable_accounts().find_accounts_by_sales_order_id(sales_order_id, executor).await?;
        let account_ids: Vec<String> = accounts.into_iter().map(|acc| acc.base.id).collect();
        let mut receipt_ids: Vec<String> = Vec::new();
        if !account_ids.is_empty() {
            let entry_rows: Vec<EntryId> = mongo_ops::find_many(
                &self.db.collection::<EntryId>(<Database as ReceivableExt>::RECEIVABLE_ENTRIES),
                doc! {
                    "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    "receivable_account_id": { "$in": &account_ids },
                },
                FindOptions::builder().projection(doc! { "_id": 0, "id": 1 }).build(),
                executor,
            )
            .await?;
            let entry_ids: Vec<String> = entry_rows.into_iter().map(|row| row.id).collect();
            if !entry_ids.is_empty() {
                let alloc_rows: Vec<ReceiptIdRefRow> = mongo_ops::find_many(
                    &self.db.collection::<ReceiptIdRefRow>(<Database as ReceivableExt>::RECEIPT_ALLOCATIONS),
                    doc! {
                        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                        "receivable_entry_id": { "$in": &entry_ids },
                    },
                    FindOptions::builder().projection(doc! { "_id": 0, "customer_receipt_id": 1 }).build(),
                    executor,
                )
                .await?;
                let unique: HashSet<String> =
                    alloc_rows.into_iter().map(|row| row.customer_receipt_id).collect();
                receipt_ids = unique.into_iter().collect();
            }
        }

        Ok(receipt_ids)
    }
}
