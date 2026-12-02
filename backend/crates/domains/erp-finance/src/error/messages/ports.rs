use crate::Error;

pub(crate) fn organization_failed() -> Error {
    Error::Internal("资金组织事实端口未接线".into())
}
