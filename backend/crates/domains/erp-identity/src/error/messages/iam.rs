use crate::Error;

pub(crate) fn account_is_active_backoffice_forbidden() -> Error {
    Error::Forbidden("账号已失效".into())
}

pub(crate) fn binding_system_unsupported() -> Error {
    Error::Forbidden("已绑定系统内置角色的账号不支持在当前页面修改，请联系管理员".into())
}

pub(crate) fn data_forbidden() -> Error {
    Error::Forbidden("仅 admin 超级管理员可以清空演示数据库".into())
}

pub(crate) fn data_permission_forbidden() -> Error {
    Error::Forbidden("清空数据库需要内建超级管理员权限".into())
}

pub(crate) fn delete_blocked() -> Error {
    Error::BusinessLogicError("账号已删除，请使用 init-admin 修复超级管理员".into())
}

pub(crate) fn dto_invalid() -> Error {
    Error::ValidationError("超级管理员账号不合法".into())
}

pub(crate) fn ensure_all_roles_assignable_role_not_found() -> Error {
    Error::BusinessLogicError("角色不存在或已停用".into())
}

pub(crate) fn generate_builtin_roles_permission_configuration_changed() -> Error {
    Error::ConflictError("权限配置已变化，请重新加载岗位模板后生成".into())
}

pub(crate) fn into_validated_parts_invalid() -> Error {
    Error::ValidationError("管理员账号不合法".into())
}

pub(crate) const LOGIN_DISALLOWED: &str = "不能停用当前登录账号";
pub(crate) fn name_required() -> Error {
    Error::ValidationError("超级管理员名称不能为空".into())
}

pub(crate) fn permission_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：权限已变化，请刷新".into())
}

pub(crate) fn permission_configuration_changed() -> Error {
    Error::ConflictError("权限配置已变化，请重新加载岗位模板".into())
}

pub(crate) fn query_permission_required() -> Error {
    Error::ValidationError("功能资格查询必须指定具体权限".into())
}

pub(crate) fn reload_snapshot_rbac() -> Error {
    Error::Rbac("授权策略持续变化，无法加载稳定快照，请稍后重试".into())
}

pub(crate) fn revision_transaction_changed() -> Error {
    Error::Rbac("授权策略版本已变化，无法在当前事务中证明授权快照".into())
}

pub(crate) fn role_command_disallowed() -> Error {
    Error::Forbidden("超级管理员角色不能通过种子命令配置".into())
}

pub(crate) const ROLE_CONTEXT_MISSING: &str = "管理员角色授权上下文缺少角色集合";
pub(crate) fn role_not_found() -> Error {
    Error::NotFound("角色不存在".into())
}

pub(crate) fn submission_result_rbac() -> Error {
    Error::Rbac("授权策略提交结果未知，当前进程已停止授权，请重启服务".into())
}

pub(crate) const SYSTEM_CONFIGURATION_UNAVAILABLE: &str =
    "账号存在但不属于系统管理员，无法按启动配置创建超级管理员";
pub(crate) fn system_role_delete_disallowed() -> Error {
    Error::Forbidden("系统角色不能删除".into())
}

pub(crate) fn system_role_disallowed() -> Error {
    Error::Forbidden("系统角色不能修改".into())
}

pub(crate) fn system_role_unsupported() -> Error {
    Error::Forbidden("系统内置角色或已停用角色不支持在当前页面直接分配，请联系管理员".into())
}

pub(crate) const SYSTEM_UNAVAILABLE: &str = "账号存在但不属于系统管理员，无法初始化为超级管理员";
