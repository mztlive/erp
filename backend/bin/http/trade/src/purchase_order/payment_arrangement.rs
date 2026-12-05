//! 采购付款安排的协议适配，不直接读写业务集合。
use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_http_core::http::errors::Result;
use erp_http_core::http::extractor::Json;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_procure_to_pay::procure_to_pay::{PurchaseOrderProcess, SchedulePaymentFollowUp};
use erp_procure_to_pay::wiring::purchase_ports;
use erp_read_purchase::purchase_center::payment_arrangement::PaymentArrangementView;

use super::purchase_reads;

/// 查询当前采购的下一步付款安排。
/// 当前余额、关联申请与跟进日期。
/// 无来源读取资格或数据读取失败时拒绝。
pub async fn payment_arrangement(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<PaymentArrangementView> {
    Ok(ApiResponse::ok_with_data(purchase_reads(&state).payment_arrangement(&actor, &id).await?))
}
/// 保存采购付款跟进日期。
/// 保存成功响应。
/// 无付款申请权限、非任务负责人、版本冲突或日期非法时拒绝。
pub async fn schedule_payment_follow_up(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<SchedulePaymentFollowUp>,
) -> Result<()> {
    PurchaseOrderProcess::new(
        state.application().db(),
        state.application().authorization(),
        purchase_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .schedule_payment_follow_up(&id, req, &actor)
    .await?;
    Ok(ApiResponse::ok())
}
