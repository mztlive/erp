macro_rules! format_message {
    (portal_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{field}过长", $($args)*)
    };
    (required_id_normalize_required_text, $($args:tt)*) => {
        ::std::format!("{field}不能为空", $($args)*)
    };
}

pub(crate) use format_message;
