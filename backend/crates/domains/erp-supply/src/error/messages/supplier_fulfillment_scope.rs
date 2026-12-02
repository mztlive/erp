use crate::Error;

pub(crate) fn req_target_user_id_trim_invalid() -> Error {
    Error::ValidationError("目标跟进人不能为空".into())
}
