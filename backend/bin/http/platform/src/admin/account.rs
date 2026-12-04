use application_core::AuditActor;
use axum::extract::{Extension, Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_identity::{AdminItem, AdminService, CreateAdminParams, UpdateAdminParams, UpdateAdminRoleParams};

pub async fn create_admin(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreateAdminParams>,
) -> Result<()> {
    AdminService::new(state.application().db(), state.application().rbac())
        .create_admin(req, actor, state.application().authorization())
        .await?;

    Ok(ApiResponse::<()>::ok())
}

pub async fn list_admins(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
) -> Result<Vec<AdminItem>> {
    let items = AdminService::new(state.application().db(), state.application().rbac())
        .admin_list(&actor, state.application().authorization())
        .await?;
    Ok(ApiResponse::ok_with_data(items))
}

pub async fn update_admin(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(mut req): Json<UpdateAdminParams>,
) -> Result<()> {
    req.id = id;
    AdminService::new(state.application().db(), state.application().rbac())
        .update_admin(req, actor, state.application().authorization())
        .await?;

    Ok(ApiResponse::<()>::ok())
}

pub async fn delete_admin(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<()> {
    AdminService::new(state.application().db(), state.application().rbac())
        .delete_admin(id, actor, state.application().authorization())
        .await?;

    Ok(ApiResponse::<()>::ok())
}

pub async fn update_admin_role(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(mut req): Json<UpdateAdminRoleParams>,
) -> Result<()> {
    req.id = id;
    AdminService::new(state.application().db(), state.application().rbac())
        .update_admin_role(req, actor, state.application().authorization())
        .await?;

    Ok(ApiResponse::<()>::ok())
}
