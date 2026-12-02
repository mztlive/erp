//! 采购退货财务待办同步及历史直退入口的停写合同。
use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::ids::PurchaseOrderId;
use erp_identity::AccessTarget;
use erp_permissions::internal;
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_procurement::repository::PurchaseOrderExt;
use persistence_core::Transactional;

use super::{ReturnsProcess, sync_purchase_return_completion};
#[cfg(test)]
use crate::Error;
use crate::Result;

impl ReturnsProcess {
    /// 原采购直退入口停止写入。客户直退应从销售退货单的采购待办核实。
    pub fn reject_legacy_direct_return() -> Result<String> {
        Err(crate::errors::messages::reverse_flow::sales_return_procurement_blocked())
    }

    /// 授权采购经办后按当前应付余额同步退货财务待办和付款安排。
    pub async fn reconcile_return_finance(&self, id: &str, actor: &AuditActor) -> Result<()> {
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let id = PurchaseOrderId::new(id);
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &internal::PURCHASE_RETURN_SOURCE,
                            AccessTarget::record(id.as_ref())?,
                            executor,
                        )
                        .await?;
                    db.purchase_orders()
                        .find_by_id(id.as_ref(), executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::reconcile_return_finance_purchase_order_not_found)?;

                    sync_return_finance(&db, rbac.finance_responsibility.as_ref(), id.as_ref(), executor)
                        .await?;
                    sync_purchase_return_completion(&db, &id, &actor, executor).await?;

                    let log = actor.resource_log(
                        "purchase_return_finance.sync",
                        "purchase_order",
                        id.to_string(),
                    )?;
                    persist_log(&db, &log, executor).await?;
                    Ok(())
                })
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_direct_return_redirects_to_sales_return() {
        let result = ReturnsProcess::reject_legacy_direct_return();
        assert!(
            matches!(result, Err(Error::BusinessLogicError(message)) if message.contains("销售退货/售后单"))
        );
    }
}
