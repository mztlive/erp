use crate::Error;

pub(crate) fn supplier_binding_invalid() -> Error {
    Error::ValidationError("供应商消息账号绑定无效".into())
}

pub(crate) fn supplier_conflict() -> Error {
    Error::ConflictError("供应商消息消费资格已失效".into())
}
