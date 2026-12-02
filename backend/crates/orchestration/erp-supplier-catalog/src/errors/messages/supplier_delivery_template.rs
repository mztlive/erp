use crate::Error;

pub(crate) fn template_current_revision_invalid() -> Error {
    Error::ValidationError("修改模板须提供当前版本".into())
}
