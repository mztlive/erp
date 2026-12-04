//! 采购退货 HTTP 协议适配。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_flow_wiring::{local_reverse_flow_ports, reverse_flow_ports};
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_procurement::PurchaseDataScope;
use erp_read_returns::returns_center::dto::{PurchaseReturnOrderListParams, PurchaseReturnOrderView};
use erp_read_returns::returns_center::{PurchaseReturnListView, ReturnsReadService};
use erp_returns::dto::{
    CancelPurchaseReturnOrderApprovalRequest, CompletePurchaseReturnOrderRequest,
    ConfirmSalesDirectReturnRequest, CreatePurchaseReturnOrderRequest, OutboundPurchaseReturnOrderRequest,
    SubmitPurchaseReturnOrderRequest, VoidPurchaseReturnOrderRequest,
};
use erp_reverse_flow::reverse_flow::ReturnsProcess;

use super::http_error::Result;

/// 按请求条件查询采购退货单列表。
/// `query` 为分页与筛选参数（扁平传递，含跨页 `scope_version`）。
/// 返回带范围版本的分页视图。
/// 无动作权限、范围变化、筛选非法或仓储失败时拒绝。
///
/// 沿来源采购单责任接入；缺范围返回空集并标记 `no_scope`。
pub async fn purchase_return_order_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<PurchaseReturnOrderListParams>,
) -> Result<PurchaseReturnListView> {
    let page = ReturnsReadService::new(state.application().db(), state.application().authorization())
        .with_purchase_scope(PurchaseDataScope::shared(
            state.application().db(),
            state.application().authorization(),
        ))
        .purchase_return_order_list(&params, &actor)
        .await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询采购退货单详情（退货单 + 明细行）。
/// 返回完整退货单视图。
/// 无动作权限、不可见或不存在时拒绝。
///
/// 列表已授权不能作为详情凭证；沿来源采购单 detail 动作重验。
pub async fn purchase_return_order_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsReadService::new(state.application().db(), state.application().authorization())
        .with_purchase_scope(PurchaseDataScope::shared(
            state.application().db(),
            state.application().authorization(),
        ))
        .purchase_return_order_detail(&id, &actor)
        .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 建立采购退货单与明细行（跨集合事务）。
/// 返回新建退货单视图。
pub async fn purchase_return_order_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreatePurchaseReturnOrderRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .create_purchase_return_order(req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 提交采购退货单至 BPM 审批。
pub async fn purchase_return_order_submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<SubmitPurchaseReturnOrderRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .submit_purchase_return_order(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 撤回审批中的采购退货单，回到草稿。
pub async fn purchase_return_order_cancel_approval(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CancelPurchaseReturnOrderApprovalRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .cancel_purchase_return_order_approval(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 仓储执行公司仓采购退货出库，扣减仓库可用库存并写入采购退货出库流水、成本冲减及财务联动。
pub async fn purchase_return_order_outbound(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<OutboundPurchaseReturnOrderRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        reverse_flow_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .outbound_purchase_return_order(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 确认采购退货单结案。
pub async fn purchase_return_order_complete(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CompletePurchaseReturnOrderRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        reverse_flow_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .complete_purchase_return_order(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 作废尚未出库的采购退货单并关闭其待办任务。
pub async fn purchase_return_order_void(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<VoidPurchaseReturnOrderRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .void_purchase_return_order(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 历史直退入口已停写。
pub async fn purchase_direct_return_confirm() -> Result<String> {
    let result = ReturnsProcess::reject_legacy_direct_return()?;
    Ok(ApiResponse::ok_with_data(result))
}

/// 按采购待办为原售后单确认供应商已收货。
pub async fn sales_direct_return_confirm(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<ConfirmSalesDirectReturnRequest>,
) -> Result<String> {
    let result = ReturnsProcess::new(
        state.application().db(),
        reverse_flow_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .confirm_sales_direct_return(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(result))
}

/// 按应付超额同步采购退货财务待办及付款安排。
pub async fn purchase_return_finance_sync(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<()> {
    ReturnsProcess::new(
        state.application().db(),
        reverse_flow_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .reconcile_return_finance(&id, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(()))
}
