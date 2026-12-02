//! 带参数的错误文案。

macro_rules! access_control {
    (data_scope_invalid, $($args:tt)*) => {
        ::std::format!("此操作不接受独立数据范围：{text}", $($args)*)
    };
    (data_scope_unsupported, $($args:tt)*) => {
        ::std::format!("所选操作不支持按{dimension}设置数据范围，请调整授权范围", $($args)*)
    };
    (field_quantity_changed, $($args:tt)*) => {
        ::std::format!("变更字段名数量不能超过 {MAX_CHANGED_FIELDS}", $($args)*)
    };
    (organization_restricted, $($args:tt)*) => {
        ::std::format!("{} 的本人基础只能使用内部组织", $($args)*)
    };
    (read_invalid, $($args:tt)*) => {
        ::std::format!("{} 的历史读取只适用于读取", $($args)*)
    };
    (read_organization_restricted, $($args:tt)*) => {
        ::std::format!("{} 的历史读取只能使用内部组织", $($args)*)
    };
    (require_action_data_scope_invalid, $($args:tt)*) => {
        ::std::format!("此操作不接受独立数据范围：{}", $($args)*)
    };
    (runtime_source_scope_source_invalid, $($args:tt)*) => {
        ::std::format!("{} 的范围来源未登记", $($args)*)
    };
    (scope_catalog_invalid, $($args:tt)*) => {
        ::std::format!("{} 的范围定义不在目录中", $($args)*)
    };
    (scope_disallowed, $($args:tt)*) => {
        ::std::format!("{}范围不允许携带范围目标", $($args)*)
    };
    (scope_duplicate, $($args:tt)*) => {
        ::std::format!("{} 范围定义重复", $($args)*)
    };
    (scope_invalid, $($args:tt)*) => {
        ::std::format!("{permission} 同时声明了范围和无范围动作", $($args)*)
    };
    (scope_mismatch, $($args:tt)*) => {
        ::std::format!("{} 的范围类型不一致", $($args)*)
    };
    (scope_missing, $($args:tt)*) => {
        ::std::format!("{} 缺少范围维度或类型", $($args)*)
    };
    (scope_quantity_disallowed, $($args:tt)*) => {
        ::std::format!("范围目标数量不能超过 {MAX_TARGETS}", $($args)*)
    };
    (scope_required, $($args:tt)*) => {
        ::std::format!("{}范围必须至少指定一个范围目标", $($args)*)
    };
    (scope_source_invalid, $($args:tt)*) => {
        ::std::format!("{} 的范围来源无效或成环", $($args)*)
    };
    (scope_unsupported, $($args:tt)*) => {
        ::std::format!("此业务不支持「{}」范围，请选择其他范围类型", $($args)*)
    };
    (source_scope_unsupported, $($args:tt)*) => {
        ::std::format!("{} 不支持来源 {} 的范围维度", $($args)*)
    };
    (spec_default_self_matches_invalid, $($args:tt)*) => {
        ::std::format!("{} 不能声明本人基础", $($args)*)
    };
    (validate_catalog_scope_invalid, $($args:tt)*) => {
        ::std::format!("{permission} 的无范围分类无效", $($args)*)
    };
}

pub(crate) use access_control;

macro_rules! authorization {
    (facts_is_subset_mapping_invalid, $($args:tt)*) => {
        ::std::format!("Mapping {}（{}）缺少必需事实 {:?}", $($args)*)
    };
    (permission_missing, $($args:tt)*) => {
        ::std::format!("当前账号缺少 {permission} 权限", $($args)*)
    };
    (permission_unsupported, $($args:tt)*) => {
        ::std::format!("此权限不支持 query：{permission}", $($args)*)
    };
    (query_binding_duplicate, $($args:tt)*) => {
        ::std::format!("查询 Mapping 重复绑定：{permission}", $($args)*)
    };
    (query_missing, $($args:tt)*) => {
        ::std::format!("缺少查询 Mapping：{permission}", $($args)*)
    };
    (require_facts_permission_missing, $($args:tt)*) => {
        ::std::format!("缺少判断访问权限所需的{fact}信息，请联系管理员核对该记录", $($args)*)
    };
    (resource_binding_duplicate, $($args:tt)*) => {
        ::std::format!("资源 Facts 重复绑定：{resource}", $($args)*)
    };
    (resource_invalid, $($args:tt)*) => {
        ::std::format!("未知或无需 Facts 的资源：{resource}", $($args)*)
    };
    (resource_missing, $($args:tt)*) => {
        ::std::format!("缺少资源 Facts：{}", $($args)*)
    };
    (source_missing, $($args:tt)*) => {
        ::std::format!("缺少固定来源 Mapping：{}", $($args)*)
    };
    (source_scope_missing, $($args:tt)*) => {
        ::std::format!("缺少来源范围：{entry} -> {source}", $($args)*)
    };
    (task_missing, $($args:tt)*) => {
        ::std::format!("缺少任务 Facts：{resource}", $($args)*)
    };
    (validate_rule_invalid, $($args:tt)*) => {
        ::std::format!("Mapping {}（{}）缺少固定事实 {:?}", $($args)*)
    };
}

pub(crate) use authorization;

macro_rules! authorization_bundle {
    (permission_invalid, $($args:tt)*) => {
        ::std::format!("未登记的权限：{permission}", $($args)*)
    };
    (staff_batch_missing, $($args:tt)*) => {
        ::std::format!("人员 {} 在批次完成后缺少 {required}", $($args)*)
    };
    (staff_save_missing, $($args:tt)*) => {
        ::std::format!("人员 {} 已保存的 {required} 范围缺少当前动作资格，请先治理后导出", $($args)*)
    };
}

pub(crate) use authorization_bundle;

macro_rules! iam {
    (ensure_admin_password_length_invalid, $($args:tt)*) => {
        ::std::format!("{label}密码长度必须在6-32个字符之间", $($args)*)
    };
}

pub(crate) use iam;

macro_rules! organization {
    (configuration_owner_not_configured, $($args:tt)*) => {
        ::std::format!("{}未配置有效负责人，请在组织与人员中设置负责人", $($args)*)
    };
    (leader_on_path_invalid, $($args:tt)*) => {
        ::std::format!("申请人没有所属{label}，请检查组织配置或审批流程", $($args)*)
    };
}

pub(crate) use organization;

macro_rules! portal {
    (portal_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{field}过长", $($args)*)
    };
    (required_id_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{field}不能为空", $($args)*)
    };
}

pub(crate) use portal;
