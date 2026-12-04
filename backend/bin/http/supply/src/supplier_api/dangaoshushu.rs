use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_connector_dangaoshushu::{DangaoshushuReadQuery, SupplierReferenceTickets};
use erp_core::common::time::Instant;
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::Query;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_supplier_wiring::SupplierWiring;
use serde_json::Value;

/// 按请求条件读取蛋糕叔叔原始目录；先执行连接数据范围与固定供应商绑定校验。
/// 原始供应商目录资料，不应用到正式商品/供给。
/// 权限、数据范围、绑定、配置或供应商读取失败时返回对应错误。
pub async fn read(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(query): Query<DangaoshushuReadQuery>,
) -> Result<Value> {
    let connection = suppliers
        .services(state.application())
        .supplier_api_read_service()
        .protocol_connection(&id, &actor)
        .await?;
    let runtime = suppliers.dangaoshushu_runtime().ok_or_else(Error::dangaoshushu_connection_missing)?;
    let value =
        runtime.read(&connection, &query).await.map_err(|failure| Error::Unprocessable(failure.summary))?;
    Ok(ApiResponse::ok_with_data(value))
}

/// 签发端点和凭证绑定票据；复用连接范围并要求凭证管理权限。
/// 五分钟有效的两个技术票据；不包含明文凭据。
/// 权限、范围、配置、绑定或票据生成失败时返回对应错误。
pub async fn reference_tickets(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SupplierReferenceTickets> {
    let connection = suppliers
        .services(state.application())
        .supplier_api_read_service()
        .reference_ticket_connection(&id, &actor)
        .await?;
    let runtime = suppliers.dangaoshushu_runtime().ok_or_else(Error::dangaoshushu_connection_missing)?;
    let tickets = runtime
        .reference_tickets(&connection, Instant::now())
        .map_err(|failure| Error::Unprocessable(failure.summary))?;
    Ok(ApiResponse::ok_with_data(tickets))
}
