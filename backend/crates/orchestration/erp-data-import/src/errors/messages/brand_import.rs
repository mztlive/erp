use crate::Error;

pub(crate) fn import_disallowed() -> Error {
    Error::ValidationError("导入内容不能超过 5 MiB，请拆分文件后重试".into())
}

pub(crate) fn import_forbidden() -> Error {
    Error::Forbidden("当前账号无权导入品牌".into())
}

pub(crate) fn import_handle_conflict() -> Error {
    Error::ConflictError("该导入行正在处理或已完成，请勿重复操作".into())
}

pub(crate) fn import_line_no_invalid() -> Error {
    Error::Internal("导入行号无效".into())
}

pub(crate) fn import_not_found() -> Error {
    Error::NotFound("导入行不存在".into())
}

pub(crate) fn read_import_failed() -> Error {
    Error::Internal("读取品牌导入内容超时".into())
}

pub(crate) fn read_import_file_failed() -> Error {
    Error::Internal("读取品牌导入源文件失败".into())
}

pub(crate) fn save_import_failed() -> Error {
    Error::Internal("保存品牌导入文件失败，请重试".into())
}

pub(crate) const CREATOR_PERMISSION_REVOKED: &str =
    "提交人的账号或品牌创建权限已失效，任务已停止；请恢复权限后下载待处理行重新导入";
