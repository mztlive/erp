//! 发票与两方向分配、子账之间的真实关联。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};

use crate::repository::{PayableExt, ReceivableExt};

/// 沿销项发票分配读取应收子账来源身份。
pub fn receivable_stages() -> Vec<Document> {
    account_stages(Database::RECEIVABLE_ACCOUNTS, "$receivable_account_id")
}

/// 沿进项发票分配读取应付子账来源身份。
pub fn payable_stages() -> Vec<Document> {
    account_stages(Database::PAYABLE_ACCOUNTS, "$payable_account_id")
}

fn account_stages(collection: &str, reference: &str) -> Vec<Document> {
    vec![
        doc! { "$lookup": { "from": collection, "let": { "account_id": reference },
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "$expr": { "$eq": ["$id", "$$account_id"] } } },
            { "$project": { "_id": 0, "id": 1, "sales_order_id": 1,
                "source_type": 1, "source_document_id": 1 } },
        ], "as": "_account" } },
        doc! { "$set": { "_account": { "$arrayElemAt": ["$_account", 0] } } },
    ]
}

/// 将销售来源投影限定于当前发票的有效销项分配。
pub fn sales_allocation_lookup(stages: Vec<Document>) -> Document {
    allocation_lookup(Database::SALES_INVOICE_ALLOCATIONS, stages, "_sales")
}

/// 将采购与结算来源投影限定于当前发票的有效进项分配。
pub fn purchase_allocation_lookup(stages: Vec<Document>) -> Document {
    allocation_lookup(Database::PURCHASE_INVOICE_ALLOCATIONS, stages, "_purchase")
}

fn allocation_lookup(collection: &str, stages: Vec<Document>, output: &str) -> Document {
    let mut pipeline = vec![doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
    "$expr": { "$eq": ["$invoice_id", "$$invoice_id"] } } }];
    pipeline.extend(stages);
    doc! { "$lookup": { "from": collection, "let": { "invoice_id": "$id" },
    "pipeline": pipeline, "as": output } }
}

/// 财务域内的真实销项分配与应收子账来源。缺失的子账保留为空。
pub async fn sales_links(
    db: &mongodb::Database,
    invoice_ids: &[String],
    executor: &mut dyn persistence_core::Executor,
) -> persistence_core::Result<Vec<(crate::entity::receivable::SalesInvoiceAllocation, Option<String>)>> {
    use erp_core::ids::InvoiceId;

    use crate::repository::ReceivableExt;
    use crate::repository::prelude::*;
    let keys = invoice_ids.iter().cloned().map(InvoiceId::new).collect::<Vec<_>>();
    let allocations = db.sales_invoice_allocations().find_allocations_by_invoices(&keys, executor).await?;
    let keys = allocations.iter().map(|row| row.receivable_account_id.to_string()).collect::<Vec<_>>();
    let accounts = db
        .receivable_accounts()
        .find_accounts_by_ids(&keys, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, row.sales_order_id.to_string()))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(allocations
        .into_iter()
        .map(|row| {
            let source = accounts.get(row.receivable_account_id.as_ref()).cloned();
            (row, source)
        })
        .collect())
}

/// 财务域内的真实进项分配与应付子账来源。保留采购和供应商结算的区别。
pub async fn purchase_links(
    db: &mongodb::Database,
    invoice_ids: &[String],
    executor: &mut dyn persistence_core::Executor,
) -> persistence_core::Result<
    Vec<(
        crate::entity::payable::PurchaseInvoiceAllocation,
        Option<(crate::entity::payable::PayableSourceType, String)>,
    )>,
> {
    use erp_core::ids::InvoiceId;

    use crate::repository::PayableExt;
    use crate::repository::prelude::*;
    let keys = invoice_ids.iter().cloned().map(InvoiceId::new).collect::<Vec<_>>();
    let allocations = db.purchase_invoice_allocations().find_allocations_by_invoices(&keys, executor).await?;
    let keys = allocations.iter().map(|row| row.payable_account_id.clone()).collect::<Vec<_>>();
    let accounts = db
        .payable_accounts()
        .find_accounts_by_ids(&keys, executor)
        .await?
        .into_iter()
        .map(|row| (row.base.id, (row.source_type, row.source_document_id)))
        .collect::<std::collections::HashMap<_, _>>();
    Ok(allocations
        .into_iter()
        .map(|row| {
            let source = accounts.get(row.payable_account_id.as_ref()).cloned();
            (row, source)
        })
        .collect())
}
