macro_rules! format_message {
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

pub(crate) use format_message;
