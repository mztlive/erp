macro_rules! format_message {
    (normalized_snapshot_normalized_snapshot_with_message, $($args:tt)*) => {
        ::std::format!("{field}包含非法字符", $($args)*)
    };
}

pub(crate) use format_message;
