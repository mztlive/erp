use crate::Error;

pub(crate) fn position_not_found() -> Error {
    Error::ValidationError("所选内建岗位不存在或已失效，请刷新页面后重新选择".into())
}

pub(crate) fn position_selection_disallowed() -> Error {
    Error::ValidationError("内建岗位不能重复选择".into())
}

pub(crate) fn position_template_required() -> Error {
    Error::ValidationError("财务岗位必须从综合财务模板派生".into())
}

pub(crate) fn selection_position_invalid() -> Error {
    Error::ValidationError("请选择有效的内建岗位".into())
}
