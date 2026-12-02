use crate::Error;

pub(crate) fn import_invalid() -> Error {
    Error::ValidationError("每次导入应为 1–500 行".into())
}

pub(crate) fn import_request_invalid() -> Error {
    Error::ValidationError("导入请求标识无效".into())
}

pub(crate) fn line_no_invalid() -> Error {
    Error::ValidationError("Excel 行号无效或重复".into())
}

pub(crate) fn xlsx_selection_invalid() -> Error {
    Error::ValidationError("请选择供应商 Excel 文件（.xlsx）".into())
}
