macro_rules! format_message {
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

pub(crate) use format_message;
