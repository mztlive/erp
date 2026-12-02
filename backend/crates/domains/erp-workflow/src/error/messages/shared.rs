use crate::Error;

pub(crate) fn load_registered_document_not_found() -> Error {
    Error::NotFound("业务单据未注册".into())
}

pub(crate) const NUMBER_REQUIRED: &str = "单据编号不能为空";
pub(crate) const NUMBER_TOO_LONG: &str = "单据编号过长";
pub(crate) const OBJECT_REQUIRED: &str = "业务对象ID不能为空";
pub(crate) const OBJECT_TOO_LONG: &str = "业务对象ID过长";
pub(crate) const ORGANIZATION_REQUIRED: &str = "责任组织不能为空";
pub(crate) const ORGANIZATION_TOO_LONG: &str = "责任组织过长";
pub(crate) const ROLE_REQUIRED: &str = "责任角色不能为空";
pub(crate) const ROLE_TOO_LONG: &str = "责任角色过长";
