macro_rules! format_message {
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

pub(crate) use format_message;
