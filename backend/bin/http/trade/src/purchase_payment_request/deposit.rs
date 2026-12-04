//! 当前指定出纳在原批准额度内明确执行预存款，不冒充银行付款。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_finance::dto::payable::payment_request::ExecutePurchasePaymentRequestDeposit;
use erp_finance::entity::supplier_deposit::SupplierDepositReservation;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;

use super::process;

/// 由当前付款任务出纳明确占用本次全部执行组资金。
/// 返回资金占用；不增加正式已付，不提前关闭付款任务。
/// 任务失效、越批准来源、账户或余额不合格时拒绝。
pub async fn execute(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(command): Json<ExecutePurchasePaymentRequestDeposit>,
) -> Result<Vec<SupplierDepositReservation>> {
    Ok(ApiResponse::ok_with_data(
        process(&state)
            .execute_deposit(&id, command, &actor, state.application().sensitive_data().as_ref())
            .await?,
    ))
}
