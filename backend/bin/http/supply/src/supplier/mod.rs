//! 域 D09 `supplier` 的 HTTP handler。
//!
//! Handler 只做协议适配：`Validate`（DTO 内联）→ Service 调用 → `ApiResponse`，
//! 直接复用 `erp_supplier` 的 DTO，禁止重复定义同构类型、禁止直连数据库。

pub mod import;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Multipart, Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::handler::file_asset::{
    extract_command_with_asset_files, finish_asset_command, store_pending_asset_files,
};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_master_data::{
    delete_supplier, supplier_profile_create_with_assets as create_supplier_profile_with_assets,
    supplier_profile_update_with_assets as update_supplier_profile_with_assets,
};
use erp_read_supplier::{SupplierDetailView, SupplierDirectoryReadService, SupplierListView};
use erp_supplier::{
    HandoverCandidateView, HandoverSupplierCapabilityRequest, HandoverSupplierCapabilityView,
    HandoverSupplierRequest, HandoverSupplierView, RevealSupplierSensitiveRequest,
    SaveSupplierProfileRequest, SupplierAccess, SupplierListParams, SupplierProfileMutationView,
    SupplierSensitiveRevealView,
};
use erp_support::SensitivityClass;

fn profile_process(state: &HttpState) -> erp_master_data::SupplierProfileProcess {
    let app = state.application();
    erp_master_data::SupplierProfileProcess::scoped(app.db(), app.sensitive_data(), app.authorization())
}

