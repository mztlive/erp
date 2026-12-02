macro_rules! format_message {
    (supplier_read_failed, $($args:tt)*) => {
        ::std::format!("供应商消息读取失败：{} ({})", $($args)*)
    };
}

pub(crate) use format_message;
