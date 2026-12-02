use crate::Error;

pub(crate) fn number_missing() -> Error {
    Error::ValidationError("缺少本次交接的操作编号，请重新打开交接页面".into())
}
