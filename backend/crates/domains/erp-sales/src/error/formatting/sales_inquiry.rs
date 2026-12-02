macro_rules! format_message {
    (value_trim_chars_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为空且不得超过 {max} 字符", $($args)*)
    };
}

pub(crate) use format_message;
