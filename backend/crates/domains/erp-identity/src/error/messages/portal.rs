use crate::Error;

pub(crate) fn active_base_is_deleted_unauthenticated() -> Error {
    Error::Unauthenticated("认证已失效".into())
}

pub(crate) fn password_verify_password_account_unauthenticated() -> Error {
    Error::Unauthenticated("原密码错误".into())
}

pub(crate) fn supplier_binding_changed() -> Error {
    Error::ConflictError("供应商账号绑定已变化，请刷新后重试".into())
}

pub(crate) fn supplier_changed() -> Error {
    Error::ConflictError("供应商账号已变化，请刷新后重试".into())
}

pub(crate) fn supplier_forbidden() -> Error {
    Error::Forbidden("当前供应商账号只允许查看".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商账号不存在".into())
}

pub(crate) const SUPPLIER_REQUIRED: &str = "供应商标识不能为空";
pub(crate) fn supplier_staff_restricted() -> Error {
    Error::Forbidden("供应商账号管理仅允许内部人员执行".into())
}

pub(crate) const SUPPLIER_TOO_LONG: &str = "供应商标识过长";
