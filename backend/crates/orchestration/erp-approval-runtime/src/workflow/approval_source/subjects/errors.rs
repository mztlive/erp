use erp_identity::Error;

pub(super) fn approval_source_unregistered() -> Error {
    Error::ValidationError("审批类型未接入真实来源".into())
}

pub(super) fn approval_source_incomplete() -> Error {
    Error::NotFound("审批真实业务来源不存在或不完整".into())
}

pub(super) fn approval_order_source_missing() -> Error {
    Error::NotFound("审批订单缺少权威业务来源".into())
}

pub(super) fn approval_source_facts_missing(resource: &str) -> Error {
    Error::ValidationError(format!("审批来源缺少事实绑定：{resource}"))
}
