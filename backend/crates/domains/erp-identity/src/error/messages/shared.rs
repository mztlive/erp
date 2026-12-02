use crate::Error;

pub(crate) const LOGIN_DISALLOWED: &str = "账号已停用，不能参与需要可登录身份的业务操作";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT_REF: &str = "目标过长";
pub(crate) fn normalize_required_text_ref_id_invalid() -> Error {
    Error::ValidationError("目标身份不能带首尾空白".into())
}

pub(crate) const NORMALIZE_REQUIRED_TEXT_REF_ID_NORMALIZE_REQUIRED_TEXT_REF: &str = "目标不能为空";
pub(crate) const ORGANIZATION_NAME_REQUIRED: &str = "组织名称不能为空";
pub(crate) const ORGANIZATION_NAME_TOO_LONG: &str = "组织名称过长";
pub(crate) fn staff_binding_duplicate() -> Error {
    Error::ValidationError("重复人员绑定或角色数超过100".into())
}

pub(crate) fn staff_not_found() -> Error {
    Error::NotFound("人员不存在".into())
}

pub(crate) fn system_role_duplicate() -> Error {
    Error::ValidationError("系统角色或重复角色不能写入策略文件".into())
}
