//! 域 D07 `party` 的 HTTP handler。
//!
//! Handler 只做协议适配：`Validate`（DTO 内联）→ Service 调用 → `ApiResponse`，
//! 直接复用 `erp_party` 的 DTO，禁止重复定义同构类型、禁止直连数据库。

pub mod company;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_master_data::delete_party;
use erp_party::{
    CreatePartyAddressRequest, CreatePartyBankAccountRequest, CreatePartyContactRequest, CreatePartyRequest,
    CreatePartyTaxProfileRequest, PageView, PartyAddressListParams, PartyAddressView,
    PartyBankAccountListParams, PartyBankAccountView, PartyContactListParams, PartyContactView,
    PartyDetailView, PartyListParams, PartyRevisionListParams, PartyRevisionView, PartyTaxProfileListParams,
    PartyTaxProfileView, PartyView, UpdatePartyAddressRequest, UpdatePartyBankAccountRequest,
    UpdatePartyContactRequest, UpdatePartyRequest, UpdatePartyTaxProfileRequest,
};

/// 按请求条件查询主体列表。
/// `query` 为分页与筛选参数（`keyword`/`party_kind`/`status` 扁平传递）。
pub async fn party_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<PartyListParams>,
) -> Result<PageView<PartyView>> {
    let page = party_service(&state).party_list(&actor, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 创建主体（同事务建立主体 + 首版修订）。
/// 返回新建主体的响应视图。
pub async fn party_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreatePartyRequest>,
) -> Result<PartyView> {
    let view = party_service(&state).create_party(req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询主体详情（主体 + 当前生效修订快照）。
/// 返回主体详情视图。
pub async fn party_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<PartyDetailView> {
    let view = party_service(&state).party_detail(&actor, &id).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 更新主体（乐观锁 + 追加修订）。
/// `req` 为更新请求（含期望版本与新修订快照）。
/// 返回更新后主体的响应视图。
pub async fn party_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePartyRequest>,
) -> Result<PartyView> {
    let view = party_service(&state).update_party(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 软删除主体。
pub async fn party_delete(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<()> {
    delete_party(state.application().db(), party_service(&state), id, actor).await?;
    Ok(ApiResponse::ok())
}

/// 查询主体修订列表（版本链历史）。
pub async fn party_revision_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<PartyRevisionListParams>,
) -> Result<PageView<PartyRevisionView>> {
    let page = party_service(&state).party_revision_list(&actor, &id, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 查询联系人列表（敏感字段不进投影）。
pub async fn party_contact_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<PartyContactListParams>,
) -> Result<PageView<PartyContactView>> {
    let page = party_contact_service(&state).party_contact_list(&actor, &id, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 创建联系人（手机号为明文入参，实体只保留指纹与密文）。
/// 返回新建联系人的响应视图。
pub async fn party_contact_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CreatePartyContactRequest>,
) -> Result<PartyContactView> {
    let view = party_contact_service(&state).create_party_contact(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 更新联系人（仅生命周期字段）。
/// `req` 为更新请求（含期望版本）。
/// 返回更新后联系人的响应视图。
pub async fn party_contact_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePartyContactRequest>,
) -> Result<PartyContactView> {
    let view = party_contact_service(&state).update_party_contact(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询地址列表（敏感字段不进投影）。
pub async fn party_address_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<PartyAddressListParams>,
) -> Result<PageView<PartyAddressView>> {
    let page = party_address_service(&state).party_address_list(&actor, &id, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 创建地址（地址内容为明文入参，实体只保留指纹与密文）。
/// 返回新建地址的响应视图。
pub async fn party_address_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CreatePartyAddressRequest>,
) -> Result<PartyAddressView> {
    let view = party_address_service(&state).create_party_address(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 更新地址（仅生命周期字段）。
/// `req` 为更新请求（含期望版本）。
/// 返回更新后地址的响应视图。
pub async fn party_address_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePartyAddressRequest>,
) -> Result<PartyAddressView> {
    let view = party_address_service(&state).update_party_address(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 按请求条件查询税务资料列表。
pub async fn party_tax_profile_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<PartyTaxProfileListParams>,
) -> Result<PageView<PartyTaxProfileView>> {
    let page = party_tax_profile_service(&state).party_tax_profile_list(&actor, &id, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 创建税务资料。
/// 返回新建税务资料的响应视图。
pub async fn party_tax_profile_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CreatePartyTaxProfileRequest>,
) -> Result<PartyTaxProfileView> {
    let view = party_tax_profile_service(&state).create_party_tax_profile(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 更新税务资料（仅生命周期字段）。
/// `req` 为更新请求（含期望版本）。
/// 返回更新后税务资料的响应视图。
pub async fn party_tax_profile_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePartyTaxProfileRequest>,
) -> Result<PartyTaxProfileView> {
    let view = party_tax_profile_service(&state).update_party_tax_profile(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询银行账户列表（敏感字段不进投影）。
pub async fn party_bank_account_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<PartyBankAccountListParams>,
) -> Result<PageView<PartyBankAccountView>> {
    let page = party_bank_account_service(&state).party_bank_account_list(&actor, &id, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 创建银行账户（账号为明文入参，实体只保留指纹与密文）。
/// 返回新建银行账户的响应视图。
pub async fn party_bank_account_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CreatePartyBankAccountRequest>,
) -> Result<PartyBankAccountView> {
    let view = party_bank_account_service(&state).create_party_bank_account(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 更新银行账户（仅生命周期字段）。
/// `req` 为更新请求（含期望版本）。
/// 返回更新后银行账户的响应视图。
pub async fn party_bank_account_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePartyBankAccountRequest>,
) -> Result<PartyBankAccountView> {
    let view = party_bank_account_service(&state).update_party_bank_account(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

pub mod directory;

fn party_service(state: &HttpState) -> erp_party::PartyService {
    let app = state.application();
    erp_master_data::party_wiring::party_service(app.db(), app.authorization())
}

fn party_contact_service(state: &HttpState) -> erp_party::PartyContactService {
    let app = state.application();
    erp_master_data::party_wiring::party_contact_service(app.db(), app.sensitive_data(), app.authorization())
}

fn party_address_service(state: &HttpState) -> erp_party::PartyAddressService {
    let app = state.application();
    erp_master_data::party_wiring::party_address_service(app.db(), app.sensitive_data(), app.authorization())
}

fn party_bank_account_service(state: &HttpState) -> erp_party::PartyBankAccountService {
    let app = state.application();
    erp_master_data::party_wiring::party_bank_account_service(
        app.db(),
        app.sensitive_data(),
        app.authorization(),
    )
}

fn party_tax_profile_service(state: &HttpState) -> erp_party::PartyTaxProfileService {
    let app = state.application();
    erp_master_data::party_wiring::party_tax_profile_service(app.db(), app.authorization())
}
