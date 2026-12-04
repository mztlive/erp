//! 批量供给协议入口；权限与对应单条动作保持一致。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::State;
use erp_approval_runtime::supplier_catalog::scoped_offering_process;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_supplier_catalog::supply_governance::offering::batch::{BatchRequest, BatchResult, Targeted};
use erp_supply::dto::supplier_offering::{
    ReviseSupplierOfferingRequest, UpdateSupplierOfferingAvailabilityRequest,
};

/// 批量校验或追加商业条款修订。
/// 返回逐行结果。
/// 无权执行或批容器非法时返回错误。
pub async fn revise(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<BatchRequest<Targeted<ReviseSupplierOfferingRequest>>>,
) -> Result<BatchResult> {
    Ok(ApiResponse::ok_with_data(
        scoped_offering_process(state.application().db(), state.application().authorization())
            .batch(request, &actor)
            .await?,
    ))
}

/// 批量校验或更新可供状态与数量。
/// 返回逐行结果。
/// 无权执行或批容器非法时返回错误。
pub async fn availability(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(request): Json<BatchRequest<Targeted<UpdateSupplierOfferingAvailabilityRequest>>>,
) -> Result<BatchResult> {
    Ok(ApiResponse::ok_with_data(
        scoped_offering_process(state.application().db(), state.application().authorization())
            .batch(request, &actor)
            .await?,
    ))
}
