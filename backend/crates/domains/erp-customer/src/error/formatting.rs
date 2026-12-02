//! 带参数的错误文案。

macro_rules! customer {
    (create_customer_disallowed, $($args:tt)*) => {
        ::std::format!("创建客户时不能引用既有{}", $($args)*)
    };
    (data_scope_changed_detail, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{detail}", $($args)*)
    };
    (existing_id_invalid, $($args:tt)*) => {
        ::std::format!("已有{}信息不完整，请刷新页面后重试", $($args)*)
    };
    (has_required_value_invalid, $($args:tt)*) => {
        ::std::format!("{}不能为空", $($args)*)
    };
    (message, $($args:tt)*) => {
        ::std::format!("{message}，请收窄授权范围", $($args)*)
    };
    (revision_required, $($args:tt)*) => {
        ::std::format!("修订时必须提供{label}版本", $($args)*)
    };
    (submission_disallowed, $($args:tt)*) => {
        ::std::format!("同一{}不能重复提交", $($args)*)
    };
    (time_restricted, $($args:tt)*) => {
        ::std::format!("同一时间只能有一个默认{}", $($args)*)
    };
}

pub(crate) use customer;
