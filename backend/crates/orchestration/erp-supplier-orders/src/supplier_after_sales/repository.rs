//! `supplier_api_after_sales_linkages` 集合的持久化仓储。

use erp_core::ids::{PurchaseReturnOrderId, SalesReturnCaseId};
use mongodb::Database;
use mongodb::bson::{doc, serialize_to_document};
use mongodb::options::FindOptions;
use persistence_core::{Executor, mongo_ops};

use super::linkage::{API_AFTER_SALES_LINKAGES_COLLECTION, ApiAfterSalesLinkage};
use crate::{Error, Result};

pub(in crate::supplier_after_sales) async fn load_linkage(
    db: &Database,
    action_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<ApiAfterSalesLinkage>> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    Ok(mongo_ops::find_one(&collection, doc! { "id": action_id }, executor).await?)
}

pub(in crate::supplier_after_sales) async fn save_linkage(
    db: &Database,
    linkage: &ApiAfterSalesLinkage,
    executor: &mut dyn Executor,
) -> Result<()> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    let doc_value = serialize_to_document(linkage).map_err(|e| {
        Error::Internal(crate::errors::formatting::supplier_after_sales!(serialization_failed, e = e))
    })?;
    mongo_ops::update_one(
        &collection,
        doc! { "id": &linkage.id },
        doc! { "$set": doc_value },
        true,
        executor,
    )
    .await?;
    Ok(())
}

pub(in crate::supplier_after_sales) async fn find_linkages_by_purchase_return(
    db: &Database,
    purchase_return_order_id: &PurchaseReturnOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<ApiAfterSalesLinkage>> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    Ok(mongo_ops::find_many(
        &collection,
        doc! { "purchase_return_order_id": purchase_return_order_id.as_ref() },
        FindOptions::builder().sort(doc! { "id": 1 }).build(),
        executor,
    )
    .await?)
}

pub(in crate::supplier_after_sales) async fn find_linkages_by_sales_return(
    db: &Database,
    sales_return_case_id: &SalesReturnCaseId,
    executor: &mut dyn Executor,
) -> Result<Vec<ApiAfterSalesLinkage>> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    Ok(mongo_ops::find_many(
        &collection,
        doc! { "sales_return_case_id": sales_return_case_id.as_ref() },
        FindOptions::builder().sort(doc! { "id": 1 }).build(),
        executor,
    )
    .await?)
}
