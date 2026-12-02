macro_rules! format_message {
    (supplier_unsupported, $($args:tt)*) => {
        ::std::format!("当前供应商尚不支持自动{label}，请联系管理员核实处理方式；系统未发送请求", $($args)*)
    };
}

pub(crate) use format_message;
