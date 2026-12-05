//! 运费另计跟进的 HTTP 协议适配（§7.5.1）。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_procure_to_pay::procure_to_pay::PurchaseOrderProcess;
use erp_procure_to_pay::wiring::purchase_ports;
use erp_procurement::dto::purchase_order::{WaivePurchaseFreightRequest, WaivePurchaseFreightResult};

/// 标记采购单某商品的运费另计由供应商免收。
/// `req` 为销售行与原因。
/// 返回已标记的采购单与销售行。
pub async fn freight_waiver_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<WaivePurchaseFreightRequest>,
) -> Result<WaivePurchaseFreightResult> {
    let result = PurchaseOrderProcess::new(
        state.application().db(),
        state.application().authorization(),
        purchase_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .waive_freight(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(result))
}
