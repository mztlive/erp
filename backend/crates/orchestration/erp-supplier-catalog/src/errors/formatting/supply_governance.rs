macro_rules! format_message {
    (connection_failed, $($args:tt)*) => {
        ::std::format!("连接检查失败：{}", $($args)*)
    };
    (deployment_blocked, $($args:tt)*) => {
        ::std::format!("{}: {}", $($args)*)
    };
}

pub(crate) use format_message;
