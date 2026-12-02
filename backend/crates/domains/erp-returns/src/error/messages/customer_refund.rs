use crate::Error;

pub(crate) fn amount_out_of_range() -> Error {
    Error::BusinessLogicError("累计冲正金额超出精度".into())
}

pub(crate) fn customer_refund_conflict() -> Error {
    Error::ConflictError("客户退款过账须在审批最终通过后自动执行，不可直接操作".into())
}

pub(crate) fn customer_refund_disallowed() -> Error {
    Error::BusinessLogicError("原回款未关联经营客户，不能退款".into())
}

pub(crate) fn receivable_refund_blocked() -> Error {
    Error::BusinessLogicError("按原应收分录退款由冲减分录完成".into())
}

pub(crate) fn receivable_refund_unsupported() -> Error {
    Error::ValidationError("按原应收分录直接退款暂不支持审批过账，请选择已过账的原客户回款发起退款".into())
}

pub(crate) fn refund_amount_out_of_range() -> Error {
    Error::BusinessLogicError("累计退款与冲正金额超出精度".into())
}

pub(crate) const REFUND_RECEIVABLE_ALSO_SET: &str = "原回款与原应收只能指向其一";

pub(crate) const REFUND_SOURCE_RECEIPT_NOT_POSTED: &str = "只有已过账的客户回款才能发起退款";

pub(crate) const CUSTOMER_REFUND_NOT_FOUND: &str = "客户退款单不存在";

pub(crate) const CUSTOMER_REFUND_APPROVAL_STARTED: &str = "客户退款单已经提交或启动过审批";

pub(crate) const REFUND_AND_REVERSAL_EXCEED_RECEIPT: &str = "累计退款与回款冲正金额不得超过原回款金额";

pub(crate) const REFUND_RECEIVABLE_SOURCE_REQUIRED: &str = "退款必须指向原回款或原应收";
