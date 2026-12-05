mod error;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_permissions::internal;
use erp_supplier_orders::supplier_api_orders::{
    ExecutionAddressCandidates, ExecutionAddressQuery, ExecutionQueryRequest, ExecutionSetupRequest,
    ExecutionSetupView,
};
use erp_supplier_wiring::SupplierWiring;
use persistence_core::NoTransaction;

/// 读取真实接口执行阶段和可补充资料。
/// 后台真实执行资料。
/// 越权、非自动订单或未配置协议时拒绝。
pub async fn supplier_order_execution_setup(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<ExecutionSetupView> {
    let process = suppliers
        .services(state.application())
        .supplier_api_order_process()
        .ok_or_else(error::supplier_order_execution_setup_missing)?;
    let view = mask_execution_costs(&state, &actor, process.execution_setup(&id, &actor).await?).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存经核验的配送补充资料，后台负责后续执行。
/// 保存后的执行资料，不能解释为已下单成功。
/// 版本冲突、无效坐标或不允许编辑时拒绝。
pub async fn save_supplier_order_execution_setup(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(request): Json<ExecutionSetupRequest>,
) -> Result<ExecutionSetupView> {
    let process = suppliers
        .services(state.application())
        .supplier_api_order_process()
        .ok_or_else(error::supplier_agreement_required)?;
    let view = process.save_execution_setup(&id, request, &actor).await?;
    Ok(ApiResponse::ok_with_data(mask_execution_costs(&state, &actor, view).await?))
}

/// 按原执行地址返回下一层供应商候选，前端不能指定外部编码。
/// 与当前版本绑定的候选及加密选择凭据。
/// 越权、父级不符、版本变化或来源读取失败时拒绝。
pub async fn supplier_order_execution_address_candidates(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(query): Query<ExecutionAddressQuery>,
) -> Result<ExecutionAddressCandidates> {
    let process = suppliers
        .services(state.application())
        .supplier_api_order_process()
        .ok_or_else(error::supplier_agreement_missing)?;
    Ok(ApiResponse::ok_with_data(process.execution_address_candidates(&id, query, &actor).await?))
}

/// 请求查询原订单及确认结果，不重新发送下单或确认。
/// 原订单及预期执行版本，权限在服务端事务内重新校验。
/// 原调查和跟踪已唤醒后的执行资料。
/// 越权、版本变化或没有原请求证据时拒绝。
pub async fn query_supplier_order_execution_result(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(request): Json<ExecutionQueryRequest>,
) -> Result<ExecutionSetupView> {
    let process = suppliers
        .services(state.application())
        .supplier_api_order_process()
        .ok_or_else(error::supplier_agreement_missing)?;
    let view = process.query_execution_result(&id, request, &actor).await?;
    Ok(ApiResponse::ok_with_data(mask_execution_costs(&state, &actor, view).await?))
}

async fn mask_execution_costs(
    state: &HttpState,
    actor: &AuditActor,
    mut view: ExecutionSetupView,
) -> std::result::Result<ExecutionSetupView, Error> {
    if !state
        .application()
        .authorization()
        .has_permission(actor, &internal::SUPPLIER_OFFERING_COST_DETAIL, &mut NoTransaction)
        .await?
    {
        view.without_costs();
    }
    Ok(view)
}

#[cfg(test)]
mod tests {
    use axum::http::Uri;

    use super::*;

    #[test]
    fn address_query_accepts_only_level_and_server_parent_ticket() {
        let valid: Uri = "/?level=CITY&parent_ticket=issued-proof".parse().unwrap();
        let Query(query) = Query::<ExecutionAddressQuery>::try_from_uri(&valid).unwrap();
        assert_eq!(query.parent_ticket.as_deref(), Some("issued-proof"));
        for value in [
            "/?level=CITY&parent_code=client-invented",
            "/?level=UNKNOWN",
            "/?level=TOWN&connection_id=other",
        ] {
            let uri: Uri = value.parse().unwrap();
            assert!(Query::<ExecutionAddressQuery>::try_from_uri(&uri).is_err());
        }
    }

    #[test]
    fn original_result_query_does_not_accept_new_order_or_confirmation_parameters() {
        assert!(serde_json::from_str::<ExecutionQueryRequest>(r#"{"expected_version":1}"#).is_ok());
        assert!(
            serde_json::from_str::<ExecutionQueryRequest>(r#"{"expected_version":1,"retry":true}"#).is_err()
        );
        assert!(
            serde_json::from_str::<ExecutionQueryRequest>(
                r#"{"expected_version":1,"external_order_no":"changed"}"#
            )
            .is_err()
        );
    }
}
