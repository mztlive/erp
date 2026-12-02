use crate::Error;

pub(crate) fn file_role_invalid() -> Error {
    Error::ValidationError("单文件最多100个角色、100个人员绑定和200项业务范围".into())
}

pub(crate) fn file_system_disallowed() -> Error {
    Error::Forbidden("策略文件不能管理系统、停用或已删除角色".into())
}

pub(crate) fn import_file_unsupported() -> Error {
    Error::ValidationError("当前导入文件格式不支持角色继承，请在原角色管理页面操作".into())
}

pub(crate) fn permission_role_disallowed() -> Error {
    Error::Forbidden("不能管理或授予超出自身权限的角色".into())
}

pub(crate) fn role_binding_unsupported() -> Error {
    Error::ValidationError("角色绑定中包含非后台账号，暂不支持通过文件导入".into())
}

pub(crate) fn role_file_unsupported() -> Error {
    Error::ValidationError("存在角色继承关系，暂不支持通过当前格式文件管理".into())
}

pub(crate) fn role_not_found() -> Error {
    Error::ValidationError("所选角色不存在，请核对后重试".into())
}

pub(crate) fn role_number_required() -> Error {
    Error::ValidationError("新建角色的编号必须以 policy- 开头，请修改后重试".into())
}

pub(crate) fn role_permission_invalid() -> Error {
    Error::ValidationError("单个角色最多1000项权限".into())
}

pub(crate) fn role_record_missing() -> Error {
    Error::ValidationError("部分角色信息缺失但仍存在授权记录，请先清理异常角色后再导入".into())
}

pub(crate) fn role_staff_exceeded() -> Error {
    Error::ValidationError("角色影响人员超过1000人，请分批调整后再使用文件导入".into())
}

pub(crate) fn scope_staff_not_found() -> Error {
    Error::NotFound("范围人员不存在".into())
}

pub(crate) fn staff_binding_disallowed() -> Error {
    Error::ValidationError("人员绑定含失效角色，不能生成完整导出".into())
}

pub(crate) fn staff_binding_missing() -> Error {
    Error::ValidationError("人员绑定角色缺失".into())
}

pub(crate) fn staff_binding_unsupported() -> Error {
    Error::ValidationError("人员绑定中包含非角色权限项，暂不支持通过文件导入".into())
}

pub(crate) fn staff_data_scope_invalid() -> Error {
    Error::ValidationError("人员数据范围的更新方式须明确设为 replace，请核对文件后重试".into())
}

pub(crate) fn staff_number_required() -> Error {
    Error::ValidationError("人员编号不能为空、过长或包含不支持的特殊字符，请检查后重试".into())
}

pub(crate) fn staff_resource_duplicate() -> Error {
    Error::ValidationError("人员资源动作重复，替换边界重叠".into())
}

pub(crate) fn submission_number_conflict() -> Error {
    Error::ConflictError("本次提交编号已被其他授权配置使用，请刷新后重新提交".into())
}

pub(crate) fn system_role_disallowed() -> Error {
    Error::ValidationError("系统角色不能通过策略文件分配".into())
}
