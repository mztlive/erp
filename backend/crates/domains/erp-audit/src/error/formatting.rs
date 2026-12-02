//! 带参数的错误文案。

macro_rules! audit_log {
    (normalized_snapshot_normalized_snapshot_with_message, $($args:tt)*) => {
        ::std::format!("{field}包含非法字符", $($args)*)
    };
}

pub(crate) use audit_log;
