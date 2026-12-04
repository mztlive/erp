//! 销售录入收货地址时的配送提示 Handler。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::State;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_catalog::catalog_center::delivery_coverage::{
    DeliveryCoverageRequest, DeliveryCoverageView, sellable_delivery_coverage,
};

/// 按商品全部有效供给的配送模板，提示收货地区是否无可配送供给或需另付运费。
/// 返回逐商品、地区的提示，不含供应商信息。
pub async fn delivery_coverage(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<DeliveryCoverageRequest>,
) -> Result<DeliveryCoverageView> {
    let view = sellable_delivery_coverage(
        &state.application().db(),
        req,
        &state.application().authorization(),
        &actor,
    )
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}
