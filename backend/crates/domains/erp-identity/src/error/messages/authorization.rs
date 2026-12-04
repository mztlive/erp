use crate::Error;

pub(crate) fn allows_approval_definition_invalid() -> Error {
    Error::ValidationError("未知审批定义入口".into())
}

pub(crate) fn approval_definition_conflict() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：审批定义授权目标或执行阶段已失效".into())
}

pub(crate) fn approval_definition_invalid() -> Error {
    Error::ValidationError("审批定义主体类型未登记".into())
}

pub(crate) fn approval_definition_missing() -> Error {
    Error::ValidationError("审批定义动作缺少真实主体类型".into())
}

pub(crate) fn approval_definition_service_required() -> Error {
    Error::ValidationError("审批定义必须使用服务端确认的主体类型候选".into())
}

pub(crate) fn approval_definition_transaction_required() -> Error {
    Error::ValidationError("审批定义授权必须使用快照事务".into())
}

pub(crate) fn approval_instance_conflict() -> Error {
    Error::ConflictError("审批实例管理取证期间发生变化".into())
}

pub(crate) fn approval_invalid() -> Error {
    Error::ValidationError("审批决定的冻结类型未登记".into())
}

pub(crate) fn approval_missing() -> Error {
    Error::ValidationError("审批管理实例事实缺失".into())
}

pub(crate) fn approval_read_forbidden() -> Error {
    Error::Forbidden("没有审批单据的读取资格".into())
}

pub(crate) fn approval_read_required() -> Error {
    Error::ValidationError("审批管理读取必须使用快照事务".into())
}

pub(crate) fn approval_source_forbidden() -> Error {
    Error::Forbidden("审批真实来源不在当前可读取范围内".into())
}

pub(crate) fn approval_source_invalid() -> Error {
    Error::ValidationError("审批升级的真实来源与主体类型错配".into())
}

pub(crate) fn approval_source_mismatch() -> Error {
    Error::ValidationError("审批冻结类型与真实授权来源不匹配".into())
}

pub(crate) fn approval_source_missing() -> Error {
    Error::ValidationError("审批升级候选缺少真实来源资源身份".into())
}

pub(crate) fn approval_source_read_missing() -> Error {
    Error::ValidationError("审批来源缺少活动读取边界".into())
}

pub(crate) fn approval_source_required() -> Error {
    Error::ValidationError("审批管理必须加载唯一完整来源".into())
}

pub(crate) fn approval_source_restricted() -> Error {
    Error::ValidationError("审批升级候选只能提供唯一真实来源引用".into())
}

pub(crate) fn approval_source_role_missing() -> Error {
    Error::Forbidden("审批管理的真实来源缺少完整同角色资格".into())
}

pub(crate) fn approval_source_scope_invalid() -> Error {
    Error::ValidationError("审批来源范围未加载".into())
}

pub(crate) fn approval_source_scope_missing() -> Error {
    Error::ValidationError("缺少审批管理来源范围".into())
}

pub(crate) fn approval_task_invalid() -> Error {
    Error::ValidationError("审批决定的冻结实例与任务类型不符".into())
}

pub(crate) fn approval_task_read_forbidden() -> Error {
    Error::Forbidden("当前账号不具备审批任务读取资格".into())
}

pub(crate) fn authorization_file_invalid() -> Error {
    Error::ValidationError("未知授权文件入口".into())
}

pub(crate) fn authorization_query_invalid() -> Error {
    Error::ValidationError("授权查询模型非法".into())
}

pub(crate) fn binding_query_invalid() -> Error {
    Error::ValidationError("仅功能操作不绑定查询".into())
}

pub(crate) fn boundary_is_current_executor_invalid() -> Error {
    Error::ValidationError("目标检查跨越执行阶段".into())
}

pub(crate) fn boundary_is_some_and_is_current_invalid() -> Error {
    Error::ValidationError("操作检查跨越执行阶段".into())
}

pub(crate) fn bson_code_unavailable() -> Error {
    Error::ValidationError("授权关联无法编码为 BSON".into())
}

pub(crate) fn candidate_source_approval_source_missing() -> Error {
    Error::ValidationError("审批升级缺少完整真实来源引用".into())
}

