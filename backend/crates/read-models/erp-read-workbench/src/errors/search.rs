use crate::Error;

pub(crate) fn approval_list_due_filter_unsupported() -> Error {
    Error::ValidationError("审批列表不支持截止快捷条件".into())
}

pub(crate) fn approval_list_page_number_invalid() -> Error {
    Error::ValidationError("页码必须大于0".into())
}

pub(crate) fn approval_list_requires_submission_time() -> Error {
    Error::ValidationError("审批列表只支持按提交时间筛选".into())
}

pub(crate) fn approval_source_sales_revision_mismatch() -> Error {
    Error::ConflictError("审批来源销售版本不匹配，请核对资料".into())
}

pub(crate) fn approval_source_sales_revision_missing() -> Error {
    Error::ConflictError("审批来源销售版本缺失，请核对资料".into())
}
