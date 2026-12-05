//! 域 D08 `customer` 的 HTTP handler。
//!
//! Handler 只做协议适配：`Validate`（DTO 内联）→ Service 调用 → `ApiResponse`，
//! 直接复用 `erp_customer` 的 DTO，禁止重复定义同构类型、禁止直连数据库。

pub mod import;

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_customer::{
    CreateCustomerRequest, CustomerAssignmentListParams, CustomerAssignmentRequest, CustomerAssignmentView,
    CustomerDetailView, CustomerListParams, CustomerListView, CustomerProfileDetailView,
    CustomerProfileMutationView, CustomerScope, CustomerSensitiveRevealView, CustomerView, PageView,
    RevealCustomerSensitiveRequest, SaveCustomerProfileRequest, UpdateCustomerRequest,
};
use erp_finance_posting::wiring::funds_access;
use erp_http_core::http::errors::{Error, Result};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_master_data::contract_wiring::contract_access;
use erp_master_data::customer_wiring::{customer_access, scoped_customer_assignment_service};
use erp_master_data::{CustomerProfileProcess, delete_customer};
use erp_read_customer::customer_center::profile::CustomerProfileReadService;
use erp_read_customer::{CustomerCenterReadService, CustomerCenterRelatedView, CustomerReadService};
use erp_read_finance::finance::funds_scope::CustomerCenterReceivableView;

fn profile_process(state: &HttpState) -> CustomerProfileProcess {
    let app = state.application();
    CustomerProfileProcess::scoped(app.db(), app.sensitive_data(), app.authorization())
}

