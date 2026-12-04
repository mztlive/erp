//! 人员唯一业务范围接口。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_app::wiring::scope_configuration;
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_identity::dto::person_scope::{PersonScopeView, SavePersonScopeRequest};

/// 读取人员配置及有效操作。
/// 配置与策略版本。
/// 越权或读取失败使用统一信封。
pub async fn list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(user): Path<String>,
) -> Result<PersonScopeView> {
    Ok(ApiResponse::ok_with_data(
        scope_configuration(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        )
        .person_scopes(&user, &actor)
        .await?,
    ))
}

/// 保存所选操作的完整附加授权；旧表达式须显式确认转换。
/// 原子保存成功。
/// 越权、无资格、目标失效及冲突拒绝整次操作。
pub async fn save(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(user): Path<String>,
    Json(req): Json<SavePersonScopeRequest>,
) -> Result<()> {
    scope_configuration(
        state.application().db(),
        state.application().rbac(),
        state.application().authorization(),
    )
    .save_person_scope(&user, req.normalized()?, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(()))
}
