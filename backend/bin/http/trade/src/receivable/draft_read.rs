//! 原回款编辑字段读取，沿用 submit 静态资格与完整资金来源授权。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_finance_posting::finance_posting::receivable::ReceivableProcess;
use erp_finance_posting::wiring::receivable_posting_ports;
use erp_http_core::http::errors::Result;
use erp_http_core::http::response::ApiResponse;
use erp_http_core::http::state::HttpState;
use erp_read_finance::finance::dto::CustomerReceiptView;

/// 读取原登记人的完整回款，保留真实状态供未知提交确认。
/// 返回未裁剪的实际字段、版本、审批与拟核销分配；只有 Draft 可编辑。
/// 当前身份、submit 权限、完整来源或原登记人校验不通过时拒绝。
pub async fn customer_receipt_draft(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
) -> Result<CustomerReceiptView> {
    let view = ReceivableProcess::new(
        state.application().db(),
        receivable_posting_ports(
            state.application().db(),
            state.application().authorization(),
            state.application().return_finance(),
        ),
    )
    .customer_receipt_draft(&id, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(view))
}