/// 接收完整客户建档请求并交由主数据 Process 原子写入，而不是从 HTTP 分别保存各部分资料。
pub async fn customer_profile_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<SaveCustomerProfileRequest>,
) -> Result<CustomerProfileMutationView> {
    let view = profile_process(&state).create(req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 以路径客户 ID 和完整资料进入主数据修订流程，在同一次业务写入中保存这次档案变更。
pub async fn customer_profile_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<SaveCustomerProfileRequest>,
) -> Result<CustomerProfileMutationView> {
    let view = profile_process(&state).update(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 打开客户资料页时读取完整档案，由资料读模型按当前权限剪裁从属数据和可执行动作。
pub async fn customer_profile_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<CustomerProfileDetailView> {
    let app = state.application();
    let authorization = app.authorization();
    let view = CustomerProfileReadService::new(
        app.db(),
        app.sensitive_data(),
        customer_access(app.db(), authorization.clone()),
        authorization,
    )
    .detail(&id, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 为客户中心加载近期合同和销售摘要及跨页指标，请求使用同一客户、合同和销售授权组合。
pub async fn customer_center_related(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<CustomerCenterRelatedView> {
    let view = CustomerCenterReadService::new(
        state.application().db(),
        state.application().authorization(),
        contract_access(state.application().db(), state.application().authorization()),
        customer_access(state.application().db(), state.application().authorization()),
    )
    .related(&id, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 在客户中心展示应收概况时，将当前客户与认证身份交给读模型汇总跨应收账户的定点金额。
pub async fn customer_center_receivable(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<CustomerCenterReceivableView> {
    let app = state.application();
    let view = funds_access(app.db(), app.authorization())
        .customer_receivable(customer_access(app.db(), app.authorization()), &id, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 客户建档或更新结果待确认时，按原幂等键读取已成功命令的结果，不重放资料写入。
pub async fn customer_profile_command_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(idempotency_key): Path<String>,
) -> Result<Option<CustomerProfileMutationView>> {
    let view = profile_process(&state).command_result(&idempotency_key, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 需要查看客户敏感字段原值时，用短时令牌向主数据流程请求单字段揭示；该流程同时校验客户范围、详情和揭示资格。
pub async fn customer_sensitive_reveal(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<RevealCustomerSensitiveRequest>,
) -> Result<CustomerSensitiveRevealView> {
    let view = profile_process(&state).reveal_sensitive(req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 按请求条件查询客户列表。
/// `query` 为分页与筛选参数（`keyword`/`party_id`/`status` 扁平传递）。
/// 返回带范围版本的分页视图，不附带负责销售候选。
///
/// 负责销售筛选只收窄客户。行负责人姓名来自当前页归属，不由此接口产生候选。
pub async fn customer_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<CustomerListParams>,
) -> Result<CustomerListView> {
    reject_all_authorized_on_regular_list(params.scope)?;
    let page = CustomerReadService::new(state.application().db(), state.application().authorization())
        .customer_list(&params, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 为需要超出个人归属的客户查询使用 `all_authorized`，只放宽归属收窄，不放宽业务权限。复用常规客户列表响应，不在这里生成负责销售候选或人员全集。
pub async fn customer_all_authorized_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(mut params): Query<CustomerListParams>,
) -> Result<CustomerListView> {
    params.scope = CustomerScope::AllAuthorized;
    let page = CustomerReadService::new(state.application().db(), state.application().authorization())
        .customer_list(&params, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 查询可用于开展新业务的启用客户，由客户域执行当前范围授权。
pub async fn customer_options(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<CustomerListParams>,
) -> Result<CustomerListView> {
    let page = CustomerReadService::new(state.application().db(), state.application().authorization())
        .customer_options(params, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 创建客户（同事务建立客户角色 + 首条 OWNER 归属）。
/// 返回新建客户角色的响应视图。
pub async fn customer_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreateCustomerRequest>,
) -> Result<CustomerView> {
    let view = customer_service(&state).create_customer(req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 查询客户详情（客户 + 主体身份 + 当前生效 OWNER）。
/// 返回客户详情视图。
pub async fn customer_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<CustomerDetailView> {
    let view = CustomerReadService::new(state.application().db(), state.application().authorization())
        .customer_detail(&id, &actor)
        .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 更新客户角色（乐观锁）。
/// `req` 为更新请求（含期望版本）。
/// 返回更新后客户角色的响应视图。
pub async fn customer_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdateCustomerRequest>,
) -> Result<CustomerView> {
    let view = customer_service(&state).update_customer(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 软删除客户角色。
pub async fn customer_delete(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<()> {
    delete_customer(
        state.application().db(),
        customer_access(state.application().db(), state.application().authorization()),
        id,
        actor,
    )
    .await?;
    Ok(ApiResponse::ok())
}

/// 按请求条件查询客户归属列表。
pub async fn customer_assignment_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Query(params): Query<CustomerAssignmentListParams>,
) -> Result<PageView<CustomerAssignmentView>> {
    let page = assignment_service(&state).customer_assignment_list(&actor, &id, &params).await?;
    Ok(ApiResponse::ok_with_data(page))
}

/// 调整客户归属（Assign 建立新归属并结束重叠旧归属；End 提前结束有效期）。
/// 返回本次变更涉及的归属行。
pub async fn customer_assignment_apply(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CustomerAssignmentRequest>,
) -> Result<Vec<CustomerAssignmentView>> {
    let views = assignment_service(&state).apply_assignment(&id, req, &actor).await?;
    Ok(ApiResponse::ok_with_data(views))
}

// 常规列表拒绝全量授权口径，避免只凭 `customer:list` 绕过专用入口。
// 非 `all_authorized` 时成功。
// 常规入口携带全量授权时返回校验错误。
//
// 全部有权客户必须走 `customer_scope:detail` 专用入口。
fn reject_all_authorized_on_regular_list(scope: CustomerScope) -> std::result::Result<(), Error> {
    if scope == CustomerScope::AllAuthorized {
        return Err(Error::use_authorized_customer_search());
    }
    Ok(())
}

fn customer_service(state: &HttpState) -> erp_customer::CustomerService {
    let app = state.application();
    erp_master_data::customer_wiring::scoped_customer_service(app.db(), app.authorization())
}

fn assignment_service(state: &HttpState) -> erp_customer::CustomerAssignmentService {
    let app = state.application();
    scoped_customer_assignment_service(app.db(), app.authorization())
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::extract::FromRequest;
    use axum::http::{Request, StatusCode, Uri};
    use erp_customer::{CustomerProfileOperation, Error as CustomerError};
    use erp_http_core::http::extractor::Query;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn customer_profile_http_requires_explicit_boolean_reuse_consent() {
        let body = json!({
            "idempotency_key": "customer-http-reuse", "legal_name": "已有供应商",
            "effective_from": "2026-10-21", "change_reason": "建立客户角色"
        });
        for consent in [None, Some(json!(false)), Some(json!(true)), Some(json!("true"))] {
            let mut payload = body.clone();
            if let Some(value) = &consent {
                payload["reuse_existing_party"] = value.clone();
            }
            let request = Request::builder()
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap();
            let decoded = Json::<SaveCustomerProfileRequest>::from_request(request, &()).await;
            if consent == Some(json!("true")) {
                assert_eq!(decoded.unwrap_err().status(), StatusCode::UNPROCESSABLE_ENTITY);
                continue;
            }
            let Json(mut request) = decoded.unwrap();
            assert_eq!(request.reuse_existing_party, consent == Some(json!(true)));
            assert!(request.validate_structure(CustomerProfileOperation::Create).is_ok());
            if request.reuse_existing_party {
                request.expected_customer_version = Some(1);
                request.expected_party_version = Some(1);
                assert!(matches!(
                    request.validate_structure(CustomerProfileOperation::Update),
                    Err(CustomerError::ValidationError(_))
                ));
            }
        }
    }

    // 客户 Query 解码必须消费范围版本与组织筛选，并拒绝旧姓名参数。
    //
    // 未知参数不得被忽略后返回全部客户。
    #[test]
    fn customer_scope_version_and_org_filters_decode_from_url() {
        let uri: Uri = "/?page=2&page_size=25&scope_version=v1&owner_user_ids=a,b&org_unit_ids=org-1&include_descendants=true"
            .parse()
            .unwrap();
        let Query(params) = Query::<CustomerListParams>::try_from_uri(&uri).unwrap();
        assert_eq!(params.page, Some(2));
        assert_eq!(params.scope_version.as_deref(), Some("v1"));
        assert!(params.owner_user_ids.is_some());
        assert_eq!(params.org_unit_ids.unwrap().as_slice(), &["org-1".to_string()]);
        assert_eq!(params.include_descendants, Some(true));
        let legacy: Uri = "/?owner=张三".parse().unwrap();
        assert!(Query::<CustomerListParams>::try_from_uri(&legacy).is_err());
    }

    // 常规列表不得接受 all_authorized，专用入口才覆盖该口径。
    //
    // 组织范围内账号不能靠常规列表看到全部有权客户。
    #[test]
    fn regular_list_rejects_all_authorized_scope() {
        assert!(reject_all_authorized_on_regular_list(CustomerScope::Mine).is_ok());
        assert!(reject_all_authorized_on_regular_list(CustomerScope::Collaborating).is_ok());
        assert!(reject_all_authorized_on_regular_list(CustomerScope::Assigned).is_ok());
        assert!(reject_all_authorized_on_regular_list(CustomerScope::AllAuthorized).is_err());
    }
}
