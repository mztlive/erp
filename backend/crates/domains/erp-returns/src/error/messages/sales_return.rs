use crate::Error;

pub(crate) fn line_amount_disallowed() -> Error {
    Error::ValidationError("明细拟红字冲减金额不能为负数".into())
}

pub(crate) fn return_line_failed() -> Error {
    Error::ValidationError("至少提供一条异常或退货明细".into())
}

pub(crate) const SALES_RETURN_APPROVAL_STARTED: &str = "销售退货处理单已经提交或启动过审批";