pub(crate) fn code_unavailable() -> Error {
    Error::ValidationError("Mapping 固定阶段无法编码".into())
}

pub(crate) fn collection_contains_invalid() -> Error {
    Error::ValidationError("事实关联集合非法".into())
}

pub(crate) fn condition_source_invalid() -> Error {
    Error::ValidationError("来源入口须使用固定来源分区条件".into())
}

pub(crate) fn configuration_selection_not_configured() -> Error {
    Error::ValidationError("当前账号尚未配置选品所需的数据范围，请联系权限管理员".into())
}

pub(crate) fn create_record_changed() -> Error {
    Error::ValidationError("创建或变更候选不能替代已有记录事实".into())
}

pub(crate) fn customer_query_missing() -> Error {
    Error::Forbidden("客户质量查询缺少客户列表资格".into())
}

pub(crate) fn customer_query_scope_missing() -> Error {
    Error::ValidationError("客户质量查询缺少独立客户范围".into())
}

pub(crate) fn data_invalid() -> Error {
    Error::ValidationError("仅功能资格的操作没有数据条件".into())
}

pub(crate) fn file_invalid() -> Error {
    Error::ValidationError("授权文件入口与文档目标错配".into())
}

pub(crate) fn file_role_missing() -> Error {
    Error::Forbidden("账号缺少授权文件的同角色完整资格".into())
}

pub(crate) fn file_transaction_required() -> Error {
    Error::ValidationError("授权文件必须使用快照事务".into())
}

pub(crate) fn flatten_object_conflict() -> Error {
    Error::ConflictError(ASSIGNMENT_EXPIRED.into())
}

pub(crate) fn freeze_source_invalid() -> Error {
    Error::ValidationError("Mapping 来源过深或过多".into())
}

pub(crate) fn get_invalid() -> Error {
    Error::ValidationError("缺少必要授权事实".into())
}

pub(crate) fn ids_invalid() -> Error {
    Error::ValidationError("授权目标不能为空".into())
}

pub(crate) fn ids_len_invalid() -> Error {
    Error::ValidationError("单次最多检查 1000 个目标".into())
}

pub(crate) fn inner_model_same_stages_invalid() -> Error {
    Error::ValidationError("Mapping 描述在构造后改变".into())
}

pub(crate) fn inventory_source_mismatch() -> Error {
    Error::ValidationError("库存调整来源与真实仓库不一致".into())
}

pub(crate) fn load_candidate_source_invalid() -> Error {
    Error::ValidationError("候选来源关系未登记".into())
}

pub(crate) fn loaded_values_invalid() -> Error {
    Error::ValidationError("单值和多值授权事实不能同时提供".into())
}

pub(crate) fn management_stages_query_invalid() -> Error {
    Error::ValidationError("此查询没有管理动作过滤".into())
}

pub(crate) fn mapping_model_facts_invalid() -> Error {
    Error::ValidationError("Mapping 未声明所需事实维度".into())
}

pub(crate) fn mapping_resource_mismatch() -> Error {
    Error::ValidationError("业务事实映射与授权资源不匹配".into())
}

pub(crate) fn matches_key_as_str_invalid() -> Error {
    Error::ValidationError("Mapping 固定准备必须只读".into())
}

pub(crate) fn node_query_invalid() -> Error {
    Error::ValidationError("授权查询嵌套超限".into())
}

pub(crate) fn object_conflict() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：对象事实已改变".into())
}

pub(crate) fn object_missing() -> Error {
    Error::ValidationError("授权对象事实缺失或规模超限".into())
}

pub(crate) fn object_not_found() -> Error {
    Error::NotFound("对象不存在或必要目标不完整".into())
}

pub(crate) fn object_owner_mismatch() -> Error {
    Error::Forbidden("操作包含不可访问的对象或目标归属".into())
}

pub(crate) fn object_parse_invalid() -> Error {
    Error::ValidationError("无对象操作不解析数据条件".into())
}

pub(crate) fn object_read_disallowed() -> Error {
    Error::ValidationError("无对象目标不能读取事实".into())
}

