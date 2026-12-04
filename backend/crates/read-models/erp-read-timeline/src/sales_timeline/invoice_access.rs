//! 时间线发票链接要求完整财务来源且每个实际关联能在所属领域解析。
use std::collections::BTreeSet;

use erp_finance::entity::payable::PayableSourceType;
use erp_finance::repository::authorization::FundsRoot;
use erp_finance::repository::projections::invoice_sources::{purchase_links, sales_links};
use erp_identity::CompiledAccess;
use erp_procurement::repository::PurchaseOrderExt;
use erp_query_error::Result;
use erp_sales::entity::sales_order::SalesOrderId;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supply::repository::SupplierSettlementExt;
use erp_supply::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

pub(super) async fn readable(
    db: &Database,
    id: &str,
    access: &CompiledAccess,
    executor: &mut dyn Executor,
) -> Result<bool> {
    if !FundsRoot::visible(db, id, access, executor).await? {
        return Ok(false);
    }
    let keys = [id.to_owned()];
    let sales = sales_links(db, &keys, executor).await?;
    let purchases = purchase_links(db, &keys, executor).await?;
    let Some(sales) = sales.into_iter().map(|(_, source)| source).collect::<Option<BTreeSet<_>>>() else {
        return Ok(false);
    };
    let Some(payables) = PayableReferences::collect(purchases.into_iter().map(|(_, source)| source)) else {
        return Ok(false);
    };
    for keys in sales.into_iter().map(SalesOrderId::new).collect::<Vec<_>>().chunks(500) {
        if db.sales_orders().find_orders_by_ids(keys, executor).await?.len() != keys.len() {
            return Ok(false);
        }
    }
    for keys in payables.orders.into_iter().collect::<Vec<_>>().chunks(500) {
        if db.purchase_order().find_orders_by_ids(keys, executor).await?.len() != keys.len() {
            return Ok(false);
        }
    }
    for keys in payables.settlements.into_iter().collect::<Vec<_>>().chunks(500) {
        if db.supplier_settlement_statements().find_statements_by_ids(keys, executor).await?.len()
            != keys.len()
        {
            return Ok(false);
        }
    }
    FundsRoot::complete(db, id, access, executor).await
}

#[derive(Default)]
struct PayableReferences {
    orders: BTreeSet<String>,
    settlements: BTreeSet<String>,
}

impl PayableReferences {
    fn collect(sources: impl Iterator<Item = Option<(PayableSourceType, String)>>) -> Option<Self> {
        let mut refs = Self::default();
        for source in sources {
            match source? {
                (PayableSourceType::PurchaseOrder, id) if !id.contains(':') => {
                    refs.orders.insert(id);
                },
                (PayableSourceType::SupplierSettlement, id) => {
                    refs.settlements.insert(id);
                },
                _ => return None,
            }
        }
        Some(refs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_allocation_requires_a_typed_resolvable_account() {
        use PayableSourceType::{PurchaseOrder, SupplierSettlement};
        for unresolved in [None, Some((PurchaseOrder, "settlement:one".into()))] {
            assert!(
                PayableReferences::collect([Some((PurchaseOrder, "one".into())), unresolved].into_iter())
                    .is_none()
            );
        }
        let sources = PayableReferences::collect(
            [
                Some((PurchaseOrder, "one".into())),
                Some((SupplierSettlement, "one".into())),
                Some((SupplierSettlement, "one".into())),
            ]
            .into_iter(),
        )
        .unwrap();
        assert_eq!(sources.orders.into_iter().collect::<Vec<_>>(), ["one"]);
        assert_eq!(sources.settlements.into_iter().collect::<Vec<_>>(), ["one"]);
    }
}
