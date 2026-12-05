//! 域 D25 `supplier_api` 的 HTTP handler。
//!
//! Handler 只做协议适配；连接治理动作全部进入固定强命令，列表/详情只返回
//! Service 按当前操作人投影的权威动作与阻塞原因。

use std::sync::Arc;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_approval_runtime::workflow::work_item_service;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_supplier::supplier_center::supplier_api::SupplierApiReadService;
use erp_read_supplier::supplier_center::supplier_api::dto::SupplierConnectionJobView;
use erp_supplier_catalog::supplier_catalog_adoption::SupplierCatalogAdoptionProcess;
use erp_supplier_catalog::wiring::CatalogServices;
use erp_supplier_wiring::SupplierWiring;
use erp_supply::dto::supplier_api::{
    CreateSupplierApiConnectionRequest, PageView, SupplierApiConnectionDetailView,
    SupplierApiConnectionListItemView, SupplierApiConnectionListParams, SupplierApiConnectionView,
    SupplierConnectionCommand, SupplierConnectionCommandResult,
};
use erp_supply::entity::supplier_api::SupplierConnectionAction;
pub mod adoption_batches;
pub mod adoptions;
pub mod catalog;
pub mod connector_types;
pub mod dangaoshushu;
pub mod jd_vop;
pub mod references;

fn catalog_services(state: &HttpState) -> Arc<CatalogServices> {
    let app = state.application();
    let work_items = work_item_service(app.db(), app.rbac(), app.authorization());
    erp_supplier_catalog::wiring::catalog_services(app.db(), app.authorization(), Arc::new(work_items))
}

fn adoption_process(
    state: &HttpState,
    suppliers: &SupplierWiring,
) -> erp_supplier_catalog::Result<SupplierCatalogAdoptionProcess> {
    suppliers.services(state.application()).supplier_catalog_adoption_process(catalog_services(state))
}

fn read_service(state: &HttpState, suppliers: &SupplierWiring) -> SupplierApiReadService {
    let app = state.application();
    SupplierApiReadService::new(app.db(), app.authorization())
        .with_reference_registry(suppliers.reference_registry())
        .with_gateway(suppliers.api_gateway())
}

/// 按请求条件查询供应商 API 连接列表。
pub async fn supplier_api_connection_list(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<SupplierApiConnectionListParams>,
) -> Result<PageView<SupplierApiConnectionListItemView>> {
    let page = read_service(&state, &suppliers).connection_list_for_actor(&params, &actor).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 查询供应商 API 连接详情，将认证操作人与路径对象交给读模型校验。
pub async fn supplier_api_connection_detail(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SupplierApiConnectionDetailView> {
    let view = read_service(&state, &suppliers).connection_detail_for_actor(&id, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 为后续明确配置和启用登记供应商 API 连接身份，新建记录保持停用。
pub async fn supplier_api_connection_create(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreateSupplierApiConnectionRequest>,
) -> Result<SupplierApiConnectionView> {
    let view = suppliers
        .services(state.application())
        .supplier_api_governance_process(catalog_services(&state))
        .create_connection(req, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 维护已存在的供应商连接时，把请求分派给治理流程的固定动作注册表，不接受开放式命令。
pub async fn supplier_api_connection_command(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(command): Json<SupplierConnectionCommand>,
) -> Result<SupplierConnectionCommandResult> {
    let start_catalog = command.action == SupplierConnectionAction::StartCatalogSync;
    let services = suppliers.services(state.application());
    let source_media = if start_catalog { services.supplier_source_media_preparer()? } else { None };
    let result = services
        .supplier_api_governance_process(catalog_services(&state))
        .execute_connection_command(&id, command, &actor)
        .await?;
    if start_catalog && let Some(job_id) = result.job_id.clone() {
        let application = state.application().clone();
        let actor = actor.clone();
        let connection_id = id.clone();
        state.tasks().spawn(async move {
            if let Err(error) = suppliers
                .services(&application)
                .supplier_connection_execution_process()
                .with_source_media(source_media)
                .process_connection_job(&job_id, &actor)
                .await
            {
                tracing::error!(
                    connection_id,
                    job_id,
                    error = %error,
                    "supplier connection background job processor failed"
                );
            }
        })?;
    }
    Ok(ApiResponse::ok_with_data(result))
}

/// 查询健康检查或目录同步任务进度与终态，由读模型按认证操作人限定可见结果。
pub async fn supplier_api_connection_job_detail(
    State(state): State<HttpState>,
    Extension(suppliers): Extension<SupplierWiring>,
    Extension(actor): Extension<AuditActor>,
    Path((id, job_id)): Path<(String, String)>,
) -> Result<SupplierConnectionJobView> {
    let result = read_service(&state, &suppliers).connection_job(&id, &job_id, &actor).await?;
    Ok(ApiResponse::ok_with_data(result))
}
