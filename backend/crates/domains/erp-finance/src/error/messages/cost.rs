use crate::Error;

pub(crate) const ADD_AMOUNT_DISALLOWED: &str = "成本分配金额不能为负";
pub(crate) const AMOUNT_DISALLOWED: &str = "分配含税金额不得小于分配不含税金额";
pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "金额必须大于 0";
pub(crate) const AMOUNT_OVERFLOW: &str = "成本分配金额合计溢出";
pub(crate) const AMOUNT_REQUIRED: &str = "成本分配合计必须等于成本事实金额";
pub(crate) const AMOUNT_SCOPE_OUT_OF_RANGE: &str = "盈亏金额超出范围";
pub(crate) const CATEGORY_INVALID: &str = "返点只能由财务登记";
pub(crate) const COST_ENTRY_DETAIL_WITH_EXECUTOR_NOT_FOUND: &str = "成本事实不存在";
pub(crate) const COVERAGE_GAPS_SCOPE_OUT_OF_RANGE: &str = "确认成本超出范围";
pub(crate) const DATE_DISALLOWED: &str = "发生日期不能晚于今天";
pub(crate) const FEE_DISALLOWED: &str = "费用说明不能超过 200 字";
pub(crate) const FEE_REQUIRED: &str = "费用说明不能为空";
pub(crate) const FEE_RESTRICTED: &str = "只能冲减财务登记的附加费用";
pub(crate) const FEE_SALES_ORDER_MISSING: &str = "附加费用缺少归属销售单";
pub(crate) fn fulfillment_procurement_disallowed() -> Error {
    Error::BusinessLogicError("履约采购成本不含税金额不得超过含税金额".into())
}

pub(crate) fn fulfillment_procurement_out_of_range() -> Error {
    Error::BusinessLogicError("履约采购成本税额超出范围".into())
}

pub(crate) fn fulfillment_quantity_disallowed() -> Error {
    Error::BusinessLogicError("履约数量不得超出冻结采购销售分配数量".into())
}

pub(crate) const GENERATE_RECORD_INVALID: &str = "无需生成成本记录时不会记录零成本金额";
pub(crate) const LINES_INVALID: &str = "至少提供一条成本分配";
pub(crate) fn model_collection_matches_invalid() -> Error {
    Error::ValidationError("成本候选授权模型不匹配".into())
}

pub(crate) fn proportional_allocation_amounts_shipment_overflow() -> Error {
    Error::BusinessLogicError("发货实际含税成本计算溢出".into())
}

pub(crate) const READ_HANDLE_UNREADABLE: &str = "当前无法读取一致的成本处理结果，请刷新后重试";
pub(crate) const SALES_ORDER_REQUIRED: &str = "成本分配必须落到销售单";
pub(crate) const SCOPE_BLOCKED: &str = "商城消费成本范围已停用";
pub(crate) const SCOPE_OUT_OF_RANGE: &str = "实际成本超出范围";
pub(crate) fn settlement_order_disallowed() -> Error {
    Error::BusinessLogicError(
        "结算单上我方接受的差额暂不能计入成本，请先核对原成本、税率及该笔成本的分摊记录".into(),
    )
}

pub(crate) fn shipment_overflow() -> Error {
    Error::BusinessLogicError("发货实际不含税成本计算溢出".into())
}

pub(crate) const SOURCE_LINE_REQUIRED: &str = "来源明细行不能为空";
pub(crate) const SOURCE_LINE_TOO_LONG: &str = "来源明细行编号过长";
pub(crate) const SOURCE_REVISION_TOO_LONG: &str = "来源版本过长";
pub(crate) const TAX_RATE_DISALLOWED: &str = "进项税率不得为负";
pub(crate) const TAX_RATE_REQUIRED: &str = "税率必须在 0 到 1 之间";
pub(crate) const UPDATE_INVALID: &str = "正式事实过账后不可更新，请追加差额成本事实";
pub(crate) const VALIDATE_AMOUNTS_AMOUNT_DISALLOWED: &str = "成本金额不得为负";
pub(crate) const VALIDATE_BASIS_INVALID: &str = "商城消费成本必填取值基础";
