use crate::Error;

pub(crate) const ATTACHMENT_INVALID: &str = "所选附件尚未上传，请上传后再提交";
pub(crate) const FILE_INVALID: &str = "有已上传文件未关联到本次操作，请核对附件后再提交";
pub(crate) const FILE_MISSING: &str = "缺少上传文件的信息，请重新选择并上传文件";
pub(crate) fn object_number_required() -> Error {
    Error::ValidationError("业务对象编号不能为空，请检查后重试".into())
}

pub(crate) fn persist_failed() -> Error {
    Error::Internal("审计端口未接线".into())
}
