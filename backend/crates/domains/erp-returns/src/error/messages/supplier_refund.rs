use crate::Error;

pub(crate) fn payable_refund_blocked() -> Error {
    Error::BusinessLogicError("按原应付分录退款由冲减分录完成".into())
}

pub(crate) fn supplier_refund_conflict() -> Error {
    Error::ConflictError("供应商退款过账须在审批最终通过后自动执行，不可直接操作".into())
}

pub(crate) const SUPPLIER_REFUND_NOT_FOUND: &str = "供应商退款单不存在";

pub(crate) const SUPPLIER_REFUND_APPROVAL_STARTED: &str = "供应商退款单已经提交或启动过审批";

pub(crate) const REFUND_PAYABLE_ALSO_SET: &str = "原付款与原应付只能指向其一";

pub(crate) const TOTAL_REFUND_EXCEEDS_PAYMENT: &str = "累计退款金额不得超过原付款金额";

pub(crate) const REFUND_PAYABLE_SOURCE_REQUIRED: &str = "退款必须指向原付款或原应付";
