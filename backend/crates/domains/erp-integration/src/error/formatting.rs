//! 带参数的错误文案。

macro_rules! scope {
    (data_scope_changed_detail, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{detail}", $($args)*)
    };
}

pub(crate) use scope;

macro_rules! shared {
    (selection_staff_disallowed, $($args:tt)*) => {
        ::std::format!("{field}请选择具体人员，不能填写当前账号简称", $($args)*)
    };
}

pub(crate) use shared;

macro_rules! task_decision {
    (allow_zero_version_invalid, $($args:tt)*) => {
        ::std::format!("{label}必须大于 0", $($args)*)
    };
    (decimal_version_invalid, $($args:tt)*) => {
        ::std::format!("{label}必须为十进制整数字符串", $($args)*)
    };
    (value_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (value_len_max_invalid, $($args:tt)*) => {
        ::std::format!("{label}过长", $($args)*)
    };
    (value_trim_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为空白", $($args)*)
    };
}

pub(crate) use task_decision;
