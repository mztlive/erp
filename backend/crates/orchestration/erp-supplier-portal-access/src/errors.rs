use crate::Error;

pub(crate) fn internal_actor_unauthenticated() -> Error {
    Error::Unauthenticated("内部账号不存在".into())
}

pub(crate) fn current_matches_actor_actor_unauthenticated() -> Error {
    Error::Unauthenticated("内部账号已失效".into())
}

pub(crate) fn material_offering_not_found() -> Error {
    Error::NotFound("申请供给不存在".into())
}

pub(crate) fn material_supplier_not_found() -> Error {
    Error::NotFound("申请供应商不存在".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::Forbidden("供应商身份不能操作内部审核".into())
}
