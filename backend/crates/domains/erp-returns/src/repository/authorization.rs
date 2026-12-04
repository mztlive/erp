//! 退款与冲正记录的实际授权来源。
use erp_identity::entity::authorization::{FactValue, ObjectFacts};
use erp_identity::{ResourceTargets, Result};
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::{Executor, aggregate};

use super::ReturnsExt;

/// 按服务端资源与精确身份读取原始事实，沿用调用方的执行器。
pub async fn movement_facts(
    db: &Database,
    resource: &str,
    targets: &ResourceTargets,
    executor: &mut dyn Executor,
) -> Result<Vec<MovementFacts>> {
    let collection = match resource {
        "receipt_reversal" => Database::RECEIPT_REVERSALS,
        "payment_reversal" => Database::PAYMENT_REVERSALS,
        "customer_refund" => Database::CUSTOMER_REFUNDS,
        "supplier_refund" => Database::SUPPLIER_REFUNDS,
        _ => return Err(erp_identity::Error::ValidationError("未知退款或冲正资源".into())),
    };
    let rows = aggregate::rows(
        &db.collection(collection),
        vec![doc! {"$match":{"id":{"$in":targets.ids().iter().collect::<Vec<_>>()},"deleted_at":0}}],
        executor,
    )
    .await?;
    rows.iter().map(|row| movement(resource, row)).collect()
}

pub struct MovementFacts {
    pub root: ObjectFacts,
    pub sources: Vec<MovementSource>,
}

pub enum MovementSource {
    Receipt(Option<String>),
    Payment(Option<String>),
    ReceivableEntry(Option<String>),
    PayableEntry(Option<String>),
}

fn movement(resource: &str, row: &Document) -> Result<MovementFacts> {
    let string_field = |field: &str| row.get_str(field).ok().map(str::to_owned);
    let required = |field: &str| {
        string_field(field)
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(crate::query_errors::reversal_original_funds_identity_invalid)
            .map(Some)
    };
    let sources = match resource {
        "receipt_reversal" => vec![MovementSource::Receipt(required("original_customer_receipt_id")?)],
        "payment_reversal" => vec![MovementSource::Payment(required("original_supplier_payment_id")?)],
        "customer_refund" => vec![
            MovementSource::Receipt(string_field("original_receipt_id")),
            MovementSource::ReceivableEntry(string_field("original_receivable_entry_id")),
        ],
        "supplier_refund" => vec![
            MovementSource::Payment(string_field("original_payment_id")),
            MovementSource::PayableEntry(string_field("original_payable_entry_id")),
        ],
        _ => return Err(crate::query_errors::funds_reversal_resource_unknown()),
    };
    let id = row.get_str("id").map_err(|_| crate::query_errors::finance_root_identity_missing())?;
    let version = match row.get("version") {
        Some(Bson::Int64(value)) => value.to_string(),
        Some(Bson::Int32(value)) => value.to_string(),
        _ => return Err(crate::query_errors::finance_root_version_invalid()),
    };
    let root = ObjectFacts {
        resource: resource.into(),
        id: id.into(),
        version,
        owner_id: FactValue::Known(string_field("handled_by")),
        ..Default::default()
    };
    Ok(MovementFacts { root, sources })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversal_facts_keep_real_identity_handler_and_exact_original_fund() {
        for (resource, field) in [
            ("receipt_reversal", "original_customer_receipt_id"),
            ("payment_reversal", "original_supplier_payment_id"),
        ] {
            let mut row = doc! {
                "id": "reversal", "version": 4_i64,
                "handled_by": "handler", "created_by": "different-creator",
                "original_receipt_id": "unrelated-receipt", "original_payment_id": "unrelated-payment"
            };
            row.insert(field, "original-fund");
            let facts = movement(resource, &row).unwrap();
            assert_eq!(facts.root.resource, resource);
            assert_eq!(facts.root.id, "reversal");
            assert_eq!(facts.root.version, "4");
            assert_eq!(facts.root.owner_id, FactValue::Known(Some("handler".into())));
            match (&facts.sources[..], resource) {
                ([MovementSource::Receipt(Some(id))], "receipt_reversal")
                | ([MovementSource::Payment(Some(id))], "payment_reversal") => {
                    assert_eq!(id, "original-fund")
                },
                _ => panic!("冲正必须只有一个对应的原款单"),
            }
            row.remove("handled_by");
            assert_eq!(movement(resource, &row).unwrap().root.owner_id, FactValue::Known(None));
            for invalid in [Bson::Null, Bson::String(String::new()), Bson::String("  ".into())] {
                row.insert(field, invalid);
                assert!(movement(resource, &row).is_err());
            }
            row.remove(field);
            assert!(movement(resource, &row).is_err());
        }
        assert!(movement("unknown", &doc! {}).is_err());
    }
}
