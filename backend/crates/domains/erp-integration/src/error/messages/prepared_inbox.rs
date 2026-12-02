use crate::Error;

pub(crate) fn handle_disallowed() -> Error {
    Error::ValidationError("已处理回写不得携带错误分类或尝试摘要".into())
}

pub(crate) fn prepare_invalid() -> Error {
    Error::ValidationError("标记失败必须提供错误分类".into())
}
