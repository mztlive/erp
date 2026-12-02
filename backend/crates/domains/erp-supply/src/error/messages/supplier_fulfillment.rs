use crate::Error;

pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "动作行金额必须大于零";
pub(crate) const AMOUNT_TAX_AMOUNT_REQUIRED: &str = "含税金额必须等于不含税金额加税额";
pub(crate) fn command_mismatch() -> Error {
    Error::ConflictError("调查意图身份与当前命令不一致".into())
}

pub(crate) fn configuration_supplier_not_configured() -> Error {
    Error::BusinessLogicError("尚未配置供应商连接，请联系管理员完成配置后再试".into())
}

pub(crate) fn ensure_current_resolution_supplier_result_changed() -> Error {
    Error::ConflictError("供应商结果已变化，请刷新证据后重试".into())
}

pub(crate) const ENSURE_ORIGINAL_FOR_ORDER_REFUND_REQUIRED: &str = "调查目标必须是原下单、取消或退款动作";
pub(crate) fn ensure_placeable_supplier_connection_blocked() -> Error {
    Error::BusinessLogicError("供应商连接未启用".into())
}

pub(crate) fn ensure_placeable_supplier_not_found() -> Error {
    Error::NotFound("供应商供给修订或供给不存在".into())
}

pub(crate) const FULFILLMENT_ADDRESS_MISSING: &str = "缺少履约地址，请核对地址后重试";
pub(crate) const FULFILLMENT_ADDRESS_TOO_LONG: &str = "履约地址信息过长，请精简后重试";
pub(crate) const FULFILLMENT_ADDRESS_UNAVAILABLE: &str = "无法核对履约地址，请重新选择或确认地址";
pub(crate) const FULFILLMENT_LINE_UNIT_MUST_EQUAL: &str =
    "履约明细成本须等于下单单位成本乘以数量，并四舍五入到分，请核对后重试";
pub(crate) const FULFILLMENT_ORDER_NORMALIZE_REQUIRED_TEXT: &str = "目标跟进人过长";
pub(crate) const HANDOVER_NORMALIZE_REQUIRED_TEXT: &str = "目标跟进人不能为空";
pub(crate) fn investigate_failed() -> Error {
    Error::Internal("调查意图摘要格式无效".into())
}

pub(crate) fn latest_place_action_not_found() -> Error {
    Error::NotFound("该订单不存在下单动作".into())
}

pub(crate) fn normalize_list_view_supplier_invalid() -> Error {
    Error::ValidationError("未知的供应商订单列表视图".into())
}

pub(crate) const NUMBER_REQUIRED: &str = "外部事件编号不能为空";
pub(crate) const NUMBER_TOO_LONG: &str = "外部事件编号过长";
pub(crate) const ORDER_NO_REQUIRED: &str = "外部订单号不能为空";
pub(crate) const ORDER_NO_TOO_LONG: &str = "外部订单号过长";
pub(crate) const ORGANIZATION_DISALLOWED: &str = "业务组织不能为公司根";
pub(crate) const ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空或公司根";
pub(crate) fn parse_completion_evidence_task_invalid() -> Error {
    Error::Internal("W26 任务完成证据身份非法".into())
}

pub(crate) const PAYABLE_REFUND_REQUIRED: &str = "未付应付冲减与现金退款拆分合计必须等于含税金额";
pub(crate) const QUANTITY_MUST_BE_POSITIVE: &str = "动作行数量必须大于零";
pub(crate) fn query_record_disallowed() -> Error {
    Error::BusinessLogicError("查询记录不能作为再次提交的目标".into())
}

pub(crate) const RECORD_REQUIRED: &str = "办理冲正时必须关联原分配记录，请核对原单据";
pub(crate) fn refund_amount_disallowed() -> Error {
    Error::BusinessLogicError("累计净退款金额不得超过订单成本余额".into())
}