pub(crate) fn object_write_required() -> Error {
    Error::ValidationError("对象写入授权必须使用快照事务".into())
}

pub(crate) fn organization_configuration_invalid() -> Error {
    Error::ValidationError("此入口不提供组织配置范围".into())
}

pub(crate) fn organization_configuration_required() -> Error {
    Error::ValidationError("组织配置范围必须使用快照事务".into())
}

pub(crate) fn permission_output_disallowed() -> Error {
    Error::ValidationError("此权限不允许份额输出".into())
}

pub(crate) fn permission_output_unsupported() -> Error {
    Error::ValidationError("此权限不支持受限输出".into())
}

pub(crate) fn permission_query_unsupported() -> Error {
    Error::ValidationError("此权限不支持查询".into())
}

pub(crate) fn permission_source_invalid() -> Error {
    Error::ValidationError("此权限没有固定来源规则".into())
}

pub(crate) fn permission_task_unsupported() -> Error {
    Error::ValidationError("此权限不支持精确任务".into())
}

pub(crate) fn permission_unsupported() -> Error {
    Error::ValidationError("此权限不支持该授权目标".into())
}

pub(crate) fn query_binding_missing() -> Error {
    Error::ValidationError("缺少查询 Mapping 绑定".into())
}

pub(crate) fn query_field_required() -> Error {
    Error::ValidationError("受限查询必须声明有效字段及行主键".into())
}

pub(crate) fn query_invalid() -> Error {
    Error::ValidationError("受限查询需要独立整账过滤".into())
}

pub(crate) fn query_mapping_failed() -> Error {
    Error::Internal("测试查询映射不可执行".into())
}

pub(crate) fn query_missing() -> Error {
    Error::ValidationError("缺少查询授权复验依据".into())
}

pub(crate) fn query_output_invalid() -> Error {
    Error::ValidationError("存在性查询只允许输出行主键".into())
}

pub(crate) fn query_permission_invalid() -> Error {
    Error::ValidationError("查询权限与根 Mapping 资源错配".into())
}

pub(crate) fn query_read_invalid() -> Error {
    Error::ValidationError("此查询没有完整根读取计划".into())
}

pub(crate) fn query_source_invalid() -> Error {
    Error::ValidationError("本查询不提供此来源份额".into())
}

pub(crate) fn query_work_item_invalid() -> Error {
    Error::ValidationError("此查询不提供工作项操作展示资格".into())
}

pub(crate) fn read_invalid() -> Error {
    Error::ValidationError("目标读取跨越执行阶段".into())
}

pub(crate) fn read_missing() -> Error {
    Error::ValidationError("目标读取缺少执行边界".into())
}

pub(crate) fn read_resource_mismatch() -> Error {
    Error::ValidationError("读取授权资源与查询记录不匹配".into())
}

pub(crate) fn record_disallowed() -> Error {
    Error::ValidationError("Mapping 固定准备不得改变根记录集合".into())
}

pub(crate) fn record_resource_invalid() -> Error {
    Error::ValidationError("记录授权与 Mapping 资源错配".into())
}

pub(crate) fn relation_source_invalid() -> Error {
    Error::ValidationError("Mapping 来源未在启动描述中登记".into())
}

pub(crate) fn require_definition_approval_definition_missing() -> Error {
    Error::Forbidden("账号缺少审批定义动作或该主体类型的管理资格".into())
}

pub(crate) fn require_policy_bundle_file_invalid() -> Error {
    Error::ValidationError("授权文件检查跨越执行阶段".into())
}

pub(crate) fn require_work_item_qualification_forbidden() -> Error {
    Error::Forbidden("目标账号不存在或已失效".into())
}

pub(crate) fn require_work_item_qualification_role_task_forbidden() -> Error {
    Error::Forbidden("目标账号不具备同角色完整任务执行资格".into())
}

pub(crate) fn required_is_subset_mapping_invalid() -> Error {
    Error::ValidationError("Mapping 缺少登记的必需事实".into())
}

pub(crate) fn requirement_approval_invalid() -> Error {
    Error::ValidationError("审批管理的冻结主体类型未登记".into())
}

