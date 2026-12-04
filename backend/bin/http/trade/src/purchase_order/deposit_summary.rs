use application_core::AuditActor;
use erp_http_core::http::errors::Error;
use erp_http_core::http::state::HttpState;
use erp_permissions::{internal, supplier_deposit};
use erp_query_error::Error as ReadError;
use erp_read_purchase::purchase_center::dto::PurchaseOrderCenterView;
use persistence_core::NoTransaction;

use super::purchase_reads;

pub(super) async fn attach(
    state: &HttpState,
    actor: &AuditActor,
    view: &mut PurchaseOrderCenterView,
) -> Result<(), Error> {
    for permission in [&supplier_deposit::DETAIL, &internal::SUPPLIER_OFFERING_COST_DETAIL] {
        if !state.application().authorization().has_permission(actor, permission, &mut NoTransaction).await? {
            return Ok(());
        }
    }
    match purchase_reads(state).purchase_order_deposit_funds(&view.id, view.version, actor).await {
        Ok(funds) => view.api_execution_funds = Some(funds),
        Err(ReadError::Forbidden(_)) => {},
        Err(error) => return Err(error.into()),
    }
    Ok(())
}
