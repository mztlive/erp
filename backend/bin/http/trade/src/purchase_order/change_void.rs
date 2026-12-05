//! 作废采购改单草稿的协议入口。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_procure_to_pay::procure_to_pay::PurchaseOrderProcess;
use erp_procure_to_pay::wiring::purchase_ports;
use erp_procurement::dto::purchase_order::VoidPurchaseChangeRequest;
use erp_read_purchase::purchase_center::dto::PurchaseChangeOrderView;

/// 作废采购改单草稿（仅草稿态，乐观锁）。
/// `req` 为作废请求（期望版本）。
/// 返回作废后的变更单视图。
/// 不可写、版本冲突或非草稿时返回错误。
pub async fn purchase_change_void(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<VoidPurchaseChangeRequest>,
) -> Result<PurchaseChangeOrderView> {
    let view = PurchaseOrderProcess::new(
        state.application().db(),
        state.application().authorization(),
        purchase_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .void_change(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}