pub(crate) const REFUND_AMOUNT_MUST_BE_POSITIVE: &str = "退款金额必须大于零";
pub(crate) const REFUND_AMOUNT_REQUIRED: &str = "各有效退款分配的含税金额合计必须等于退款单总金额";
pub(crate) const REFUND_INVALID: &str = "分配不属于该退款头";
pub(crate) const REFUND_QUANTITY_MUST_BE_POSITIVE: &str = "退款数量必须大于零";
pub(crate) const REFUND_RECORD_DISALLOWED: &str = "正常退款分配不能引用其他分配记录";
pub(crate) const REFUND_REQUIRED: &str = "外部退款号不能为空";
pub(crate) const REFUND_REVISION_REQUIRED: &str = "外部退款版本不能为空";
pub(crate) const REFUND_REVISION_TOO_LONG: &str = "外部退款版本过长";
pub(crate) const REFUND_TOO_LONG: &str = "外部退款号过长";
pub(crate) fn result_command_mismatch() -> Error {
    Error::ConflictError("已持久化调查结果与当前命令不一致".into())
}

pub(crate) fn result_failed() -> Error {
    Error::Internal("调查网关结果尚未持久化".into())
}

pub(crate) fn result_request_blocked() -> Error {
    Error::BusinessLogicError("仅结果未知的原下单请求可以在明确无结果后再次提交".into())
}

pub(crate) fn result_settlement_duplicate() -> Error {
    Error::ConflictError("调查结果已进入领域结算，禁止重复外调".into())
}

pub(crate) fn result_submission_missing() -> Error {
    Error::BusinessLogicError("尚无最新的明确无结果证据，禁止再次提交供应商下单".into())
}

pub(crate) fn result_supplier_blocked() -> Error {
    Error::BusinessLogicError("结果证据不属于当前供应商履约订单".into())
}

pub(crate) fn source_fulfillment_disallowed() -> Error {
    Error::BusinessLogicError("来源履约状态不能自动应用".into())
}

pub(crate) const SOURCE_NUMBER_REQUIRED: &str = "来源事件编号不能为空";
pub(crate) const SOURCE_NUMBER_TOO_LONG: &str = "来源事件编号过长";
pub(crate) const STATUS_DISALLOWED: &str = "原状态与新状态不得相同";
pub(crate) fn submission_mismatch() -> Error {
    Error::ConflictError("本次调查内容与之前提交的不一致，请先查看原调查结果".into())
}

pub(crate) const SUBMISSION_SUPPLIER_REQUIRED: &str = "提交供应商履约订单时必须有提交时间，请核对订单记录";
pub(crate) fn supplier_blocked() -> Error {
    Error::BusinessLogicError("动作行不属于该供应商子订单".into())
}

pub(crate) fn supplier_connection_blocked() -> Error {
    Error::BusinessLogicError("供应商连接不属于下单供应商".into())
}

pub(crate) fn supplier_connection_mismatch() -> Error {
    Error::BusinessLogicError("供给不属于下单供应商或供应商连接不匹配".into())
}

pub(crate) fn supplier_connection_not_found() -> Error {
    Error::NotFound("供应商连接不存在".into())
}

pub(crate) fn supplier_failed() -> Error {
    Error::BusinessLogicError("供应商订单异常须人工核对".into())
}

pub(crate) fn supplier_fulfillment_changed() -> Error {
    Error::ConflictError("供应商履约订单责任或版本已变化，请刷新后重试".into())
}

pub(crate) fn supplier_fulfillment_conflict() -> Error {
    Error::BusinessLogicError("供应商取消与后续履约结果冲突，请核对原订单".into())
}

pub(crate) const SUPPLIER_FULFILLMENT_FULFILLMENT_ADDRESS_UNAVAILABLE: &str =
    "无法核对履约地址，请重新选择或确认地址";
pub(crate) const SUPPLIER_FULFILLMENT_INVALID: &str = "供应商原动作不属于当前履约订单";
pub(crate) const SUPPLIER_FULFILLMENT_LINE_INVALID: &str =
    "供应商履约明细的成本金额无效，请核对下单单价和数量";
pub(crate) const SUPPLIER_FULFILLMENT_MISMATCH: &str = "供应商履约订单版本不一致";
pub(crate) const SUPPLIER_FULFILLMENT_REQUIRED: &str = "已完成的供应商履约订单必须有完成时间，请核对订单记录";
pub(crate) const SUPPLIER_FULFILLMENT_RESULT_INVALID: &str =
    "原供应商订单已经发送或已有外部履约结果，请先处理原单，不能仅修改 ERP 采购单";
pub(crate) fn supplier_invalid() -> Error {
    Error::BusinessLogicError("供应商调查证据格式非法".into())
}

