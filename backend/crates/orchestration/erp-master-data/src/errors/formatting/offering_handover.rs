macro_rules! format_message {
    (command_serialization_failed, $($args:tt)*) => {
        ::std::format!("供给交接命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;
