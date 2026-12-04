//! 读取售后单上已经确认的原采购单标识。

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::PurchaseOrderId;
use mongodb::Database;
use mongodb::bson::{Bson, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, mongo_ops};
use serde::Deserialize;

use crate::Result;
use crate::error::messages::sales_return;
use crate::repository::ReturnsExt;

#[derive(Deserialize)]
struct CaseProcurementSource {
    #[serde(default = "unclassified_procurement_source")]
    source_purchase_order_id: Bson,
}

fn unclassified_procurement_source() -> Bson {
    Bson::Undefined
}

/// 读取当前售后单已确认的原采购单，保留历史未确认和已确认无采购来源的区别。
pub async fn source_purchase_order_id(
    db: &Database,
    case_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<PurchaseOrderId>> {
    if case_id.trim().is_empty() {
        return Err(sales_return::return_case_id_missing());
    }
    let collection = db.sales_return_cases().collection().clone_with_type::<CaseProcurementSource>();
    let rows = mongo_ops::find_many(
        &collection,
        doc! { "id": case_id, "deleted_at": NOT_DELETED_TIMESTAMP_BSON },
        FindOptions::builder().projection(doc! { "_id": 0, "source_purchase_order_id": 1 }).limit(1).build(),
        executor,
    )
    .await?;
    case_purchase_order_id(rows.into_iter().next())
}

fn case_purchase_order_id(row: Option<CaseProcurementSource>) -> Result<Option<PurchaseOrderId>> {
    let row = row.ok_or_else(sales_return::return_case_for_original_buyer_not_found)?;
    match row.source_purchase_order_id {
        Bson::Null => Ok(None),
        Bson::Undefined => Err(sales_return::return_procurement_source_unconfirmed()),
        Bson::String(id) if !id.is_empty() && id.trim() == id => Ok(Some(PurchaseOrderId::new(id))),
        _ => Err(sales_return::return_source_purchase_id_invalid()),
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{deserialize_from_slice, serialize_to_vec};

    use super::*;
    use crate::Error;

    #[test]
    fn only_explicitly_confirmed_no_procurement_source_can_skip() {
        let decode = |document: mongodb::bson::Document| {
            deserialize_from_slice::<CaseProcurementSource>(&serialize_to_vec(&document).unwrap()).unwrap()
        };
        assert!(matches!(case_purchase_order_id(Some(decode(doc! {}))), Err(Error::ConflictError(_))));
        let own_stock = decode(doc! { "source_purchase_order_id": Bson::Null });
        assert_eq!(case_purchase_order_id(Some(own_stock)).unwrap(), None);
        assert_eq!(
            case_purchase_order_id(Some(decode(doc! { "source_purchase_order_id": "po-1" }))).unwrap(),
            Some(PurchaseOrderId::new("po-1"))
        );
        for malformed in [Bson::from(""), Bson::from("  "), Bson::from(" po-1 "), Bson::from(1)] {
            assert!(matches!(
                case_purchase_order_id(Some(decode(doc! { "source_purchase_order_id": malformed }))),
                Err(Error::ValidationError(_))
            ));
        }
        assert!(matches!(case_purchase_order_id(None), Err(Error::NotFound(_))));
    }
}
