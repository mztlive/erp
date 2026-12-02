macro_rules! format_message {
    (value_trim_len_invalid, $($args:tt)*) => {
        ::std::format!("请填写{label}，长度不得超过 1500 字节", $($args)*)
    };
}

pub(crate) use format_message;
