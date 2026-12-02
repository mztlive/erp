use crate::Error;

pub(crate) fn import_disallowed() -> Error {
    Error::ValidationError("导入内容不能超过 10 MiB，请拆分文件后重试".into())
}

pub(crate) fn read_supplier_failed() -> Error {
    Error::Internal("读取供应商导入源文件失败".into())
}

pub(crate) fn read_supplier_import_failed() -> Error {
    Error::Internal("读取供应商导入源文件超时".into())
}

pub(crate) fn save_supplier_failed() -> Error {
    Error::Internal("保存供应商导入文件失败，请重试".into())
}
