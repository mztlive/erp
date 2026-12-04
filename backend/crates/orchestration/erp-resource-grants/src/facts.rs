use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::Result;
use erp_identity::entity::resource_access::event::GrantEvent;
use erp_identity::entity::resource_access::{GrantTarget, ResourceKind, SourceUpdate};
use erp_identity::ports::ResourceGrantFacts;
use erp_procurement::repository::extensions::PurchaseOrderExt;
use erp_sales::repository::extensions::SalesOrderExt;
use erp_workflow::ports::invoice_grants::InvoiceGrantFinance;
use mongodb::Database;
use persistence_core::Executor;

use crate::errors;

pub(super) struct Facts {
    pub(super) db: Database,
    pub(super) finance: Arc<dyn InvoiceGrantFinance>,
}

#[async_trait]
impl ResourceGrantFacts for Facts {
    async fn validate_targets(&self, targets: &[GrantTarget], ex: &mut dyn Executor) -> Result<()> {
        for target in targets {
            let exists = match target.resource {
                ResourceKind::SalesOrder => {
                    self.db.sales_orders().find_by_id(&target.id, ex).await?.is_some()
                },
                ResourceKind::PurchaseOrder => {
                    self.db.purchase_orders().find_by_id(&target.id, ex).await?.is_some()
                },
            };
            if !exists {
                return Err(errors::grant_target_order_missing());
            }
        }
        Ok(())
    }

    async fn compute_source(&self, event: &GrantEvent, ex: &mut dyn Executor) -> Result<SourceUpdate> {
        erp_workflow::authorization::record_grants::compute_source(&self.db, event, self.finance.as_ref(), ex)
            .await
    }
}
