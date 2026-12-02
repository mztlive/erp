macro_rules! format_message {
    (empty_tier_error_invalid, $($args:tt)*) => {
        ::std::format!("档位「{}」准备失败：{reason}；原陈列保持不变", $($args)*)
    };
    (ensure_picked_coverage_invalid, $($args:tt)*) => {
        ::std::format!("以下勾选已失效: {}", $($args)*)
    };
    (ensure_refs_qualified_invalid, $($args:tt)*) => {
        ::std::format!("以下陈列已失效: {}", $($args)*)
    };
    (ensure_revision_match_invalid, $($args:tt)*) => {
        ::std::format!("以下陈列修订已变化: {}", $($args)*)
    };
    (field_unsupported, $($args:tt)*) => {
        ::std::format!("不支持的排序字段: {field}", $($args)*)
    };
    (result_read_unreadable, $($args:tt)*) => {
        ::std::format!("幂等结果无法读取: {error}", $($args)*)
    };
    (result_save_unavailable, $($args:tt)*) => {
        ::std::format!("幂等结果无法保存: {error}", $($args)*)
    };
    (staff_organization_invalid, $($args:tt)*) => {
        ::std::format!("人员或组织条件非法: {other}", $($args)*)
    };
}

pub(crate) use format_message;
