use crate::Error;

pub(crate) const CREATE_REQUIRED: &str = "创建人不能为空";
pub(crate) const CREATE_TOO_LONG: &str = "创建人过长";
pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}

pub(crate) const SUPPLIER_CONNECTION_ERROR_TIME: &str = "异常时间";
