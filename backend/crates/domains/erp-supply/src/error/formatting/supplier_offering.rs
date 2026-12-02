macro_rules! format_message {
    (date_invalid, $($args:tt)*) => {
        ::std::format!("非法业务日期: {value}", $($args)*)
    };
    (expected_net_net_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("{label}供给价含税/不含税换算不一致", $($args)*)
    };
    (gross_to_decimal_is_sign_negative_invalid, $($args:tt)*) => {
        ::std::format!("{label}供给价不能为负", $($args)*)
    };
    (parse_minimum_order_quantity_invalid, $($args:tt)*) => {
        ::std::format!("非法集采起订量: {value}", $($args)*)
    };
    (parse_unit_price_invalid, $($args:tt)*) => {
        ::std::format!("非法{label}: {value}", $($args)*)
    };
    (quantity_invalid, $($args:tt)*) => {
        ::std::format!("非法数量: {value}", $($args)*)
    };
    (serialization_command_failed, $($args:tt)*) => {
        ::std::format!("序列化供给命令指纹失败: {error}", $($args)*)
    };
    (tax_rate_invalid, $($args:tt)*) => {
        ::std::format!("非法进项税率: {raw}", $($args)*)
    };
    (values_len_max_count_invalid, $($args:tt)*) => {
        ::std::format!("{label}最多 {max_count} 项", $($args)*)
    };
}

pub(crate) use format_message;
