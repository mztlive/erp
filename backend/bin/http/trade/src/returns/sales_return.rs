//! 销售退货与拒收处理 HTTP 协议适配。

use application_core::{AuditActor, PageView};
use axum::Extension;
use axum::extract::{Path, State};
use erp_flow_wiring::local_reverse_flow_ports;
use erp_http_core::http::extractor::{Json, Query};
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_procurement::PurchaseDataScope;
use erp_read_returns::returns_center::ReturnsReadService;
use erp_read_returns::returns_center::dto::{BatchCreateSalesReturnCasesView, SalesReturnCaseApprovalView};
use erp_returns::dto::{
    BatchCreateSalesReturnCasesRequest, CancelSalesReturnCaseApprovalRequest, CompleteSalesReturnCaseRequest,
    ConfirmSalesReturnCreditRequest, CreateSalesReturnCaseRequest, KeepSalesReturnInWarehouseRequest,
    ProcurementReturnSalesReturnCaseRequest, ReshipSalesReturnCaseRequest, SalesReturnCaseListParams,
    SalesReturnCaseView, SubmitSalesReturnCaseRequest, VoidSalesReturnCaseRequest,
    WaiveSupplierRecoveryRequest, WarehouseInspectSalesReturnRequest,
};
use erp_reverse_flow::reverse_flow::ReturnsProcess;

use super::http_error::Result;

/// 按请求条件查询销售退货/拒收处理单列表（带销售单范围隔离及展示字段补齐）。
pub async fn sales_return_case_list(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Query(params): Query<SalesReturnCaseListParams>,
) -> Result<PageView<SalesReturnCaseApprovalView>> {
    let page = ReturnsReadService::new(state.application().db(), state.application().authorization())
        .with_purchase_scope(PurchaseDataScope::shared(
            state.application().db(),
            state.application().authorization(),
        ))
        .sales_return_case_list(&params, &actor)
        .await?;

    Ok(ApiResponse::ok_with_data(page))
}

/// 查询销售退货/拒收处理单详情（处理单 + 明细行，带销售单范围隔离及展示字段补齐）。
/// 返回完整处理单视图。
pub async fn sales_return_case_detail(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<SalesReturnCaseApprovalView> {
    let view = ReturnsReadService::new(state.application().db(), state.application().authorization())
        .with_purchase_scope(PurchaseDataScope::shared(
            state.application().db(),
            state.application().authorization(),
        ))
        .sales_return_case_detail(&id, &actor)
        .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 建立销售退货/拒收处理单与明细行（跨集合事务），绑定 BPM 并按需直接提交审批。
/// 返回新建处理单视图。
pub async fn sales_return_case_create(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<CreateSalesReturnCaseRequest>,
) -> Result<SalesReturnCaseApprovalView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .create_sales_return_case(req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 按原采购来源原子拆分售后申请，并按请求送审。
pub async fn sales_return_case_create_batch(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Json(req): Json<BatchCreateSalesReturnCasesRequest>,
) -> Result<BatchCreateSalesReturnCasesView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .create_sales_return_cases_batch(req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 提交销售售后处理单至 BPM 审批。
pub async fn sales_return_case_submit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<SubmitSalesReturnCaseRequest>,
) -> Result<SalesReturnCaseApprovalView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .submit_sales_return_case(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 撤回审批中的销售售后处理单，回到草稿。
pub async fn sales_return_case_cancel_approval(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CancelSalesReturnCaseApprovalRequest>,
) -> Result<SalesReturnCaseApprovalView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .cancel_sales_return_case_approval(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 对「补发/重做」模式处理单执行一次补发或重做，并唤醒销售客户验收待办。
pub async fn sales_return_case_reship(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<ReshipSalesReturnCaseRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .reship_sales_return_case(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 仓储对「退公司仓」销售退货处理单执行质检验收并按合格可重新入库数量写退回入库流水。
pub async fn sales_return_case_warehouse_inspect(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<WarehouseInspectSalesReturnRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .warehouse_inspect_sales_return_case(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 确认退回公司仓的商品留仓自售。
pub async fn sales_return_case_keep_in_warehouse(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<KeepSalesReturnInWarehouseRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .keep_sales_return_in_warehouse(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 确认少收差异并过账销售退货红字应收。
pub async fn sales_return_case_confirm_credit(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<ConfirmSalesReturnCreditRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .confirm_sales_return_credit(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 确认销售异常/退货处理单结案。
pub async fn sales_return_case_complete(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<CompleteSalesReturnCaseRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .complete_sales_return_case(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 作废尚未执行的销售异常/退货处理单并释放原履约批次可验收数量。
pub async fn sales_return_case_void(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<VoidSalesReturnCaseRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .void_sales_return_case(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 确认无实物退回售后单免向供应商追偿（内部承担）。
pub async fn sales_return_case_waive_supplier_recovery(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<WaiveSupplierRecoveryRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .waive_supplier_recovery(&id, req, &actor)
    .await?;

    Ok(ApiResponse::ok_with_data(view))
}

/// 采购负责人凭开放直退或补发执行待办将售后单异常退回给销售，并发送站内提醒。
pub async fn sales_return_case_procurement_return(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<ProcurementReturnSalesReturnCaseRequest>,
) -> Result<SalesReturnCaseView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .procurement_return_sales_return_case(&id, req, &actor)
    .await?;

    erp_app::wiring::notification::notify_sales_return_procurement_return(state.application(), &view, &actor)
        .await;

    Ok(ApiResponse::ok_with_data(view))
}