pub(crate) const SUPPLIER_MISMATCH: &str = "取消补证与供应商订单取消终态不一致";
pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商供给不存在".into())
}

pub(crate) const SUPPLIER_ORDER_NO_REQUIRED: &str = "供应商子订单号不能为空";
pub(crate) const SUPPLIER_ORDER_NO_TOO_LONG: &str = "供应商子订单号过长";
pub(crate) const SUPPLIER_PRIMARY_ORGANIZATION_MISSING: &str =
    "供应商订单缺少内部跟进人或有效主属组织，禁止用系统账号或派发人兜底";
pub(crate) const SUPPLIER_PRODUCT_MISSING: &str = "缺少供应商商品规格编码，请核对供给资料";
pub(crate) const SUPPLIER_PRODUCT_TOO_LONG: &str = "供应商商品规格编码过长，请核对供给资料";
pub(crate) const SUPPLIER_REQUEST_REQUIRED: &str = "供应商请求号不能为空";
pub(crate) const SUPPLIER_REQUEST_TOO_LONG: &str = "供应商请求号过长";
pub(crate) fn supplier_result_blocked() -> Error {
    Error::BusinessLogicError("供应商证据尚未证明所选业务结果".into())
}

pub(crate) fn supplier_result_changed() -> Error {
    Error::ConflictError("供应商业务结果已变化，请刷新后重试".into())
}

pub(crate) fn supplier_result_conflict() -> Error {
    Error::BusinessLogicError("供应商取消结果与当前订单事实冲突".into())
}

pub(crate) fn supplier_result_fulfillment_conflict() -> Error {
    Error::BusinessLogicError("供应商拒单结果与已有履约事实冲突".into())
}

pub(crate) fn supplier_result_missing() -> Error {
    Error::BusinessLogicError("供应商调查证据缺少有效结果，请补充后重试".into())
}

pub(crate) fn supplier_revision_not_registered() -> Error {
    Error::BusinessLogicError("供应商调查证据版本未注册".into())
}

pub(crate) const SUPPLIER_STATUS_REQUIRED: &str = "供应商状态版本不能为空";
pub(crate) const SUPPLIER_STATUS_TOO_LONG: &str = "供应商状态版本过长";
pub(crate) const SUPPLIER_TIME_REQUIRED: &str = "供应商已接单的订单必须有接单时间，请核对订单记录";
pub(crate) const TARGET_FOLLOW_UP_USER_ID_NEXT_ORG_INVALID: &str = "目标已是当前跟进人，无需交接";
pub(crate) fn task_empty() -> Error {
    Error::Internal("W26 任务完成证据为空".into())
}

pub(crate) fn task_invalid() -> Error {
    Error::Internal("W26 任务完成证据格式非法".into())
}

pub(crate) fn task_revision_invalid() -> Error {
    Error::Internal("W26 任务完成证据版本非法".into())
}

pub(crate) const TIME_DISALLOWED: &str = "接收时间不得早于发生时间";
pub(crate) const TIME_INCOMPLETE: &str = "未完成订单不得携带正式完成时间";
pub(crate) const TIME_MISSING: &str = "已完成订单缺少正式完成时间";
pub(crate) fn validate_investigation_intent_failed() -> Error {
    Error::Internal("调查意图摘要为空".into())
}

pub(crate) const REPLAY_RESULT_MISSING_ORDER_NUMBER: &str = "再次提交的响应缺少供应商订单号，结果仍未知";

pub(crate) const REPLAY_RESULT_UNVERIFIED: &str = "再次提交的响应不足以证明供应商业务结果";

pub(crate) const REFUND_GROSS_NEGATIVE: &str = "含税冲减金额不得为负";
pub(crate) const REFUND_NET_NEGATIVE: &str = "不含税冲减金额不得为负";
pub(crate) const REFUND_TAX_NEGATIVE: &str = "税额冲减金额不得为负";
pub(crate) const PAYABLE_REDUCTION_NEGATIVE: &str = "未付应付冲减金额不得为负";
pub(crate) const CASH_REFUND_NEGATIVE: &str = "现金退款金额不得为负";

pub(crate) const FULFILLMENT_ITEM_QUANTITY_POSITIVE: &str = "明细数量必须大于零";
