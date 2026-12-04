use crate::Error;

pub(crate) fn scope_target_missing() -> Error {
    Error::ValidationError("范围目标在对应身份域不存在或已删除".into())
}

pub(crate) const ACCESS_CONTROL_NORMALIZE_REQUIRED_TEXT: &str = "操作者ID不能为空";
pub(crate) const ACTOR_ID_TOO_LONG: &str = "操作者ID过长";
pub(crate) fn access_control_selection_invalid() -> Error {
    Error::ValidationError("请选择有效业务单据".into())
}

pub(crate) const AUDIT_EVENT_NORMALIZE_REQUIRED_TEXT: &str = "动作过长";
pub(crate) fn configuration_data_scope_unsupported() -> Error {
    Error::ValidationError("所选操作暂不支持配置数据范围，请核对授权设置".into())
}

pub(crate) fn data_scope_unsupported() -> Error {
    Error::ValidationError("该业务模块暂不支持设置数据范围，请联系权限管理员".into())
}

pub(crate) fn ensure_granted_actions_selection_invalid() -> Error {
    Error::ValidationError("请选择此人当前具备的操作".into())
}

pub(crate) fn export_selection_invalid() -> Error {
    Error::ValidationError("导出须选择1至100个角色或人员".into())
}

pub(crate) const FIELD_CHANGED: &str = "变更字段名不能为空";
pub(crate) const FIELD_CHANGED_TOO_LONG: &str = "变更字段名过长";
pub(crate) fn file_changed() -> Error {
    Error::ConflictError("审核文件或目标事实已变化，请重新预览".into())
}

pub(crate) fn legacy_scope_invalid() -> Error {
    Error::ValidationError("旧版数据范围无法执行，请联系权限管理员重新配置该操作的范围".into())
}

pub(crate) fn legacy_scope_replacement_required(user: &str, resource: &str, action: &str) -> Error {
    Error::ValidationError(format!(
        "人员 {user} 的 {resource}/{action} 仍使用旧版数据范围，请在人员资料中核对并确认替换"
    ))
}

pub(crate) const MODE_IDS_INVALID: &str = "显式模式必须指定目标，动态模式不得混入静态目标";
pub(crate) const NAME_REQUIRED: &str = "操作者名称不能为空";
pub(crate) const NAME_TOO_LONG: &str = "操作者名称过长";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "动作不能为空";
pub(crate) const OBJECT_REQUIRED: &str = "对象类型不能为空";
pub(crate) const OBJECT_TOO_LONG: &str = "对象类型过长";
pub(crate) const ORGANIZATION_REQUIRED: &str =
    "内部组织显式或本人组织模式必须明确是否包含下级，其他模式不得设置";
pub(crate) const ORGANIZATION_SCOPE_REQUIRED: &str = "组织范围必须指定目标模式";
pub(crate) fn pagination_required() -> Error {
    Error::ValidationError("页码必须大于0，分页大小必须在1-100之间".into())
}

pub(crate) fn permission_invalid() -> Error {
    Error::ValidationError("此人没有该业务操作权限".into())
}

pub(crate) fn permission_missing() -> Error {
    Error::ValidationError("缺少操作权限".into())
}

pub(crate) fn read_unsupported() -> Error {
    Error::ValidationError("历史读取消费者不支持跨维度附加授权".into())
}

pub(crate) fn request_idempotency_key_len_invalid() -> Error {
    Error::ValidationError("操作号必须为1至128字节".into())
}

pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("授权版本已变化，请重新预览".into())
}

pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("授权版本超限".into())
}

pub(crate) fn role_not_found() -> Error {
    Error::NotFound("所选角色不存在".into())
}

pub(crate) fn role_permission_forbidden() -> Error {
    Error::Forbidden("没有启用角色提供本操作的完整权限".into())
}

pub(crate) const ROLE_REQUIRED: &str = "责任角色不能为空";
pub(crate) const ROLE_TOO_LONG: &str = "责任角色过长";
pub(crate) fn sales_order_invalid() -> Error {
    Error::ValidationError("具体单据检查支持销售单查看和修改；其他操作请检查配置".into())
}

pub(crate) fn scope_invalid() -> Error {
    Error::ValidationError("附加授权的范围设置不完整，请补齐所选操作要求的范围".into())
}

pub(crate) const SCOPE_NAME_REQUIRED: &str = "范围目标必须为稳定身份，不允许通配符或显示名称";
pub(crate) const SCOPE_ORGANIZATION_DISALLOWED: &str = "公司、本人及协作范围不得携带组织目标设置";
pub(crate) const SCOPE_ORGANIZATION_UNSUPPORTED: &str = "动态范围仅支持内部组织";
pub(crate) fn scope_owner_invalid() -> Error {
    Error::ValidationError("本人及协作范围只适用于业务负责人维度".into())
}

pub(crate) const SCOPE_REQUIRED: &str = "范围目标不能为空";
pub(crate) const SCOPE_TOO_LONG: &str = "范围目标过长";
pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("请选择操作，附加授权最多32项".into())
}

pub(crate) fn selection_save_required() -> Error {
    Error::ValidationError("附加授权必须选择本次保存的操作和完整范围".into())
}

pub(crate) fn selection_staff_invalid() -> Error {
    Error::ValidationError("请选择需要检查的人员".into())
}

pub(crate) fn staff_not_found() -> Error {
    Error::ValidationError("人员不存在".into())
}

pub(crate) fn tree_as_ref_expect_invalid() -> Error {
    Error::ValidationError("目标部门已停用".into())
}

pub(crate) fn user_fact_staff_not_found() -> Error {
    Error::ValidationError("所选后台人员不存在或已停用，请刷新后重新选择".into())
}

pub(crate) fn write_invalid() -> Error {
    Error::ValidationError("审计写入动作未登记".into())
}
