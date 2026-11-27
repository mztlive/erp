//! 退款、冲正与退货单草稿的可编辑字段合同。

use erp_core::common::time::Instant;
use erp_core::ids::FileAssetId;
use erp_core::money::Amount;
use serde::{Deserialize, Serialize};
use validator::Validate;

use super::requests::{CreatePurchaseReturnLineRequest, CreateSalesReturnLineRequest};
use crate::entity::returns::{
    CaseType, CustomerRefundUpdate, PaymentReversalUpdate, ReceiptReversalUpdate, ResolutionMode, ReturnMode,
    ReturnRoute, SupplierRefundUpdate,
};

/// 编辑客户/供应商退款、回款/付款冲正的原单草稿。
///
/// 单号、原资金来源、创建人、经办人、复核人和发生时间均不允许变更。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct UpdateFinancialReturnRequest {
    /// 当前原单的乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub version: u64,
    /// 退款或冲正金额；省略保持原值。
    pub amount: Option<Amount>,
    /// 原因代码；省略保持原值，空字符串清除。
    pub reason_code: Option<String>,
    /// 原因说明；省略保持原值，提供时必须非空。
    pub reason_text: Option<String>,
}

/// 编辑草稿或已驳回状态的销售退货/售后处理单。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct UpdateSalesReturnCaseDraftRequest {
    /// 期望的处理单乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 异常/处理类型（可选）。
    #[serde(default)]
    pub case_type: Option<CaseType>,
    /// 处置方式（可选）。
    #[serde(default)]
    pub resolution_mode: Option<ResolutionMode>,
    /// 退货路线（可选）。
    #[serde(default)]
    pub return_route: Option<ReturnRoute>,
    /// 原因说明（可选）。
    #[serde(default)]
    pub reason: Option<String>,
    /// 发现时间（可选）。
    #[serde(default)]
    pub discovered_at: Option<Instant>,
    /// 异常凭证附件（可选，传入时整表替换）。
    #[serde(default)]
    pub evidence_attachment_ids: Option<Vec<FileAssetId>>,
    /// 拟红字冲减/退款含税总额（可选）。
    #[serde(default)]
    pub credit_amount: Option<Amount>,
    /// 金额调整说明（可选）。
    #[serde(default)]
    #[validate(length(max = 500, message = "金额调整说明不能超过500个字符"))]
    pub amount_adjustment_reason: Option<String>,
    /// 替换明细行（可选；传入时整表替换，1–200 行）。
    #[serde(default)]
    #[validate(length(min = 1, max = 200, message = "明细行数必须在1-200之间"))]
    pub lines: Option<Vec<CreateSalesReturnLineRequest>>,
    /// 可选幂等标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

/// 编辑草稿或已驳回状态的采购退货单。
#[derive(Debug, Clone, Serialize, Deserialize, Validate)]
#[serde(deny_unknown_fields)]
pub struct UpdatePurchaseReturnOrderDraftRequest {
    /// 期望的采购退货单乐观锁版本。
    #[validate(range(min = 1, message = "单据或资料版本无效，请刷新当前页面后再试"))]
    pub expected_version: u64,
    /// 退货模式（可选）。
    #[serde(default)]
    pub return_mode: Option<ReturnMode>,
    /// 拟红字应付冲减含税总额（可选）。
    #[serde(default)]
    pub debit_amount: Option<Amount>,
    /// 金额调整说明（可选）。
    #[serde(default)]
    #[validate(length(max = 500, message = "金额调整说明不能超过500个字符"))]
    pub amount_adjustment_reason: Option<String>,
    /// 供应商退货确认凭据（可选）。
    #[serde(default)]
    #[validate(length(max = 500, message = "供应商确认凭据不能超过500个字符"))]
    pub supplier_confirmation: Option<String>,
    /// 替换明细行（可选；传入时整表替换，1–200 行）。
    #[serde(default)]
    #[validate(length(min = 1, max = 200, message = "明细行数必须在1-200之间"))]
    pub lines: Option<Vec<CreatePurchaseReturnLineRequest>>,
    /// 可选幂等标识。
    #[serde(default)]
    #[validate(length(min = 1, max = 128, message = "提交标识长度须在 1-128 之间"))]
    pub idempotency_key: Option<String>,
}

impl From<UpdateFinancialReturnRequest> for CustomerRefundUpdate {
    // 将请求的可编辑字段映射为客户退款更新数据。
    fn from(value: UpdateFinancialReturnRequest) -> Self {
        Self {
            amount: value.amount,
            reason_code: value.reason_code,
            reason_text: value.reason_text,
            evidence_attachment_id: None,
        }
    }
}

impl From<UpdateFinancialReturnRequest> for SupplierRefundUpdate {
    // 将请求的可编辑字段映射为供应商退款更新数据。
    fn from(value: UpdateFinancialReturnRequest) -> Self {
        Self {
            amount: value.amount,
            reason_code: value.reason_code,
            reason_text: value.reason_text,
            evidence_attachment_id: None,
        }
    }
}

impl From<UpdateFinancialReturnRequest> for ReceiptReversalUpdate {
    // 将请求的可编辑字段映射为回款冲正更新数据。
    fn from(value: UpdateFinancialReturnRequest) -> Self {
        Self {
            amount: value.amount,
            reason_code: value.reason_code,
            reason_text: value.reason_text,
            evidence_attachment_id: None,
        }
    }
}

impl From<UpdateFinancialReturnRequest> for PaymentReversalUpdate {
    // 将请求的可编辑字段映射为付款冲正更新数据。
    fn from(value: UpdateFinancialReturnRequest) -> Self {
        Self {
            amount: value.amount,
            reason_code: value.reason_code,
            reason_text: value.reason_text,
            evidence_attachment_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use validator::Validate;

    use super::UpdateFinancialReturnRequest;
    use crate::entity::returns::CustomerRefundUpdate;

    // 验证编辑合同只接受现有可变字段与非零版本。
    #[test]
    fn edit_request_rejects_fixed_fields_and_maps_mutable_fields() {
        let valid = json!({"version": 2, "amount": "20", "reason_text": "更正退款金额"});
        let request: UpdateFinancialReturnRequest = serde_json::from_value(valid.clone()).unwrap();
        request.validate().unwrap();
        let update = CustomerRefundUpdate::from(request);
        assert_eq!(update.amount.unwrap().to_string(), "20");
        assert_eq!(update.reason_text.as_deref(), Some("更正退款金额"));

        for key in [
            "refund_no",
            "original_receipt_id",
            "handled_by",
            "reviewed_by",
            "occurred_at",
            "evidence_attachment_id",
        ] {
            let mut forged = valid.clone();
            forged[key] = json!("forged");
            assert!(serde_json::from_value::<UpdateFinancialReturnRequest>(forged).is_err());
        }

        let invalid: UpdateFinancialReturnRequest = serde_json::from_value(json!({"version": 0})).unwrap();
        assert!(invalid.validate().is_err());
    }
}
