macro_rules! format_message {
    (data_scope_changed_detail, $($args:tt)*) => {
        ::std::format!("DATA_SCOPE_CHANGED：{detail}", $($args)*)
    };
}

pub(crate) use format_message;
