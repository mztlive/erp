//! 财务驳回原单的草稿编辑 HTTP 适配；沿用本单 submit 静态资格。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_flow_wiring::local_reverse_flow_ports;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_returns::returns_center::dto::{
    CustomerRefundView, PaymentReversalView, PurchaseReturnOrderView, ReceiptReversalView,
    SalesReturnCaseApprovalView, SupplierRefundView,
};
use erp_returns::dto::{
    UpdateFinancialReturnRequest, UpdatePurchaseReturnOrderDraftRequest, UpdateSalesReturnCaseDraftRequest,
};
use erp_reverse_flow::reverse_flow::ReturnsProcess;

use super::http_error::Result;

/// 保存原财务单据的草稿字段；服务端校验原经办人、状态、版本及完整资金源。
/// 返回原单当前详情，含保存后的乐观锁版本。
/// 无资格、非原经办人、非草稿、版本变化或非法字段时返回对应错误。
pub async fn customer_refund_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdateFinancialReturnRequest>,
) -> Result<CustomerRefundView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .update_customer_refund(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存原财务单据的草稿字段；服务端校验原经办人、状态、版本及完整资金源。
/// 返回原单当前详情，含保存后的乐观锁版本。
/// 无资格、非原经办人、非草稿、版本变化或非法字段时返回对应错误。
pub async fn supplier_refund_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdateFinancialReturnRequest>,
) -> Result<SupplierRefundView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .update_supplier_refund(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存原财务单据的草稿字段；服务端校验原经办人、状态、版本及完整资金源。
/// 返回原单当前详情，含保存后的乐观锁版本。
/// 无资格、非原经办人、非草稿、版本变化或非法字段时返回对应错误。
pub async fn receipt_reversal_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdateFinancialReturnRequest>,
) -> Result<ReceiptReversalView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .update_receipt_reversal(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存原财务单据的草稿字段；服务端校验原经办人、状态、版本及完整资金源。
/// 返回原单当前详情，含保存后的乐观锁版本。
/// 无资格、非原经办人、非草稿、版本变化或非法字段时返回对应错误。
pub async fn payment_reversal_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdateFinancialReturnRequest>,
) -> Result<PaymentReversalView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .update_payment_reversal(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存草稿/已驳回状态的销售售后处理单，重算拟冲减总额。
pub async fn sales_return_case_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdateSalesReturnCaseDraftRequest>,
) -> Result<SalesReturnCaseApprovalView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .update_sales_return_case_draft(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}

/// 保存草稿/已驳回状态的采购退货单，重算拟应付冲减总额。
pub async fn purchase_return_order_update(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<UpdatePurchaseReturnOrderDraftRequest>,
) -> Result<PurchaseReturnOrderView> {
    let view = ReturnsProcess::new(
        state.application().db(),
        local_reverse_flow_ports(state.application().db(), state.application().authorization()),
    )
    .update_purchase_return_order_draft(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}
