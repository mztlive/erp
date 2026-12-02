use crate::Error;

pub(crate) fn organization_blocked() -> Error {
    Error::BusinessLogicError("目标业务组织已停用".into())
}
