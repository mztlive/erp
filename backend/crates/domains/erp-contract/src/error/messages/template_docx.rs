use crate::Error;

pub(crate) fn template_handle_unavailable() -> Error {
    Error::ValidationError("Word 模板无法处理，请重新另存为标准 DOCX 后上传".into())
}