pub(crate) fn requirement_approval_source_invalid() -> Error {
    Error::ValidationError("审批管理的完整来源集合不符".into())
}

pub(crate) fn requirement_approval_source_missing() -> Error {
    Error::ValidationError("审批管理缺少真实业务来源".into())
}

pub(crate) fn resource_permission_invalid() -> Error {
    Error::ValidationError("目标资源与权限错配".into())
}

pub(crate) fn result_service_invalid() -> Error {
    Error::ValidationError("授权结果属于其他服务目录".into())
}

pub(crate) fn role_approval_forbidden() -> Error {
    Error::Forbidden("当前账号不具备该主体类型的同角色完整审批管理资格".into())
}

pub(crate) fn role_organization_forbidden() -> Error {
    Error::Forbidden("授权管理需要同角色完整资格和公司组织范围".into())
}

pub(crate) fn role_permission_forbidden() -> Error {
    Error::Forbidden("账号或启用角色不具备本操作的完整权限".into())
}

pub(crate) fn role_source_forbidden() -> Error {
    Error::Forbidden("没有启用角色提供来源入口的完整权限".into())
}

pub(crate) fn role_task_forbidden() -> Error {
    Error::Forbidden("当前账号不具备同角色完整任务办理资格".into())
}

pub(crate) fn scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：授权范围已变化，请重新读取".into())
}

pub(crate) fn scope_conflict() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：管理范围已到期，请重新读取".into())
}

pub(crate) fn scope_parse_disallowed() -> Error {
    Error::ValidationError("财务根不能作为订单范围解析".into())
}

pub(crate) fn scope_parse_missing() -> Error {
    Error::ValidationError("缺少范围解析".into())
}

pub(crate) fn selection_permission_forbidden() -> Error {
    Error::Forbidden("当前账号没有查看选品所需资料的权限，请联系权限管理员".into())
}

pub(crate) fn source_binding_invalid() -> Error {
    Error::ValidationError("同一来源关系绑定多个资源".into())
}

pub(crate) fn source_binding_missing() -> Error {
    Error::ValidationError("缺少来源 Facts 绑定".into())
}

pub(crate) fn source_condition_source_invalid() -> Error {
    Error::ValidationError("此入口不使用来源分区规则".into())
}

pub(crate) fn source_disallowed() -> Error {
    Error::ValidationError("候选不能提供现存来源的授权事实".into())
}

pub(crate) fn source_duplicate() -> Error {
    Error::ValidationError("来源身份错配或重复".into())
}

pub(crate) fn source_invalid() -> Error {
    Error::ValidationError("Mapping 来源在构造后改变".into())
}

pub(crate) fn source_missing() -> Error {
    Error::ValidationError("缺少必要来源关系".into())
}

pub(crate) fn source_object_disallowed() -> Error {
    Error::ValidationError("任一来源不能授权完整对象".into())
}

pub(crate) fn source_object_query_disallowed() -> Error {
    Error::ValidationError("任一来源不能用于完整对象查询".into())
}

pub(crate) fn source_object_required() -> Error {
    Error::ValidationError("来源 Mapping 必须提供完整对象".into())
}

pub(crate) fn source_output_disallowed() -> Error {
    Error::ValidationError("任一来源不能输出完整对象".into())
}

pub(crate) fn source_permission_approval_source_invalid() -> Error {
    Error::ValidationError("审批管理的真实来源未接入授权".into())
}

pub(crate) fn source_plans_source_missing() -> Error {
    Error::ValidationError("缺少来源 Mapping".into())
}

pub(crate) fn source_resource_invalid() -> Error {
    Error::ValidationError("来源 Facts 与资源错配".into())
}

pub(crate) fn source_resource_mismatch() -> Error {
    Error::ValidationError("来源 Mapping 与登记资源不一致".into())
}

pub(crate) fn source_resource_output_invalid() -> Error {
    Error::ValidationError("来源 Mapping 资源或输出错配".into())
}

pub(crate) fn task_forbidden() -> Error {
    Error::Forbidden("当前账号不具备任务真实申请的业务资格".into())
}

pub(crate) fn task_invalid() -> Error {
    Error::ValidationError("任务材料真实申请类型未登记".into())
}

