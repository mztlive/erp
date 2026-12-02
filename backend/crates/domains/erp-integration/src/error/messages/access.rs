use crate::Error;

pub(crate) fn assignee_organization_missing() -> Error {
    Error::ValidationError("处理人缺少有效内部组织".into())
}

pub(crate) fn assignee_selection_disallowed() -> Error {
    Error::ValidationError("处理人请选择具体人员，不能填写当前账号简称".into())
}
