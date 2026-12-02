macro_rules! format_message {
    (required_value_chars_invalid, $($args:tt)*) => {
        ::std::format!("{label}{}且不超过 256 字", $($args)*)
    };
}

pub(crate) use format_message;
