use crate::Error;

pub(crate) fn authorization_failed() -> Error {
    Error::Internal("供应链授权未接线".into())
}

pub(crate) const CONFIRMATION_NORMALIZE_REQUIRED_TEXT: &str = "证据引用不能为空";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "本次操作标识无效，请刷新页面后重新操作";
pub(crate) fn object_not_found_or_inaccessible() -> Error {
    Error::NotFound("对象不存在或无权访问".into())
}

pub(crate) const ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空";
pub(crate) const ORGANIZATION_TOO_LONG: &str = "目标业务组织过长";
pub(crate) fn permission_forbidden() -> Error {
    Error::Forbidden("没有该操作权限".into())
}

pub(crate) const SHARED_NORMALIZE_REQUIRED_TEXT: &str = "证据引用过长";
pub(crate) const SUBMISSION_MISSING: &str = "本次操作缺少提交标识，请刷新页面后重新操作";
pub(crate) fn template_not_found() -> Error {
    Error::NotFound("配送模板不存在".into())
}

pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}
