//! 按业务能力管理的错误文案。

pub(crate) mod access_control;

pub(crate) mod account_core {
    pub(crate) const ACCOUNT_AS_STR_CHARS_INVALID: &str = "账号长度不符合要求";
    pub(crate) const NAME_REQUIRED: &str = "账号名称不能为空";
    pub(crate) const NAME_TOO_LONG: &str = "账号名称过长";
}

pub(crate) mod account_support {
    pub(crate) const ENSURE_ACCOUNT_AVAILABLE_CONFLICT: &str = "账号已存在";

    pub(crate) const ADMIN_NOT_FOUND: &str = "管理员不存在";
}

pub(crate) mod auth {
    pub(crate) const CONTAINS_VALUE_CHARS_LOGIC_ERROR: &str = "账号长度不符合要求";
    pub(crate) const HANDLE_FAILED: &str = "密码处理失败";
    pub(crate) const HANDLE_TASK_FAILED: &str = "密码处理任务失败";
    pub(crate) const HASH_PASSWORD_HANDLE_FAILED: &str = "密码处理失败";
    pub(crate) const INVALID_SESSION_UNAUTHENTICATED: &str = "认证已失效";
    pub(crate) const PASSWORD_LOGIC_ERROR: &str = "密码不能为空";
    pub(crate) const PASSWORD_VERIFY_PASSWORD_ACCOUNT_BLOCKED: &str = "原密码不正确，请核对后重新输入";
    pub(crate) const REQUEST_NEW_PASSWORD_OLD_PASSWORD_INVALID_FIELD: &str = "新密码不能与原密码相同";
    pub(crate) const USER_UNAUTHENTICATED: &str = "用户名或密码错误";
    pub(crate) const VALIDATE_ADMIN_PASSWORD_WITH_MESSAGE: &str = "密码长度必须在6-32个字符之间";

    pub(crate) const CURRENT_PASSWORD_LENGTH_INVALID: &str = "原密码长度必须在6-32个字符之间";

    pub(crate) const NEW_PASSWORD_LENGTH_INVALID: &str = "新密码长度必须在6-32个字符之间";
}

pub(crate) mod authorization;

pub(crate) mod authorization_bundle {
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
}

pub(crate) mod business_ownership {
    use crate::Error;

    pub(crate) fn owner_organization_blocked() -> Error {
        Error::BusinessLogicError("负责人所属组织已停用".into())
    }

    pub(crate) fn owner_primary_organization_changed() -> Error {
        Error::ConflictError("负责人主属组织已变化，请重新创建".into())
    }

    pub(crate) fn owner_primary_organization_missing() -> Error {
        Error::BusinessLogicError("负责人缺少有效主属组织，请先维护组织成员".into())
    }

    pub(crate) fn owner_required() -> Error {
        Error::BusinessLogicError("业务负责人必须为有效后台账号".into())
    }
}

pub(crate) mod database_reset {
    use crate::Error;

    pub(crate) fn data_forbidden() -> Error {
        Error::Forbidden("仅启用的 admin 超级管理员可以清空演示数据库".into())
    }

    pub(crate) fn data_not_found() -> Error {
        Error::Forbidden("admin 账号不存在，拒绝清空数据库".into())
    }

    pub(crate) fn role_data_not_found() -> Error {
        Error::Forbidden("admin 超管角色不存在，拒绝清空数据库".into())
    }
}

pub(crate) mod iam {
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
}

pub(crate) mod organization;

pub(crate) mod organization_access {
    use crate::Error;

    pub(crate) fn organization_blocked() -> Error {
        Error::BusinessLogicError("目标业务组织已停用".into())
    }
}

pub(crate) mod organization_change {
    use crate::Error;

    pub(crate) fn membership_validity_valid_from_conflict() -> Error {
        Error::ConflictError("关系刚生效，请稍后再调岗".into())
    }

    pub(crate) fn organization_conflict() -> Error {
        Error::ConflictError("组织仍有成员或有效下级，请先完成交接".into())
    }

    pub(crate) fn organization_invalid() -> Error {
        Error::ValidationError("组织已停用".into())
    }

    pub(crate) fn organization_revision_overflow() -> Error {
        Error::Internal("组织版本溢出".into())
    }

    pub(crate) fn organization_scope_changed() -> Error {
        Error::ConflictError("组织范围已变化，请刷新后重试".into())
    }

    pub(crate) fn reason_required() -> Error {
        Error::ValidationError("必须填写不超过1000字的变更原因".into())
    }

