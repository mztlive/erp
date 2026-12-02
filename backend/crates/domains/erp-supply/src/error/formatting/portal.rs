macro_rules! format_message {
    (value_trim_len_invalid, $($args:tt)*) => {
        ::std::format!("{name}为空或超出长度", $($args)*)
    };
}

pub(crate) use format_message;
