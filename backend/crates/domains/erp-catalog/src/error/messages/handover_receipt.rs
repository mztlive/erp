use crate::Error;

pub(crate) fn product_command_invalid() -> Error {
    Error::Internal("商品交接命令回执无效".into())
}

pub(crate) fn submission_number_conflict() -> Error {
    Error::ConflictError("本次提交编号已用于另一项商品交接，请核对结果后重新发起交接".into())
}
