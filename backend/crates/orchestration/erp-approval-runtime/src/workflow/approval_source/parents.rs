//! 将资金来源事实端口绑定到各父单的拥有域。
use async_trait::async_trait;
use erp_core::ids::SalesOrderId;
use erp_finance::ports::approval_source::{ApprovalSourceFacts, FundsParent};
use erp_identity::CompiledAccess;
use erp_procurement::repository::PurchaseOrderExt;
use erp_query_error::Result;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_supply::repository::SupplierSettlementExt;
use erp_supply::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

pub(super) struct ApprovalParents<'a>(pub(super) &'a Database);

#[async_trait]
impl ApprovalSourceFacts for ApprovalParents<'_> {
    async fn all_exist(
        &self,
        kind: FundsParent,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let count = match kind {
            FundsParent::SalesOrder => {
                let keys = ids.iter().map(SalesOrderId::new).collect::<Vec<_>>();
                self.0.sales_orders().find_orders_by_ids(&keys, executor).await?.len()
            },
            FundsParent::PurchaseOrder => {
                self.0.purchase_order().find_orders_by_ids(ids, executor).await?.len()
            },
            FundsParent::SupplierSettlement => {
                self.0.supplier_settlement_statements().find_statements_by_ids(ids, executor).await?.len()
            },
        };
        Ok(count == ids.len())
    }
    async fn visible(
        &self,
        kind: FundsParent,
        id: &str,
        access: &CompiledAccess,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let ids = &[id.to_owned()];
        let visible = match kind {
            FundsParent::SalesOrder => {
                !erp_sales::repository::sales_order::funds_scope::versions(self.0, access, ids, executor)
                    .await?
                    .is_empty()
            },
            FundsParent::PurchaseOrder => {
                !erp_procurement::repository::purchase_order::funds_scope::versions(
                    self.0, access, ids, executor,
                )
                .await?
                .is_empty()
            },
            FundsParent::SupplierSettlement => {
                !erp_supply::repository::supplier_settlement::funds_scope::versions(
                    self.0, access, ids, executor,
                )
                .await?
                .is_empty()
            },
        };
        Ok(visible)
    }
    async fn invoice_pending(&self, request: &str, actor: &str, executor: &mut dyn Executor) -> Result<bool> {
        Ok(erp_workflow::authorization::record_grants::invoice_pending(
            self.0,
            request,
            actor,
            &erp_finance::repository::invoice_grants::InvoiceGrantFacts::new(self.0.clone()),
            executor,
        )
        .await?)
    }
}
