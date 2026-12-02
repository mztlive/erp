use crate::Error;

pub(crate) fn confirm_manual_requires_eligible_state() -> Error {
    Error::BusinessLogicError("只有明确未发送的未支持退款可凭人工核实证据登记；未知请求必须继续调查".into())
}

pub(crate) fn prepare_lines_refund_invalid() -> Error {
    Error::ValidationError("退款行不属于原订单".into())
}

pub(crate) fn prepare_refund_unavailable() -> Error {
    Error::ValidationError("退款载荷无法冻结".into())
}

pub(crate) fn receipt_version_refund_unavailable() -> Error {
    Error::ValidationError("退款收据无法冻结".into())
}

pub(crate) fn refund_amount_corrupt() -> Error {
    Error::ConflictError("原退款金额范围损坏".into())
}

pub(crate) fn refund_amount_overflow() -> Error {
    Error::ValidationError("退款金额溢出".into())
}

pub(crate) fn refund_binding_conflict() -> Error {
    Error::ConflictError("原退款申请身份已绑定不同范围或金额".into())
}

pub(crate) fn refund_blocked() -> Error {
    Error::BusinessLogicError("尚未取得退款收据".into())
}

pub(crate) fn refund_conflict() -> Error {
    Error::ConflictError("原退款已按另一财务分配登记".into())
}

pub(crate) fn refund_invalid() -> Error {
    Error::ValidationError("退款申请身份无效".into())
}

pub(crate) fn refund_line_not_found() -> Error {
    Error::ValidationError("原退款明细不存在".into())
}

pub(crate) fn refund_quantity_exceeded() -> Error {
    Error::BusinessLogicError("累计退款申请超过原订单可退数量或金额，未知申请仍占用范围".into())
}

pub(crate) fn refund_quantity_must_equal() -> Error {
    Error::ConflictError("退款分配数量或金额不等于原申请".into())
}

pub(crate) fn refund_quantity_out_of_range() -> Error {
    Error::ValidationError("退款数量或金额超出原明细范围，或存在重复行".into())
}

pub(crate) fn refund_quantity_overflow() -> Error {
    Error::ValidationError("退款数量溢出".into())
}

pub(crate) fn refund_quantity_procurement_out_of_range() -> Error {
    Error::ValidationError("退款数量超出原采购范围".into())
}

pub(crate) fn refund_reason_required() -> Error {
    Error::ValidationError("退款原因和1至1000条原订单明细为必填".into())
}

pub(crate) fn refund_result_mismatch() -> Error {
    Error::ConflictError("退款结果的人工或平台来源与原记录不一致，请核对后重试".into())
}

pub(crate) fn refund_scope_conflict() -> Error {
    Error::ConflictError("退款分配不属于原申请范围".into())
}

pub(crate) fn refund_source_conflict() -> Error {
    Error::ConflictError("当前退款动作不接受自动来源结果".into())
}

pub(crate) fn refund_source_disallowed() -> Error {
    Error::BusinessLogicError("原退款尚未取得来源收据，不能登记为已退款".into())
}

pub(crate) fn refund_source_mismatch() -> Error {
    Error::ConflictError("退款来源与原动作、订单、金额或业务时间不一致".into())
}

pub(crate) fn refund_supplier_mismatch() -> Error {
    Error::ConflictError("退款动作与原供应商订单身份不一致".into())
}

pub(crate) fn refund_unavailable() -> Error {
    Error::ValidationError("退款分配无法冻结".into())
}

pub(crate) fn settlement_amount_overflow() -> Error {
    Error::ValidationError("结算金额溢出".into())
}

pub(crate) fn settlement_conflict() -> Error {
    Error::ConflictError("结算流水被引用到其他订单".into())
}

pub(crate) fn settlement_corrupt() -> Error {
    Error::ConflictError("结算检查点窗口损坏".into())
}

pub(crate) fn settlement_disallowed() -> Error {
    Error::ConflictError("同一结算流水出现不同内容，原检查点不得推进".into())
}

pub(crate) fn settlement_fee_invalid() -> Error {
    Error::ValidationError("结算流水费用或退款身份无效".into())
}

pub(crate) fn settlement_pagination_conflict() -> Error {
    Error::ConflictError("结算分页没有可靠前进，请核对原窗口".into())
}

pub(crate) fn settlement_source_conflict() -> Error {
    Error::ConflictError("结算流水已关联另一来源或不属于当前供应商".into())
}

pub(crate) fn settlement_source_missing() -> Error {
    Error::ConflictError("结算流水缺少对应正式来源行".into())
}

pub(crate) fn settlement_source_unavailable() -> Error {
    Error::ValidationError("结算来源无法冻结".into())
}

pub(crate) fn settlement_time_mismatch() -> Error {
    Error::ValidationError("结算流水身份或时间窗口不匹配".into())
}

pub(crate) fn settlement_time_required() -> Error {
    Error::ValidationError("结算必须使用固定时间窗口".into())
}

pub(crate) fn supplier_settlement_conflict() -> Error {
    Error::ConflictError("供应商平台结算来源引用不属于当前明细订单".into())
}

pub(crate) fn supplier_settlement_mismatch() -> Error {
    Error::ConflictError(
        "供应商平台结算流水与来源单据的扣费、运费、服务费或退款金额不一致，请核对后重试".into(),
    )
}

pub(crate) fn validate_application_refund_source_mismatch() -> Error {
    Error::ConflictError("退款登记与原来源收据不一致".into())
}
