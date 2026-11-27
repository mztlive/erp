use std::str::FromStr;

use erp_core::ids::{CustomerAccountId, PartyId, ReceivableAccountId, SalesOrderId, SalesOrderRevisionId};
use erp_core::money::Amount;
use mongodb::bson::{Bson, doc};
use persistence_core::{NoTransaction, QueryFilter};

use super::super::sort_doc;
use super::write::{AccountProgress, amount_bson, progress_pipeline};
use super::{ReceivableAccountFilter, ReceivableAccountInvoicingExt, ReceivableAccountRow};
use crate::entity::receivable::{
    AccountReviewStatus, ReceivableAccount, ReceivableAccountData, ReceivableAccountStatus,
};
use crate::repository::ReceivableExt;
use crate::repository::owned::ReceivableAccountRepository;

#[test]
fn legacy_documents_and_rows_default_missing_overage_totals() {
    let zero = Amount::zero();
    let total = "100.00".parse().unwrap();
    let account = ReceivableAccount::new(
        ReceivableAccountId::new("account-1"),
        ReceivableAccountData {
            sales_order_id: SalesOrderId::new("order-1"),
            account_seq: 1,
            customer_id: CustomerAccountId::new("customer-1"),
            counterparty_party_id: PartyId::new("party-1"),
            source_sales_order_revision_id: SalesOrderRevisionId::new("revision-1"),
            review_status: AccountReviewStatus::NotApplicable,
            reviewed_by: None,
            reviewed_at: None,
            review_evidence_reference: None,
            gross_total: total,
            settled_total: zero,
            invoiceable_total: total,
            invoiced_total: zero,
        },
        "actor",
    )
    .unwrap();
    let wire = bson::serialize_to_vec(&account).unwrap();
    let mut legacy: bson::Document = bson::deserialize_from_slice(&wire).unwrap();
    assert!(matches!(legacy.remove("over_settled_total"), Some(Bson::Decimal128(_))));
    assert!(matches!(legacy.remove("over_invoiced_total"), Some(Bson::Decimal128(_))));

    let restored: ReceivableAccount = bson::deserialize_from_document(legacy.clone()).unwrap();
    let row: ReceivableAccountRow = bson::deserialize_from_document(legacy).unwrap();
    assert_eq!(restored, account);
    assert_eq!((row.over_settled_total, row.over_invoiced_total), (zero, zero));
}

#[test]
fn account_filter_applies_optional_fields_and_deleted_filter() {
    let mut filter = ReceivableAccountFilter {
        customer_id: Some(CustomerAccountId::new("cust-1")),
        counterparty_party_id: Some(PartyId::new("party-1")),
        status: Some(ReceivableAccountStatus::Open),
        ..Default::default()
    };

    let document = filter.to_doc();
    assert_eq!(document.get_i64("deleted_at").unwrap(), 0);
    assert_eq!(document.get_str("customer_id").unwrap(), "cust-1");
    assert_eq!(document.get_str("counterparty_party_id").unwrap(), "party-1");
    assert_eq!(document.get_str("status").unwrap(), "open");

    filter.keyword = Some("XS.1".to_string());
    filter.keyword_sales_order_ids = vec![SalesOrderId::new("sales-1")];
    filter.keyword_party_ids = vec![PartyId::new("party-1")];
    let searched = filter.to_doc();
    let alternatives = searched.get_array("$or").unwrap();
    assert_eq!(alternatives.len(), 6);
    assert_eq!(alternatives[4], Bson::Document(doc! { "sales_order_id": { "$in": ["sales-1"] } }));
    assert_eq!(alternatives[5], Bson::Document(doc! { "counterparty_party_id": { "$in": ["party-1"] } }));
    assert_eq!(searched.get_str("customer_id").unwrap(), "cust-1");
    assert_eq!(searched.get_str("status").unwrap(), "open");
    assert_eq!(searched.get_i64("deleted_at").unwrap(), 0);
}

#[test]
fn sort_doc_maps_whitelisted_fields_and_falls_back() {
    assert_eq!(sort_doc(Some("amount"), true, &["amount", "received_at"]), doc! { "amount": 1, "id": 1 });
    assert_eq!(sort_doc(Some("$where"), false, &["amount"]), doc! { "created_at": -1, "id": -1 });
    assert_eq!(sort_doc(None, true, &[]), doc! { "created_at": 1, "id": 1 });
}

#[test]
fn apply_pipeline_guards_status_and_keeps_decimal_fidelity() {
    let amount = Amount::from_str("100.50").unwrap();
    let pipeline =
        progress_pipeline(AccountProgress::Settlement, &amount_bson(&amount).unwrap(), true, "admin-1");

    let set = pipeline[0].get_document("$set").unwrap();
    let add = set.get_document("settled_total").unwrap().get_array("$add").unwrap();
    assert_eq!(add[0], Bson::String("$settled_total".to_string()));
    assert!(matches!(add[1], Bson::Decimal128(_)));
    assert!(set.get_document("status").unwrap().get("$switch").is_some());
}

#[test]
fn revert_pipeline_reduces_progress_without_status_cond_misuse() {
    let amount = Amount::from_str("50.00").unwrap();
    let pipeline =
        progress_pipeline(AccountProgress::Invoicing, &amount_bson(&amount).unwrap(), false, "sys");

    let set = pipeline[0].get_document("$set").unwrap();
    assert!(set.contains_key("invoiced_total"));
    assert!(set.contains_key("open_invoiceable_total"));
    assert!(set.contains_key("over_invoiced_total"));
    assert!(!set.contains_key("status"), "开票进度不派生状态");
}

#[test]
fn revert_pipeline_derives_open_when_progress_reaches_zero() {
    let amount = Amount::from_str("1000.00").unwrap();
    let pipeline =
        progress_pipeline(AccountProgress::Settlement, &amount_bson(&amount).unwrap(), false, "sys");

    let set = pipeline[0].get_document("$set").unwrap();
    let status = set.get_document("status").unwrap().get_document("$switch").unwrap();
    let branches = status.get_array("branches").unwrap();
    let outcomes: Vec<_> =
        branches.iter().map(|branch| branch.as_document().unwrap().get_str("then").unwrap()).collect();
    assert_eq!(outcomes, ["over_settled", "settled", "open"]);
    assert_eq!(status.get_str("default").unwrap(), "partially_settled");
}

// 回归检查：空输入批量回退直接成功且不访问数据库。
#[tokio::test]
async fn revert_invoicings_many_empty_input_returns_empty_without_db() {
    let client = mongodb::Client::with_uri_str("mongodb://127.0.0.1:1").await.expect("客户端句柄创建失败");
    let database = client.database("unused");
    let repository = ReceivableAccountRepository::new(
        &database,
        <mongodb::Database as ReceivableExt>::RECEIVABLE_ACCOUNTS,
    );
    let repository: ReceivableAccountRepository<'_> = repository;

    let result = repository
        .revert_invoicings_many(&[], "tester", &mut NoTransaction)
        .await
        .expect("空输入批量红冲必须成功");
    assert!(result.applied.is_empty());
    assert!(result.rejected.is_empty());
}
