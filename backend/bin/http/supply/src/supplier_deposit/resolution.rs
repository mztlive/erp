//! 财务对账结案与风险释放的薄HTTP边界。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_finance::entity::supplier_deposit::{SupplierDepositReconciliation, SupplierDepositReservation};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_supplier_orders::supplier_deposits::{ReleaseDepositReservation, ResolveDepositReconciliation};

use super::process;

/// 核实并结案原账户差异。
/// 返回保留原差异的结案记录。
/// 越范围、版本变化或证据不足时拒绝。
pub async fn resolve(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((id, reconciliation)): Path<(String, String)>,
    Json(command): Json<ResolveDepositReconciliation>,
) -> Result<SupplierDepositReconciliation> {
    Ok(ApiResponse::ok_with_data(
        process(&state).resolve_reconciliation(&id, &reconciliation, command, &actor).await?,
    ))
}

/// 核实原执行风险后释放未使用尾款。
/// 返回带不可变释放回执的原占用。
/// 未知结果、越范围、版本变化或证据不足时拒绝。
pub async fn release(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((id, reservation)): Path<(String, String)>,
    Json(command): Json<ReleaseDepositReservation>,
) -> Result<SupplierDepositReservation> {
    Ok(ApiResponse::ok_with_data(
        process(&state).release_reservation(&id, &reservation, command, &actor).await?,
    ))
}
