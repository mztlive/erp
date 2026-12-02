pub(crate) const ROLE_DISALLOWED: &str = "角色标识长度不能超过128个字符，请修改后重试";
pub(crate) const ROLE_INVALID: &str = "持久化角色主体不是规范身份";
pub(crate) const ROLE_REQUIRED: &str = "角色标识不能为空，请填写后重试";
pub(crate) const ROLE_UNSUPPORTED: &str = "角色标识包含不支持的字符，仅支持字母、数字及下划线、短横线、点号";
pub(crate) const SELECTION_ROLE_INVALID: &str = "至少选择一个角色";

pub(crate) const CASBIN_POLICY_REVISION: &str = "casbin policy revision";
pub(crate) const CASBIN_SUBJECT_POLICY: &str = "Casbin subject policy";
pub(crate) const CASBIN_ROLE_BINDING: &str = "Casbin role binding";
pub(crate) const CASBIN_ROLE_PERMISSION: &str = "Casbin role permission";

pub(crate) const GRANT_SCOPE_NOT_COVERED: &str = "不能授予超出自身权限范围的角色或权限";

pub(crate) const MANAGEMENT_SCOPE_NOT_COVERED: &str = "不能管理权限范围高于自身的账号或角色";