/// 接收完整供应商建档命令，交给主数据 Process 原子建立资料；带资质附件时使用专门的 multipart 入口。
pub async fn supplier_profile_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<SaveSupplierProfileRequest>,
) -> Result<SupplierProfileMutationView> {
    let view = profile_process(&state).create(req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 一次接收供应商根命令与资质文件，并原子登记文件元数据和完整供应商资料。
/// 返回新建供应商资料；幂等重放返回原结果并清理本次未消费文件。
/// 文件、业务校验或事务失败时返回原错误；提交结果未知时保留对象。
pub async fn supplier_profile_create_with_assets(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    mut multipart: Multipart,
) -> Result<SupplierProfileMutationView> {
    profile_process(&state).prepare_create_attachment_upload(&actor).await?;
    let (req, files) = extract_command_with_asset_files::<SaveSupplierProfileRequest>(&mut multipart).await?;
    let pending = store_pending_asset_files(&state, files, supplier_asset_sensitivity).await?;
    let result =
        create_supplier_profile_with_assets(&profile_process(&state), req, pending.clone(), actor).await;
    let result = finish_asset_command(&state, &pending, result, |result| result.assets_committed).await?;
    Ok(ApiResponse::ok_with_data(result.view))
}

/// 为路径指定的供应商保存完整资料修订，由主数据 Process 原子提交；有新资质文件时走附件入口。
pub async fn supplier_profile_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<SaveSupplierProfileRequest>,
) -> Result<SupplierProfileMutationView> {
    let view = profile_process(&state).update(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 一次接收供应商修订根命令与资质文件，并原子登记文件元数据和全部资料变化。
/// 返回修订后的供应商资料；幂等重放返回原结果并清理本次未消费文件。
/// 文件、版本或事务失败时返回原错误；提交结果未知时保留对象。
pub async fn supplier_profile_update_with_assets(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    mut multipart: Multipart,
) -> Result<SupplierProfileMutationView> {
    profile_process(&state).prepare_update_attachment_upload(&actor).await?;
    let (req, files) = extract_command_with_asset_files::<SaveSupplierProfileRequest>(&mut multipart).await?;
    let pending = store_pending_asset_files(&state, files, supplier_asset_sensitivity).await?;
    let result =
        update_supplier_profile_with_assets(&profile_process(&state), id, req, pending.clone(), actor).await;
    let result = finish_asset_command(&state, &pending, result, |result| result.assets_committed).await?;
    Ok(ApiResponse::ok_with_data(result.view))
}

// 存储供应商资质文件前从受控引用选取最低敏感级别，法人身份资料使用更高保护级别。
fn supplier_asset_sensitivity(reference: &str) -> SensitivityClass {
    if reference.contains(":legal_person_id:") {
        SensitivityClass::HighlySensitive
    } else {
        SensitivityClass::Sensitive
    }
}

/// 供应商资料提交结果待确认时，凭原幂等键读取成功回执，不重新执行建档或修订命令。
pub async fn supplier_profile_command_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(idempotency_key): Path<String>,
) -> Result<Option<SupplierProfileMutationView>> {
    let view = profile_process(&state).command_result(&idempotency_key, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 按供应商详情提供的短时令牌请求单个敏感字段原值；普通资料读取不走揭示入口。
pub async fn supplier_sensitive_reveal(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<RevealSupplierSensitiveRequest>,
) -> Result<SupplierSensitiveRevealView> {
    let view = profile_process(&state).reveal_sensitive(req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 按请求条件查询供应商列表。
/// 返回分页视图及范围元信息。
pub async fn supplier_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<SupplierListParams>,
) -> Result<SupplierListView> {
    let page =
        SupplierDirectoryReadService::new(state.application().db(), state.application().authorization())
            .supplier_list(&params, &actor)
            .await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 查询供应商详情（供应商 + 当前商务结算版本 + 主体编号）。
/// 返回供应商详情视图。
pub async fn supplier_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SupplierDetailView> {
    let view =
        SupplierDirectoryReadService::new(state.application().db(), state.application().authorization())
            .with_sensitive_data(state.application().sensitive_data())
            .supplier_detail(&id, &actor)
            .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 软删除供应商角色。
pub async fn supplier_delete(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<()> {
    delete_supplier(
        state.application().db(),
        SupplierAccess::new(state.application().db(), state.application().authorization()),
        id,
        actor,
    )
    .await?;
    Ok(ApiResponse::ok())
}

/// 显式交接供应商整体维护人。
/// 返回交接后的维护人与业务组织。
/// 版本冲突、目标不合格或范围不足时拒绝。
pub async fn supplier_handover(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<HandoverSupplierRequest>,
) -> Result<HandoverSupplierView> {
    let view = profile_process(&state).handover_supplier(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询合格有效的维护人交接待选。
/// 返回合格有效人员。
/// 供应商不存在或范围不足时拒绝。
pub async fn supplier_handover_candidates(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<Vec<HandoverCandidateView>> {
    let view = profile_process(&state).handover_candidates(&id, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 显式交接供给能力负责人。
/// 返回交接后的能力负责人。
/// 版本冲突、目标不合格或范围不足时拒绝。
pub async fn supplier_capability_handover(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path((id, capability_id)): Path<(String, String)>,
    Json(req): Json<HandoverSupplierCapabilityRequest>,
) -> Result<HandoverSupplierCapabilityView> {
    let view = profile_process(&state).handover_capability(&id, &capability_id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

#[cfg(test)]
mod list_query_tests {
    use axum::http::{StatusCode, Uri};

    use super::*;

    #[test]
    fn list_query_preserves_people_filters_and_rejects_organization_filters() {
        let uri: Uri = "/?owner_user_ids=user-1&capability_owner_user_ids=buyer-1&page=1".parse().unwrap();
        let Query(params) = Query::<SupplierListParams>::try_from_uri(&uri).unwrap();
        assert_eq!(params.owner_user_ids.unwrap().as_slice(), &["user-1".to_string()]);
        assert_eq!(params.capability_owner_user_ids.unwrap().as_slice(), &["buyer-1".to_string()]);
        for query in ["org_unit_ids=org-a", "include_descendants=true", "include_descendants=false"] {
            let uri: Uri = format!("/?{query}").parse().unwrap();
            let error = Query::<SupplierListParams>::try_from_uri(&uri).unwrap_err();
            assert_eq!(error.status(), StatusCode::BAD_REQUEST);
        }
    }
}
