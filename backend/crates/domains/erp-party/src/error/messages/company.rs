use crate::Error;

pub(crate) fn try_from_not_found() -> Error {
    Error::NotFound("公司主体不存在".into())
}
