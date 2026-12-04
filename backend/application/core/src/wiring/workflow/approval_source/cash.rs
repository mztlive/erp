//! 回款和付款按原分录、真实子账及外域父单复核整单读取资格。
use std::collections::BTreeSet;

use erp_core::ids::SalesOrderId;
use erp_finance::entity::payable::PayableSourceType;
use erp_finance::repository::authorization::FundsRoot;
use erp_finance::repository::prelude::*;
use erp_finance::repository::projections::cash_sources;
use erp_finance::repository::{CustomerReceiptFilter, PayableExt, ReceivableExt, SupplierPaymentFilter};
use erp_identity::CompiledAccess;
use erp_procurement::repository::PurchaseOrderExt;
use erp_query_error::Result;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supply::repository::SupplierSettlementExt;
use erp_supply::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

pub(super) async fn receipt(
    db: &Database,
    id: &str,
    access: &CompiledAccess,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let filter =
        CustomerReceiptFilter { receipt_ids: Some(vec![id.to_owned()]), page_size: 1, ..Default::default() };
    if db.customer_receipts().search_customer_receipts(&filter, executor).await?.items.is_empty() {
        return Ok(false);
    }
    let links = cash_sources::receipt_links(db, &[id.to_owned()], executor).await?;
    let Some(orders) = links.into_iter().map(|(_, id)| id).collect::<Option<BTreeSet<_>>>() else {
        return Ok(false);
    };
    for keys in orders.into_iter().map(SalesOrderId::new).collect::<Vec<_>>().chunks(500) {
        if db.sales_orders().find_orders_by_ids(keys, executor).await?.len() != keys.len() {
            return Ok(false);
        }
    }
    FundsRoot::complete(db, id, access, executor).await
}

pub(super) async fn payment(
    db: &Database,
    id: &str,
    access: &CompiledAccess,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let filter =
        SupplierPaymentFilter { keyword_ids: Some(vec![id.to_owned()]), page_size: 1, ..Default::default() };
    if db.supplier_payments().search_supplier_payments(&filter, executor).await?.items.is_empty() {
        return Ok(false);
    }
    let links = cash_sources::payment_links(db, &[id.to_owned()], executor).await?;
    let sources = links.allocations.iter().map(|allocation| {
        let account = links.account_for(allocation)?;
        Some((account.source_type, account.source_document_id.as_str()))
    });
    let Some(sources) = payable_sources(sources) else { return Ok(false) };
    if !sources.exist(db, executor).await? {
        return Ok(false);
    }
    FundsRoot::complete(db, id, access, executor).await
}

#[derive(Default)]
pub(super) struct PayableSources {
    orders: BTreeSet<String>,
    settlements: BTreeSet<String>,
}

pub(super) fn payable_sources<'a>(
    sources: impl IntoIterator<Item = Option<(PayableSourceType, &'a str)>>,
) -> Option<PayableSources> {
    let mut result = PayableSources::default();
    for source in sources {
        match source? {
            (PayableSourceType::PurchaseOrder, id) if !id.contains(':') => {
                result.orders.insert(id.to_owned());
            },
            (PayableSourceType::SupplierSettlement, id) => {
                result.settlements.insert(id.to_owned());
            },
            _ => return None,
        }
    }
    Some(result)
}

impl PayableSources {
    pub(super) async fn exist(self, db: &Database, executor: &mut dyn Executor) -> Result<bool> {
        for keys in self.orders.into_iter().collect::<Vec<_>>().chunks(500) {
            if db.purchase_order().find_orders_by_ids(keys, executor).await?.len() != keys.len() {
                return Ok(false);
            }
        }
        for keys in self.settlements.into_iter().collect::<Vec<_>>().chunks(500) {
            if db.supplier_settlement_statements().find_statements_by_ids(keys, executor).await?.len()
                != keys.len()
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use PayableSourceType::{PurchaseOrder, SupplierSettlement};

    use super::*;

    #[test]
    fn payment_preserves_empty_allocations_and_rejects_any_unresolved_source() {
        let empty = payable_sources([]).unwrap();
        assert!(empty.orders.is_empty() && empty.settlements.is_empty());
        assert!(payable_sources([Some((PurchaseOrder, "same")), None]).is_none());
        assert!(payable_sources([Some((PurchaseOrder, "supplier_settlement_statement:same"))]).is_none());

        let sources = payable_sources([
            Some((PurchaseOrder, "same")),
            Some((SupplierSettlement, "same")),
            Some((PurchaseOrder, "same")),
        ])
        .unwrap();
        assert_eq!(sources.orders, BTreeSet::from(["same".into()]));
        assert_eq!(sources.settlements, BTreeSet::from(["same".into()]));
    }
}
