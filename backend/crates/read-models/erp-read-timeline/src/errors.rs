use erp_query_error::Error;

pub(crate) fn approval_history_limit() -> Error {
    Error::ValidationError("审批历史过多，请按单据查看".into())
}

pub(crate) fn approval_material_changed() -> Error {
    Error::ConflictError("审批资料已变化，请刷新".into())
}

pub(crate) fn approval_source_unavailable() -> Error {
    Error::NotFound("审批来源不可用".into())
}

pub(crate) fn timeline_page_size_invalid() -> Error {
    Error::ValidationError("每次读取条数须为 1 至 100".into())
}

pub(crate) fn timeline_position_invalid() -> Error {
    Error::ValidationError("时间线位置无效，请刷新后重试".into())
}

pub(crate) fn timeline_related_record_limit() -> Error {
    Error::ValidationError("关联记录过多，请按单据查看办理动态".into())
}
