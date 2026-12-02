use crate::Error;

pub(crate) const ACTOR_REQUIRED: &str = "操作人不能为空";
pub(crate) const ACTOR_TOO_LONG: &str = "操作人身份过长";
pub(crate) fn applicant_leader_organization_invalid() -> Error {
    Error::ValidationError("申请人所属组织路径不完整，请检查组织配置".into())
}

pub(crate) fn approval_owner_missing() -> Error {
    Error::ValidationError("审批负责人缺少审批读取或决定权限，请联系管理员配置角色".into())
}

pub(crate) fn approval_owner_not_found() -> Error {
    Error::ValidationError("审批负责人账号不存在或已停用，请调整负责人".into())
}

pub(crate) fn catalog_organization_exceeded() -> Error {
    Error::ValidationError("目录组织索引超过 10000 项，请收窄范围或组织条件".into())
}

pub(crate) fn db_accounts_find_by_id_invalid() -> Error {
    Error::ValidationError("接收人不是有效后台账号".into())
}

pub(crate) fn end_start_required() -> Error {
    Error::ValidationError("有效期结束必须晚于开始".into())
}

pub(crate) fn leader_on_path_organization_invalid() -> Error {
    Error::ValidationError("申请人所属组织或上级组织已停用，请调整所属组织".into())
}

pub(crate) fn organization_configuration_out_of_range() -> Error {
    Error::Forbidden("目标超出组织配置管理边界".into())
}

pub(crate) fn organization_conflict() -> Error {
    Error::ConflictError("组织仍有未结业务，请先完成交接".into())
}

pub(crate) fn organization_disallowed() -> Error {
    Error::ValidationError("组织父子关系不得形成环".into())
}

pub(crate) fn organization_duplicate() -> Error {
    Error::ValidationError("组织身份重复".into())
}

pub(crate) fn organization_exceeded() -> Error {
    Error::ValidationError("组织路径循环或超过100级，请检查组织配置".into())
}

pub(crate) fn organization_invalid() -> Error {
    Error::ValidationError("申请人尚未设置所属组织，请在组织与人员中调整部门".into())
}

pub(crate) fn organization_node_not_found() -> Error {
    Error::ValidationError("组织节点不存在".into())
}

pub(crate) fn organization_owner_invalid() -> Error {
    Error::ValidationError("组织负责人未设置".into())
}

pub(crate) fn query_organization_forbidden() -> Error {
    Error::Forbidden("当前账号不可查询内部组织负责人".into())
}

pub(crate) const REASON_CHANGED: &str = "变更原因不能为空";
pub(crate) const REASON_CHANGED_TOO_LONG: &str = "变更原因过长";
pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("授权版本已变化，请刷新后重试".into())
}

pub(crate) fn role_context_missing() -> Error {
    Error::ValidationError("缺少角色授予上下文".into())
}

pub(crate) fn staff_changed() -> Error {
    Error::ConflictError("人员姓名已变化，请刷新后重新编辑".into())
}

pub(crate) fn staff_organization_exceeded() -> Error {
    Error::ValidationError("人员组织查询超过 10000 项".into())
}

pub(crate) fn staff_organization_out_of_range() -> Error {
    Error::Forbidden("人员超出组织配置管理边界".into())
}

pub(crate) fn staff_organization_required() -> Error {
    Error::ValidationError("人员组织查询必须限定账号或组织".into())
}

pub(crate) fn submission_number_changed() -> Error {
    Error::ConflictError("本次提交编号已用于其他组织变更，请刷新后重新发起".into())
}

pub(crate) fn user_primary_organization_conflict() -> Error {
    Error::ConflictError("用户存在重叠主属组织关系".into())
}
