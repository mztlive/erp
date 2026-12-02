use crate::Error;

pub(crate) fn approval_instance_not_found() -> Error {
    Error::NotFound("审批实例不存在".into())
}

pub(crate) fn revision_invalid() -> Error {
    Error::ValidationError("查看版本无效，请刷新审批进度后重试".into())
}
