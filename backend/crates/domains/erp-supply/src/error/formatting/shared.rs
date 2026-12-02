macro_rules! format_message {
    (required_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (shared_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{label}过长", $($args)*)
    };
}

pub(crate) use format_message;
