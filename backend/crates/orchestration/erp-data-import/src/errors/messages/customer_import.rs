use crate::Error;

pub(crate) fn file_customer_invalid() -> Error {
    Error::ValidationError("每个文件需包含 1–1000 行客户资料".into())
}

pub(crate) fn file_name_invalid() -> Error {
    Error::ValidationError("文件名称无效，请调整后重试".into())
}

pub(crate) fn import_data_line_no_mismatch() -> Error {
    Error::Internal("导入源数据行号与任务不一致".into())
}

pub(crate) fn import_data_mismatch() -> Error {
    Error::Internal("导入源数据与任务不一致".into())
}

pub(crate) fn import_exceeded() -> Error {
    Error::ValidationError("导入内容超过 5 MiB，请拆分文件后重试".into())
}

pub(crate) fn import_submission_invalid() -> Error {
    Error::ValidationError("导入提交编号无效，请重新选择文件".into())
}

pub(crate) fn line_no_invalid() -> Error {
    Error::ValidationError("Excel 行号无效或重复，请重新选择文件".into())
}

pub(crate) fn read_customer_failed() -> Error {
    Error::Internal("读取客户导入内容超时".into())
}

pub(crate) fn read_customer_import_failed() -> Error {
    Error::Internal("读取客户导入源文件失败".into())
}

pub(crate) fn save_customer_failed() -> Error {
    Error::Internal("保存客户导入文件失败，请重试".into())
}

pub(crate) fn task_end_conflict() -> Error {
    Error::ConflictError("请等待任务结束后下载结果".into())
}

pub(crate) const SOURCE_READ_FAILED: &str = "读取导入文件失败，请使用原文件重新提交";
pub(crate) const CREATOR_PERMISSION_REVOKED: &str = "提交人或客户建档权限已失效，请恢复权限后处理剩余行";
pub(crate) const CONTACT_CREATE_DENIED: &str = "缺少新增联系人权限，请授权后重新导入该行";
pub(crate) const ADDRESS_CREATE_DENIED: &str = "缺少新增地址权限，请授权后重新导入该行";
pub(crate) const ADDRESS_TYPE_INVALID: &str = "地址类型请填写履约地址、注册地址或经营地址";
