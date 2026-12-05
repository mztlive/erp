//! 域 D14 `sales_review` 的 HTTP handler。
//!
//! 仅保留销售变更单生命周期。卡券专用审批、采购确认与低毛利入口已删除。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_order_to_cash::sales_change::SalesChangeProcess;
use erp_order_to_cash::wiring::sales_services;
use erp_read_sales_order::sales_center::review::{
    SalesChangeListView, SalesChangeOrderDetailView, SalesChangeReadService,
};
use erp_sales::dto::sales_review::{
    CancelSalesChangeApprovalRequest, CreateSalesChangeOrderRequest, SalesChangeDraftView,
    SalesChangeOrderListParams, SaveSalesChangeDraftRequest, SubmitSalesChangeRequest,
    VoidSalesChangeOrderRequest,
};

fn read_service(state: &HttpState) -> SalesChangeReadService {
    let app = state.application();
    SalesChangeReadService::new(app.db(), app.authorization())
}

/// 读取原变更可修改内容。
/// 返回完整目标草稿与版本。
/// 无权限、状态非法或缺单时拒绝。
pub async fn sales_change_draft(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SalesChangeDraftView> {
    Ok(ApiResponse::ok_with_data(
        SalesChangeProcess::new(
            state.application().db(),
            state.application().authorization(),
            sales_services(
                state.application().db(),
                state.application().rbac(),
                state.application().authorization(),
            ),
        )
        .draft(&id, &actor)
        .await?,
    ))
}

/// 保存原变更可修改内容。
/// 返回保存后的目标草稿。
/// 无权限、版本变化、状态非法或输入不成立时拒绝。
pub async fn sales_change_save_draft(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(request): Json<SaveSalesChangeDraftRequest>,
) -> Result<SalesChangeDraftView> {
    Ok(ApiResponse::ok_with_data(
        SalesChangeProcess::new(
            state.application().db(),
            state.application().authorization(),
            sales_services(
                state.application().db(),
                state.application().rbac(),
                state.application().authorization(),
            ),
        )
        .save_draft(&id, request, &actor)
        .await?,
    ))
}

/// 查询销售变更单列表（W05 变更轨）。
/// `query` 为分页与筛选参数（`sales_order_id`/`status` 扁平传递，含跨页 `scope_version`）。
/// 返回带范围版本的分页视图。
/// 无动作权限、范围变化、筛选非法或仓储失败时拒绝。
///
/// 沿来源销售单责任接入；缺范围返回空集并标记 `no_scope`。
pub async fn sales_change_order_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<SalesChangeOrderListParams>,
) -> Result<SalesChangeListView> {
    let page = read_service(&state).sales_change_order_list(&params, &actor).await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询销售变更单详情。
/// 无动作权限、不可见或不存在时拒绝。
///
/// 列表已授权不能作为详情凭证；沿来源销售单 detail 动作重验。
pub async fn sales_change_order_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SalesChangeOrderDetailView> {
    let view = read_service(&state).sales_change_order_detail(&id, &actor).await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 创建销售变更单（草稿 + 变更工作副本原子形成）。
/// `req` 为创建请求（含变更类型、原因与目标草稿）。
/// 返回变更单详情视图。
pub async fn sales_change_order_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreateSalesChangeOrderRequest>,
) -> Result<SalesChangeOrderDetailView> {
    let view = SalesChangeProcess::new(
        state.application().db(),
        state.application().authorization(),
        sales_services(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .create_sales_change_order(req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 提交销售变更并启动统一审批。客户端不得选择定义或审批人。
/// `req` 为提交请求（含期望版本与幂等键）。
/// 返回变更单详情视图。
pub async fn sales_change_order_submit_impact(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<SubmitSalesChangeRequest>,
) -> Result<SalesChangeOrderDetailView> {
    let view = SalesChangeProcess::new(
        state.application().db(),
        state.application().authorization(),
        sales_services(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .submit_sales_change(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 作废销售变更单（仅草稿态，乐观锁）。
/// `req` 为作废请求（含期望版本）。
/// 返回变更单详情视图。
pub async fn sales_change_order_void(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<VoidSalesChangeOrderRequest>,
) -> Result<SalesChangeOrderDetailView> {
    let view = SalesChangeProcess::new(
        state.application().db(),
        state.application().authorization(),
        sales_services(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .void_sales_change(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 撤回尚未最终通过的销售变更审批，回到可修正草稿。
/// `req` 为撤回请求（原因必填）。
/// 返回变更单详情视图。
pub async fn sales_change_order_cancel_approval(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CancelSalesChangeApprovalRequest>,
) -> Result<SalesChangeOrderDetailView> {
    let view = SalesChangeProcess::new(
        state.application().db(),
        state.application().authorization(),
        sales_services(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .cancel_approval(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}