    pub(crate) fn selection_owner_invalid() -> Error {
        Error::ValidationError("请选择负责人，或明确清除负责人".into())
    }

    pub(crate) fn selection_staff_invalid() -> Error {
        Error::ValidationError("请选择人员".into())
    }

    pub(crate) fn staff_duplicate() -> Error {
        Error::ValidationError("人员重复或为空".into())
    }

    pub(crate) fn submission_number_invalid() -> Error {
        Error::ValidationError("本次操作的提交编号格式无效，请刷新页面后重试".into())
    }

    pub(crate) fn user_organization_conflict() -> Error {
        Error::ConflictError("用户已属于该组织".into())
    }

    pub(crate) fn user_primary_organization_disallowed() -> Error {
        Error::ConflictError("同一用户主属组织有效期不得重叠".into())
    }
}

pub(crate) mod person_directory {
    use crate::Error;

    pub(crate) fn catalog_revision_too_long() -> Error {
        Error::ValidationError("目录授权版本过长".into())
    }

    pub(crate) fn catalog_scope_required() -> Error {
        Error::ValidationError("后续页必须携带目录范围版本".into())
    }

    pub(crate) fn data_scope_changed() -> Error {
        Error::ConflictError("DATA_SCOPE_CHANGED：数据范围已变化，请从第一页刷新".into())
    }

    pub(crate) fn maintenance_query_invalid() -> Error {
        Error::ValidationError("只允许维护后台账号查询资格".into())
    }

    pub(crate) fn maintenance_reason_invalid() -> Error {
        Error::ValidationError("维护原因须为 1 到 500 字".into())
    }

    pub(crate) fn manage_target_not_found() -> Error {
        Error::NotFound("后台账号不存在".into())
    }

    pub(crate) fn organization_not_found() -> Error {
        Error::ValidationError("组织筛选目标不存在或已停用".into())
    }

    pub(crate) fn page_size_invalid() -> Error {
        Error::ValidationError("页大小必须在 1 到 100 之间".into())
    }

    pub(crate) fn parse_requires_eligible_state() -> Error {
        Error::ValidationError("只有指定组织时才能包含下级".into())
    }

    pub(crate) fn query_conflict() -> Error {
        Error::ConflictError("查询资格已终止".into())
    }

    pub(crate) fn query_not_found() -> Error {
        Error::ConflictError("查询资格不存在，须先显式授予".into())
    }

    pub(crate) fn query_required() -> Error {
        Error::ValidationError("查询资格账号不能为空".into())
    }

    pub(crate) fn query_revision_changed() -> Error {
        Error::ConflictError("查询资格版本已变化".into())
    }

    pub(crate) fn search_chars_count_invalid() -> Error {
        Error::ValidationError("搜索词最多 200 个字符".into())
    }

    pub(crate) fn staff_catalog_invalid() -> Error {
        Error::ValidationError("后台人员目录不使用岗位资格记录".into())
    }

    pub(crate) fn staff_catalog_missing() -> Error {
        Error::Internal("人员目录版本索引缺少身份".into())
    }

    pub(crate) fn staff_catalog_query_invalid() -> Error {
        Error::ValidationError("后台人员目录无需查询资格".into())
    }

    pub(crate) fn staff_invalid() -> Error {
        Error::ValidationError("已选人员须为 1 到 100 项".into())
    }

    pub(crate) fn start_required() -> Error {
        Error::ValidationError("页码必须从 1 开始".into())
    }
}

pub(crate) mod person_directory_query {
    use crate::Error;

    pub(crate) fn catalog_organization_missing() -> Error {
        Error::ValidationError("目录组织筛选缺少主属关系查询".into())
    }

    pub(crate) fn query_limit_exceeded() -> Error {
        Error::ValidationError("页码超过查询上限".into())
    }

    pub(crate) fn staff_catalog_exceeded() -> Error {
        Error::ValidationError("人员目录超过查询上限，请收窄组织或搜索条件".into())
    }

    pub(crate) fn staff_catalog_mismatch() -> Error {
        Error::ValidationError("人员目录授权模型不匹配".into())
    }
}

pub(crate) mod person_profile_change {
    use crate::Error;

    pub(crate) fn role_required() -> Error {
        Error::ValidationError("修改角色必须提供原角色集合".into())
    }

    pub(crate) fn save_invalid() -> Error {
        Error::ValidationError("没有需要保存的修改".into())
    }

    pub(crate) fn staff_required() -> Error {
        Error::ValidationError("人员不能为空".into())
    }

