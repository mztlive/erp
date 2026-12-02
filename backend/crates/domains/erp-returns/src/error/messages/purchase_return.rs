use crate::Error;

pub(crate) fn line_payable_disallowed() -> Error {
    Error::ValidationError("明细拟红字应付冲减金额不能为负数".into())
}

pub(crate) fn purchase_line_purchase_return_disallowed() -> Error {
    Error::ValidationError("同一采购明细不能在单张采购退货单中重复出现".into())
}

pub(crate) fn return_line_invalid() -> Error {
    Error::ValidationError("至少提供一条退货明细".into())
}

pub(crate) fn supplier_line_required() -> Error {
    Error::ValidationError("公司仓退供应商时每条明细必须指定出库仓库".into())
}

pub(crate) const PURCHASE_RETURN_APPROVAL_STARTED: &str = "采购退货单已经提交或启动过审批";
