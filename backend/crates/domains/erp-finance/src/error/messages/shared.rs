use crate::Error;

pub(crate) const AMOUNT_MUST_BE_POSITIVE: &str = "冲减金额必须为正数";
pub(crate) const AMOUNT_TAX_AMOUNT_REQUIRED: &str = "含税金额必须等于不含税金额加税额";
pub(crate) const CREATE_REQUIRED: &str = "创建人不能为空";
pub(crate) const CREATE_TOO_LONG: &str = "创建人标识过长";
pub(crate) const DATA_DECREASE_ENTRY_ID_INCREASE_ENTRY_ID_INVALID: &str = "减少分录不能冲减自身";
pub(crate) const INVOICE_AMOUNT_REQUIRED: &str = "发票分配不含税合计必须等于发票不含税金额";
pub(crate) const INVOICE_AMOUNT_REQUIRED_MUST_EQUAL: &str = "发票分配合计必须等于发票金额";
pub(crate) const INVOICE_INVALID: &str = "至少提供一条发票分配";
pub(crate) const INVOICE_RECORD_MISMATCH: &str = "发票分配记录与分配明细行数不一致，请刷新后重试";
pub(crate) const INVOICE_TAX_AMOUNT_REQUIRED: &str = "发票分配税额合计必须等于发票税额";
pub(crate) const LIMIT_EXCEEDED: &str = "分配行数超过序号上限";
pub(crate) const NORMALIZE_SOURCE_REQUIRED: &str = "来源单据不能为空";
pub(crate) fn organization_required() -> Error {
    Error::ValidationError("包含下级时必须提供组织筛选".into())
}

pub(crate) const PLAN_REVERSE_AMOUNT_MUST_BE_POSITIVE: &str = "反向金额必须为正数";
pub(crate) fn refund_write_off_exceeded() -> Error {
    Error::BusinessLogicError("退款冲减超过已核销金额".into())
}

pub(crate) const SHARED_AMOUNT_MUST_BE_POSITIVE: &str = "分配金额必须为正数";
pub(crate) const SHARED_START_REQUIRED: &str = "抵销序号必须从 1 开始";
pub(crate) const SOURCE_NUMBER_TOO_LONG: &str = "来源单据编号过长";
pub(crate) const SOURCE_REQUIRED: &str = "来源事实类型不能为空";
pub(crate) const SOURCE_REVISION_REQUIRED: &str = "来源版本不能为空";
pub(crate) const SOURCE_REVISION_TOO_LONG: &str = "来源版本编号过长";
pub(crate) const SOURCE_START_REQUIRED: &str = "来源内序号必须从 1 开始";
pub(crate) const SOURCE_TOO_LONG: &str = "来源事实类型过长";
pub(crate) const START_REQUIRED: &str = "分配序号必须从 1 开始";
pub(crate) const TOTAL_AMOUNT_DISALLOWED: &str = "子账汇总金额不得为负";
pub(crate) const UPDATE_DELETE_INVALID: &str = "正式事实过账后不可更新或删除";
pub(crate) const UPDATE_INVALID: &str = "正式事实过账后不可更新，纠错请追加反向分录";
pub(crate) fn write_off_amount_exceeded() -> Error {
    Error::BusinessLogicError("冲正冲减超过已核销金额".into())
}

pub(crate) const WRITE_OFF_AMOUNT_MUST_BE_POSITIVE: &str = "核销金额必须为正数";
pub(crate) fn write_off_blocked() -> Error {
    Error::BusinessLogicError("子账剩余开放余额不足，核销被拒绝".into())
}

pub(crate) const WRITE_OFF_EXCEEDED: &str = "核销计划行数超过待过账行数";
pub(crate) const WRITE_OFF_MISMATCH: &str = "核销行与待过账顺序不一致";

pub(crate) const INVOICE_ALLOCATION_OVERFLOW: &str = "发票分配金额合计溢出";