    pub(crate) fn staff_role_changed() -> Error {
        Error::ConflictError("人员角色已变化，请刷新后重新编辑".into())
    }
}

pub(crate) mod portal {
    use crate::Error;

    pub(crate) fn active_base_is_deleted_unauthenticated() -> Error {
        Error::Unauthenticated("认证已失效".into())
    }

    pub(crate) fn password_verify_password_account_unauthenticated() -> Error {
        Error::Unauthenticated("原密码错误".into())
    }

    pub(crate) fn supplier_binding_changed() -> Error {
        Error::ConflictError("供应商账号绑定已变化，请刷新后重试".into())
    }

    pub(crate) fn supplier_changed() -> Error {
        Error::ConflictError("供应商账号已变化，请刷新后重试".into())
    }

    pub(crate) fn supplier_forbidden() -> Error {
        Error::Forbidden("当前供应商账号只允许查看".into())
    }

    pub(crate) fn supplier_not_found() -> Error {
        Error::NotFound("供应商账号不存在".into())
    }

    pub(crate) const SUPPLIER_REQUIRED: &str = "供应商标识不能为空";
    pub(crate) fn supplier_staff_restricted() -> Error {
        Error::Forbidden("供应商账号管理仅允许内部人员执行".into())
    }

    pub(crate) const SUPPLIER_TOO_LONG: &str = "供应商标识过长";
}

pub(crate) mod rbac {
    pub(crate) const ROLE_DISALLOWED: &str = "角色标识长度不能超过128个字符，请修改后重试";
    pub(crate) const ROLE_INVALID: &str = "持久化角色主体不是规范身份";
    pub(crate) const ROLE_REQUIRED: &str = "角色标识不能为空，请填写后重试";
    pub(crate) const ROLE_UNSUPPORTED: &str =
        "角色标识包含不支持的字符，仅支持字母、数字及下划线、短横线、点号";
    pub(crate) const SELECTION_ROLE_INVALID: &str = "至少选择一个角色";

    pub(crate) const CASBIN_POLICY_REVISION: &str = "casbin policy revision";
    pub(crate) const CASBIN_SUBJECT_POLICY: &str = "Casbin subject policy";
    pub(crate) const CASBIN_ROLE_BINDING: &str = "Casbin role binding";
    pub(crate) const CASBIN_ROLE_PERMISSION: &str = "Casbin role permission";

    pub(crate) const GRANT_SCOPE_NOT_COVERED: &str = "不能授予超出自身权限范围的角色或权限";

    pub(crate) const MANAGEMENT_SCOPE_NOT_COVERED: &str = "不能管理权限范围高于自身的账号或角色";
}

pub(crate) mod resource_access;

pub(crate) mod resource_grants {
    use crate::Error;

    pub(crate) fn claimed_event_not_found() -> Error {
        Error::NotFound("授权事件不存在".into())
    }

    pub(crate) fn revision_overflow() -> Error {
        Error::Internal("版本溢出".into())
    }

    pub(crate) fn revision_update_required() -> Error {
        Error::Internal("授权版本更新必须使用快照事务".into())
    }

    pub(crate) fn source_transaction_required() -> Error {
        Error::Internal("来源审计必须使用快照事务".into())
    }

    pub(crate) fn time_overflow() -> Error {
        Error::ValidationError("时间溢出".into())
    }

    pub(crate) fn token_required() -> Error {
        Error::ValidationError("领取令牌不能为空".into())
    }

    pub(crate) fn transaction_required() -> Error {
        Error::Internal("事件完成必须使用事务".into())
    }
}

pub(crate) mod role {
    pub(crate) const ROLE_DELETE_DISALLOWED: &str = "种子角色身份不符或已删除，不能自动修改";
    pub(crate) const ROLE_DISALLOWED: &str = "已停用角色不能分配";
    pub(crate) const ROLE_NAME_REQUIRED: &str = "角色名称不能为空";
    pub(crate) const ROLE_NAME_TOO_LONG: &str = "角色名称过长";
    pub(crate) const SYSTEM_ROLE_DELETE_DISALLOWED: &str = "系统角色不能删除";
    pub(crate) const SYSTEM_ROLE_DISALLOWED: &str = "系统角色不能修改";
    pub(crate) const SYSTEM_ROLE_UNSUPPORTED: &str = "系统内置角色不支持在当前页面直接分配，请联系管理员";
}

pub(crate) mod role_template {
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
}

pub(crate) mod shared {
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
}
