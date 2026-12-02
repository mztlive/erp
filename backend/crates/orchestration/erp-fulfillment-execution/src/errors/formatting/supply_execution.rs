macro_rules! format_message {
    (revision_changed, $($args:tt)*) => {
        ::std::format!("{object}版本已变化，请刷新后重试", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("调查证据序列化失败: {error}", $($args)*)
    };
    (supplier_command_failed, $($args:tt)*) => {
        ::std::format!("供应商订单交接命令序列化失败: {error}", $($args)*)
    };
}

pub(crate) use format_message;
