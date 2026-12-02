use crate::Error;

pub(crate) fn approval_conflict() -> Error {
    Error::ConflictError("回款冲正过账须在审批最终通过后自动执行，不可直接操作".into())
}

pub(crate) const RECEIPT_REVERSAL_NOT_FOUND: &str = "回款冲正单不存在";

pub(crate) const RECEIPT_REVERSAL_APPROVAL_STARTED: &str = "回款冲正单已经提交或启动过审批";

pub(crate) const TOTAL_REVERSAL_EXCEEDS_RECEIPT: &str = "累计冲正金额不得超过原回款金额";
