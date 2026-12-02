macro_rules! format_message {
    (product_command_failed, $($args:tt)*) => {
        ::std::format!("商品交接命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;
