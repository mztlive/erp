macro_rules! format_message {
    (expected_data_movement_type_invalid, $($args:tt)*) => {
        ::std::format!("流水类型 {} 的方向必须为 {}", $($args)*)
    };
    (reason_line_required, $($args:tt)*) => {
        ::std::format!("调整原因 {} 的明细方向必须为 {}", $($args)*)
    };
}

pub(crate) use format_message;
