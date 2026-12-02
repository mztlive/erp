use crate::Error;

pub(crate) const AI_NOT_CONFIGURED: &str = "AI_NOT_CONFIGURED";
pub(crate) fn attachment_failed() -> Error {
    Error::Internal("附件端口未接线".into())
}

pub(crate) fn contract_failed() -> Error {
    Error::Internal("合同参与端口未接线".into())
}

pub(crate) const CONTRACT_FIELD_NOT_CONFIGURED: &str = "合同字段提取服务尚未配置，请联系管理员配置后重试";
pub(crate) const CONTRACT_SERVICE_NOT_CONFIGURED: &str = "合同识别服务尚未配置，请联系管理员配置后重试";
pub(crate) fn customer_failed() -> Error {
    Error::Internal("客户端口未接线".into())
}

pub(crate) fn object_number_required() -> Error {
    Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
}

pub(crate) const OCR_NOT_CONFIGURED: &str = "OCR_NOT_CONFIGURED";
pub(crate) fn persist_failed() -> Error {
    Error::Internal("审计端口未接线".into())
}
