use crate::Error;

pub(crate) const SELECTION_INVALID: &str = "请选择供给";
pub(crate) fn supplier_template_conflict() -> Error {
    Error::ConflictError("该供应商已有同名配送模板".into())
}

pub(crate) fn template_blocked() -> Error {
    Error::BusinessLogicError("该模板仍被供给使用，请先为这些供给更换模板".into())
}

pub(crate) fn template_conflict() -> Error {
    Error::ConflictError("配送模板已被修改，请刷新后重试".into())
}

pub(crate) fn template_supplier_invalid() -> Error {
    Error::ValidationError("配送模板不属于所选供给的供应商".into())
}
