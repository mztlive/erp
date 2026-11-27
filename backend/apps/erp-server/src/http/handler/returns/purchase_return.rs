//! 采购退货 HTTP 协议适配。

use application_core::AuditActor;
use axum::Extension;
use axum::extract::{Path, State};
use erp_procurement::PurchaseDataScope;
use erp_procurement::entity::purchase_order::ReturnSettlementDecision;
use erp_read_models::returns_center::dto::{PurchaseReturnOrderListParams, PurchaseReturnOrderView};
use erp_read_models::returns_center::{PurchaseReturnListView, ReturnsReadService};
use erp_returns::dto::{
    CancelPurchaseReturnOrderApprovalRequest, CompletePurchaseReturnOrderRequest,
    ConfirmSalesDirectReturnRequest, CreatePurchaseReturnOrderRequest, OutboundPurchaseReturnOrderRequest,
    SubmitPurchaseReturnOrderRequest, VoidPurchaseReturnOrderRequest,
};
use erp_returns::entity::returns::DirectReturnRequest;
use erp_reverse_flow::reverse_flow::ReturnsProcess;

use crate::http::errors::Result;
use crate::http::extractor::{Json, Query};
use crate::http::response::ApiResponse;
use crate::http::state::HttpState;
use crate::wiring::{local_reverse_flow_ports, reverse_flow_ports};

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

/// 登记已核实的客户直退，保留原采购和发货记录。
/// 采购退货单身份。
/// 权限、版本、数量或凭据不满足时拒绝。
pub async fn purchase_direct_return_confirm(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(req): Json<DirectReturnRequest>,
) -> Result<String> {
    let result = ReturnsProcess::new(
        state.application().db(),
        reverse_flow_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .confirm_direct_return(&id, req, &actor)
    .await?;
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

/// 同步已有直退的财务责任交接。
/// 同步成功。
/// 无权处理采购或责任配置缺失时拒绝。
pub async fn purchase_return_finance_sync(
    State(state): State<HttpState>,
    Extension(actor): Extension<AuditActor>,
    Path(id): Path<String>,
    Json(decision): Json<ReturnSettlementDecision>,
) -> Result<()> {
    ReturnsProcess::new(
        state.application().db(),
        reverse_flow_ports(
            state.application().db(),
            state.application().rbac(),
            state.application().authorization(),
        ),
    )
    .reconcile_return_finance(&id, decision, &actor)
    .await?;
    Ok(ApiResponse::ok_with_data(()))
}

#[cfg(test)]
mod direct_return_body_tests {
    use erp_returns::entity::returns::DirectReturnRequest;
    use serde_json::json;

    #[test]
    fn settlement_body_requires_supplier_evidence_and_conserves_amounts() {
        use std::str::FromStr;

        use erp_core::money::Amount;

        use super::ReturnSettlementDecision;
        let body = json!({"idempotency_key":"decision", "sales_revision_id":"r2", "target_gross":"1000", "refund_amount":"75", "credit_amount":"100", "supplier_confirmation":"供应商确认退款 75、留抵 100"});
        let target = Amount::from_str("1000").unwrap();
        let excess = Amount::from_str("175").unwrap();
        serde_json::from_value::<ReturnSettlementDecision>(body.clone())
            .unwrap()
            .validate("r2", target, excess)
            .unwrap();
        for (key, value) in [
            ("supplier_confirmation", json!("")),
            ("credit_amount", json!("101")),
            ("sales_revision_id", json!("r1")),
        ] {
            let mut invalid = body.clone();
            invalid[key] = value;
            assert!(
                serde_json::from_value::<ReturnSettlementDecision>(invalid)
                    .unwrap()
                    .validate("r2", target, excess)
                    .is_err()
            );
        }
        let mut invalid = body;
        invalid["owner_user_id"] = json!("cannot-assign-finance");
        assert!(serde_json::from_value::<ReturnSettlementDecision>(invalid).is_err());
    }

    #[test]
    fn actual_receipt_body_requires_version_evidence_and_positive_unique_lines() {
        let body = json!({
            "expected_version": 7,
            "idempotency_key": "12345678-1234-1234-1234-123456789abc",
            "reason": "销售减量",
            "receipt_reference": "供应商收货回单 1",
            "lines": [{ "purchase_line_id": "line-1", "quantity": "27" }]
        });
        let request: DirectReturnRequest = serde_json::from_value(body.clone()).unwrap();
        request.validate().unwrap();
        let mut invalid = body.clone();
        invalid["lines"][0]["quantity"] = json!("0");
        assert!(serde_json::from_value::<DirectReturnRequest>(invalid).unwrap().validate().is_err());
        let mut invalid = body.clone();
        invalid["receipt_reference"] = json!("");
        assert!(serde_json::from_value::<DirectReturnRequest>(invalid).unwrap().validate().is_err());
        let mut invalid = body.clone();
        invalid.as_object_mut().unwrap().remove("expected_version");
        assert!(serde_json::from_value::<DirectReturnRequest>(invalid).is_err());
        let mut invalid = body;
        invalid["supplier_id"] = json!("client-must-not-replace-supplier");
        assert!(serde_json::from_value::<DirectReturnRequest>(invalid).is_err());
    }
}
