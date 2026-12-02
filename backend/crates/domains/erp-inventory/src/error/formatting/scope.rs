macro_rules! format_message {
    (data_scope_changed, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{}", $($args)*)
    };
}

pub(crate) use format_message;
