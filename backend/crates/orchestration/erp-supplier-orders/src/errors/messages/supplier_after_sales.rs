use crate::Error;

pub(crate) fn action_id_not_found() -> Error {
    Error::NotFound("原取消动作不存在".into())
}

pub(crate) fn api_purchase_return_already_voided() -> Error {
    Error::ConflictError("关联采购退货单已作废，不能绑定 API 退款".into())
}

pub(crate) fn api_purchase_return_conflict() -> Error {
    Error::ConflictError("关联采购退货单不属于原 API 采购单".into())
}

pub(crate) fn api_refund_not_found() -> Error {
    Error::NotFound("原 API 退款动作不存在".into())
}

pub(crate) fn api_refund_source_not_found() -> Error {
    Error::NotFound("原 API 退款来源动作不存在".into())
}

pub(crate) fn api_sales_return_already_voided() -> Error {
    Error::ConflictError("关联销售退货处理单已作废，不能绑定 API 退款".into())
}

pub(crate) fn api_settlement_not_found() -> Error {
    Error::NotFound("原 API 结算来源流水不存在".into())
}

pub(crate) fn api_supplier_mismatch() -> Error {
    Error::ConflictError("关联供应商退款单与 API 退款供应商不一致".into())
}

pub(crate) fn complete_refund_refund_not_found() -> Error {
    Error::NotFound("原退款动作不存在".into())
}

pub(crate) fn connection_supplier_forbidden() -> Error {
    Error::Forbidden("售后连接不属于原供应商".into())
}

pub(crate) fn connection_time_invalid() -> Error {
    Error::ValidationError("连接时间无效".into())
}

pub(crate) fn fulfillment_procurement_not_found() -> Error {
    Error::NotFound("原实际履约成本的采购分配不存在".into())
}

pub(crate) fn payable_account_not_found() -> Error {
    Error::NotFound("原应付账户不存在".into())
}

pub(crate) fn payable_not_found() -> Error {
    Error::NotFound("原应付事实不存在".into())
}

pub(crate) fn payment_not_found() -> Error {
    Error::NotFound("原付款分配不存在".into())
}

pub(crate) fn purchase_return_not_found() -> Error {
    Error::NotFound("关联采购退货单不存在".into())
}

pub(crate) fn read_result_not_found_or_inaccessible() -> Error {
    Error::NotFound("原订单不存在或无权读取动作结果".into())
}

pub(crate) fn refund_amount_overflow() -> Error {
    Error::ValidationError("退款金额溢出".into())
}

pub(crate) fn refund_blocked() -> Error {
    Error::BusinessLogicError("原订单退款申请过多，请核对原动作".into())
}

pub(crate) fn refund_conflict() -> Error {
    Error::ConflictError("退款动作不属于原订单".into())
}

pub(crate) fn refund_connection_owner_mismatch() -> Error {
    Error::Forbidden("退款连接归属不一致".into())
}

pub(crate) fn refund_exceeded() -> Error {
    Error::BusinessLogicError("累计退款超过原订单成本".into())
}

pub(crate) fn refund_mismatch() -> Error {
    Error::ConflictError("退款原订单与执行身份不一致".into())
}

pub(crate) fn refund_not_found() -> Error {
    Error::NotFound("原退款事实不存在".into())
}

pub(crate) fn refund_payable_conflict() -> Error {
    Error::ConflictError("现金退款分配不属于原应付付款".into())
}

pub(crate) fn refund_payment_required() -> Error {
    Error::ConflictError("现金退款必须关联原付款分配".into())
}

pub(crate) fn refund_procurement_missing() -> Error {
    Error::ConflictError("退款分配缺少原采购来源行".into())
}

pub(crate) fn refund_procurement_owner_mismatch() -> Error {
    Error::ConflictError("退款财务分配不属于原采购成本、归属或应付范围".into())
}

pub(crate) fn refund_purchase_line_owner_mismatch() -> Error {
    Error::ConflictError("原成本尚未证明属于退款采购明细，不按名称、行序或金额猜测归属".into())
}

pub(crate) fn refund_record_out_of_range() -> Error {
    Error::BusinessLogicError("退款记录超出核对上限".into())
}

pub(crate) fn refund_validation_not_found() -> Error {
    Error::NotFound("原成本归属不存在".into())
}

pub(crate) fn return_refund_invalid() -> Error {
    Error::ValidationError("请至少提供一项退货或退款关联标识".into())
}

pub(crate) fn sales_return_handle_not_found() -> Error {
    Error::NotFound("关联销售退货处理单不存在".into())
}

pub(crate) fn save_refund_not_found() -> Error {
    Error::NotFound("原退款订单不存在".into())
}

pub(crate) fn settlement_refund_blocked() -> Error {
    Error::BusinessLogicError("结算退款流水尚未对应正式退款事实，请先完成原退款核对与分配".into())
}

pub(crate) fn settlement_source_exceeded() -> Error {
    Error::BusinessLogicError("结算来源超过50条分页上限".into())
}

pub(crate) fn settlement_source_failed() -> Error {
    Error::BusinessLogicError("结算来源查询失败，原窗口与游标保留".into())
}

pub(crate) fn settlement_source_limit_exceeded() -> Error {
    Error::ValidationError("结算来源引用超过上限".into())
}

pub(crate) fn settlement_source_mismatch() -> Error {
    Error::ConflictError("结算来源的订单或技术账号不匹配".into())
}

pub(crate) fn settlement_source_not_found() -> Error {
    Error::NotFound("结算来源尚未匹配原履约订单".into())
}

pub(crate) fn settlement_supplier_owner_mismatch() -> Error {
    Error::ConflictError("结算检查点供应商归属变化".into())
}

pub(crate) fn supplier_after_sales_refund_not_found() -> Error {
    Error::NotFound("退款动作不存在".into())
}

pub(crate) fn supplier_order_no_missing() -> Error {
    Error::BusinessLogicError("原订单尚无已核实供应商订单号，不能退款".into())
}

pub(crate) fn supplier_refund_not_found() -> Error {
    Error::NotFound("关联供应商退款单不存在".into())
}

pub(crate) fn validate_line_not_found() -> Error {
    Error::NotFound("原成本事实不存在".into())
}

pub(crate) fn validate_payment_refund_payment_required() -> Error {
    Error::ConflictError("现金退款必须引用原普通付款的正向分配；预存款返还须由资金调查独立核实".into())
}

pub(crate) fn view_not_found() -> Error {
    Error::NotFound("原动作不存在或不属于当前订单".into())
}
