//! 新建连接的接口类型目录；仅包含当前程序已实现的协议。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::State;
use erp_http_core::http::errors::Result;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_supply::dto::supplier_api::SupplierConnectorTypeOption;
use erp_supply::service::supplier_api::SupplierApiService;

/// 在创建连接资格内列出当前已实现的接口类型。
/// 稳定协议代码及中文名称，不表示对应部署已配置凭据。
/// 身份、创建资格或授权读取失败时返回统一错误。
pub async fn options(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<Vec<SupplierConnectorTypeOption>> {
    let options = SupplierApiService::new(state.application().db())
        .connector_types(state.application().authorization(), &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(options))
}
