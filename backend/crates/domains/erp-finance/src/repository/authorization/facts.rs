//! 财务授权根的有效状态、对象身份及各类真实来源。
use std::collections::BTreeSet;

use erp_identity::entity::authorization::{FactValue, ObjectFacts};
use erp_identity::{Permission, ResourceTargets, Result as IdentityResult};
use erp_permissions::internal;
use mongodb::Database;
use mongodb::bson::{Bson, Document, deserialize_from_document};
use persistence_core::Executor;

use crate::entity::receivable::{Invoice, InvoiceStatus};

pub struct FinancialSourceFacts {
    pub root: ObjectFacts,
    pub sales_ids: BTreeSet<String>,
    pub purchase_ids: BTreeSet<String>,
    pub settlement_ids: BTreeSet<String>,
}

/// 在财务域读取固定根及原始来源，校验已登记结果状态、关联完整性和版本。
pub async fn financial_source_facts(
    db: &Database,
    resource: &str,
    permission: &Permission,
    targets: &ResourceTargets,
    executor: &mut dyn Executor,
) -> IdentityResult<Vec<FinancialSourceFacts>> {
    let rows = super::authorization_rows(db, resource, targets, executor).await?;
    rows.into_iter()
        .map(|row| {
            invoice_result_state(permission, &row)?;
            if !matches!(row.get_bool("__funds_sources_valid"), Ok(true)) {
                return Err(crate::query_errors::actual_finance_source_refs_incomplete());
            }
            Ok(FinancialSourceFacts {
                root: root_facts(resource, &row)?,
                sales_ids: source_ids(&row, "__funds_sales_ids")?,
                purchase_ids: source_ids(&row, "__funds_purchase_ids")?,
                settlement_ids: source_ids(&row, "__funds_settlement_ids")?,
            })
        })
        .collect()
}
// 投影资金管理授权事实字段时，已登记回执的状态只取持久化实体，不以调用方事实或未知字符串推断。
fn invoice_result_state(permission: &Permission, row: &Document) -> IdentityResult<()> {
    if permission != &internal::INVOICE_POSTED_RESULT_READ {
        return Ok(());
    }
    let invoice: Invoice = deserialize_from_document(row.clone())
        .map_err(|_| crate::query_errors::invoice_registration_state_invalid())?;
    if !invoice.is_registered() && invoice.stable.status() != InvoiceStatus::RedInvoiced {
        return Err(crate::query_errors::invoice_result_state_forbidden());
    }
    Ok(())
}

fn root_facts(resource: &str, row: &Document) -> IdentityResult<ObjectFacts> {
    let id = row.get_str("id").map_err(|_| crate::query_errors::finance_root_identity_missing())?;
    let version = match row.get("version") {
        Some(Bson::Int64(v)) => v.to_string(),
        Some(Bson::Int32(v)) => v.to_string(),
        _ => return Err(crate::query_errors::finance_root_version_invalid()),
    };
    Ok(ObjectFacts {
        resource: resource.into(),
        id: id.into(),
        version,
        owner_id: FactValue::Known(row.get_str("created_by").ok().map(str::to_owned)),
        ..Default::default()
    })
}
fn source_ids(row: &Document, field: &str) -> IdentityResult<BTreeSet<String>> {
    row.get_array(field)
        .map_err(|_| crate::query_errors::finance_sources_not_loaded())?
        .iter()
        .map(|value| {
            value
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or_else(crate::query_errors::finance_source_identity_invalid)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{InvoiceId, PartyId};
    use erp_identity::Error as IdentityError;
    use erp_permissions::receivable;
    use mongodb::bson::{doc, serialize_to_document};

    use super::*;
    use crate::entity::receivable::{InvoiceData, InvoiceDirection, InvoiceKind};
    #[test]
    fn posted_invoice_result_requires_real_registered_state() {
        let mut invoice = Invoice::new(
            InvoiceId::new("invoice"),
            InvoiceData {
                invoice_direction: InvoiceDirection::Sales,
                invoice_kind: InvoiceKind::Blue,
                party_id: PartyId::new("customer-party"),
                invoice_code: None,
                invoice_no: "INV-1".into(),
                invoice_date: BusinessDate::from_ymd(2026, 11, 13).unwrap(),
                gross_amount: "10.00".parse().unwrap(),
                net_amount: "8.00".parse().unwrap(),
                tax_amount: "2.00".parse().unwrap(),
                rounding_adjustment_amount: "0.00".parse().unwrap(),
                rounding_reason: None,
                original_invoice_id: None,
            },
            "issuer",
        )
        .unwrap();
        let permission = &internal::INVOICE_POSTED_RESULT_READ;
        let draft = serialize_to_document(&invoice).unwrap();
        assert!(matches!(invoice_result_state(permission, &draft), Err(IdentityError::Forbidden(_))));
        invoice_result_state(&receivable::INVOICE_DETAIL, &draft).unwrap();

        invoice.mark_registered("issuer").unwrap();
        invoice_result_state(permission, &serialize_to_document(&invoice).unwrap()).unwrap();

        invoice.mark_red_invoiced("issuer").unwrap();
        let red = serialize_to_document(&invoice).unwrap();
        invoice_result_state(permission, &red).unwrap();

        for status in [Bson::String("unknown".into()), Bson::Null] {
            let mut invalid = red.clone();
            invalid.insert("status", status);
            assert!(matches!(
                invoice_result_state(permission, &invalid),
                Err(IdentityError::ValidationError(_))
            ));
        }
    }

    #[test]
    fn financial_root_uses_persisted_identity_version_and_creator() {
        let facts = root_facts(
            "customer_receipt",
            &doc! { "id": "receipt", "version": 7_i64, "created_by": "clerk" },
        )
        .unwrap();
        assert_eq!(facts.resource, "customer_receipt");
        assert_eq!(facts.id, "receipt");
        assert_eq!(facts.version, "7");
        assert_eq!(facts.owner_id, FactValue::Known(Some("clerk".into())));

        assert!(root_facts("customer_receipt", &doc! { "id": "receipt" }).is_err());
        assert!(root_facts("customer_receipt", &doc! { "version": 1 }).is_err());
    }

    #[test]
    fn known_empty_sources_remain_distinct_from_missing_or_invalid_references() {
        assert!(source_ids(&doc! { "ids": [] }, "ids").unwrap().is_empty());
        assert_eq!(
            source_ids(&doc! { "ids": ["b", "a", "b"] }, "ids").unwrap(),
            ["a".into(), "b".into()].into()
        );
        for row in [doc! {}, doc! { "ids": null }, doc! { "ids": [null] }, doc! { "ids": [""] }] {
            assert!(source_ids(&row, "ids").is_err());
        }
    }
}