pub(crate) fn task_object_invalid() -> Error {
    Error::ValidationError("任务类型或业务对象未登记完整办理资格".into())
}

pub(crate) fn task_procurement_invalid() -> Error {
    Error::ValidationError("任务采购来源范围未加载".into())
}

pub(crate) fn task_read_forbidden() -> Error {
    Error::Forbidden("当前账号不具备任务材料读取资格".into())
}

pub(crate) fn task_revision_conflict() -> Error {
    Error::ConflictError("任务版本已改变".into())
}

pub(crate) fn task_revision_required() -> Error {
    Error::ValidationError("必须提供精确任务版本".into())
}

pub(crate) fn task_service_required() -> Error {
    Error::ValidationError("任务形成资格必须使用服务端候选".into())
}

pub(crate) fn task_service_restricted() -> Error {
    Error::ValidationError("任务资格候选只能提供服务端种类和来源类型".into())
}

pub(crate) fn task_source_forbidden() -> Error {
    Error::Forbidden("任务真实来源不在当前可读取范围内".into())
}

pub(crate) fn task_source_invalid() -> Error {
    Error::ValidationError("任务业务来源身份或资源不符".into())
}

pub(crate) fn task_source_missing() -> Error {
    Error::ValidationError("任务缺少完整真实业务来源".into())
}

pub(crate) fn task_source_required() -> Error {
    Error::ValidationError("任务业务来源必须唯一且完整".into())
}

pub(crate) fn task_supplier_invalid() -> Error {
    Error::ValidationError("任务的真实供应商申请种类未登记".into())
}

pub(crate) fn task_transaction_missing() -> Error {
    Error::ValidationError("任务资格检查缺少原事务边界".into())
}

pub(crate) fn time_conflict() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：静态时间边界已到期".into())
}

pub(crate) fn transaction_read_invalid() -> Error {
    Error::ValidationError("授权要求可核验的事务或读取阶段".into())
}

pub(crate) fn unavailable_failed() -> Error {
    Error::Internal("测试授权设施不可用".into())
}

pub(crate) fn valid_until_is_some_and_until_conflict() -> Error {
    Error::ConflictError(CANDIDATE_ASSIGNMENT_EXPIRED.into())
}

pub(crate) fn validate_rule_source_invalid() -> Error {
    Error::ValidationError("授权来源嵌套超限".into())
}

pub(crate) fn withdraw_invalid() -> Error {
    Error::ValidationError("普通撤回的冻结业务类型未登记".into())
}

pub(crate) fn withdraw_submission_forbidden() -> Error {
    Error::Forbidden("撤回需要原提交人或完整运行管理及独立库存详情资格".into())
}

pub(crate) fn operation_read_requires_snapshot() -> crate::Error {
    crate::Error::ValidationError("无对象操作及其业务读取必须使用快照事务".into())
}

pub(crate) fn write_requires_snapshot() -> crate::Error {
    crate::Error::ValidationError("写入授权必须使用快照事务".into())
}

pub(crate) const CANDIDATE_ASSIGNMENT_EXPIRED: &str = "DATA_SCOPE_CHANGED：候选归属已到期";

pub(crate) const ASSIGNMENT_EXPIRED: &str = "DATA_SCOPE_CHANGED：对象责任关系已到期";

pub(crate) fn unknown_identity_directory() -> Error {
    Error::ValidationError("未知身份目录资源".into())
}

pub(crate) fn owner_mapping_existence_check_missing() -> Error {
    Error::ValidationError("主属关系映射必须提供存在性校验".into())
}

pub(crate) fn unsupported_directory_fact() -> Error {
    Error::ValidationError("身份目录不支持此事实维度".into())
}

pub(crate) fn directory_relation_missing() -> Error {
    Error::ValidationError("身份目录没有来源关系".into())
}

pub(crate) fn material_kind_mismatch() -> Error {
    Error::ValidationError("当前操作权限与申请类型不匹配，请刷新页面后重试".into())
}

pub(crate) fn material_supplier_inactive() -> Error {
    Error::Forbidden("供应商已停用".into())
}
