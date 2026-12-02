use crate::Error;

pub(crate) fn import_code_failed() -> Error {
    Error::Internal("导入内容编码失败".into())
}

pub(crate) fn import_data_corrupt() -> Error {
    Error::Internal("导入源数据损坏".into())
}

pub(crate) fn import_data_failed() -> Error {
    Error::Internal("导入源数据不完整".into())
}

pub(crate) fn import_data_forbidden() -> Error {
    Error::Forbidden("导入源数据不属于该任务".into())
}

pub(crate) fn import_invalid() -> Error {
    Error::ValidationError("导入行数超限".into())
}

pub(crate) fn import_task_missing() -> Error {
    Error::Internal("导入任务缺少源数据".into())
}

pub(crate) fn import_task_not_found() -> Error {
    Error::NotFound("导入任务不存在".into())
}

pub(crate) fn submission_import_conflict() -> Error {
    Error::ConflictError("该提交已用于其他导入内容，请重新选择文件".into())
}

pub(crate) fn task_end_conflict() -> Error {
    Error::ConflictError("请等待任务结束后下载待处理行".into())
}

pub(crate) fn task_not_found() -> Error {
    Error::NotFound("任务不存在".into())
}

pub(crate) const IMPORT_FILE_UNREADABLE: &str = "导入源文件读取失败，请使用原文件重新提交核对";
