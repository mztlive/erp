//! 带参数的错误文案。

macro_rules! inventory {
    (expected_data_movement_type_invalid, $($args:tt)*) => {
        ::std::format!("流水类型 {} 的方向必须为 {}", $($args)*)
    };
    (reason_line_required, $($args:tt)*) => {
        ::std::format!("调整原因 {} 的明细方向必须为 {}", $($args)*)
    };
}

pub(crate) use inventory;

macro_rules! scope {
    (data_scope_changed, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{}", $($args)*)
    };
}

pub(crate) use scope;
