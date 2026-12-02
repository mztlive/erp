macro_rules! format_message {
    (required_text_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为空", $($args)*)
    };
    (take_existing_conflict, $($args:tt)*) => {
        ::std::format!("{label}已变化，请刷新后重试", $($args)*)
    };
}

pub(crate) use format_message;
