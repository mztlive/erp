//! 带参数的错误文案。

macro_rules! supplier_after_sales {
    (api_refund_disallowed, $($args:tt)*) => {
        ::std::format!("API 退款动作已绑定其他{label}，不能覆盖", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("序列化售后关联失败: {e}", $($args)*)
    };
}

pub(crate) use supplier_after_sales;

macro_rules! supplier_api_orders {
    (supplier_unsupported, $($args:tt)*) => {
        ::std::format!("当前供应商尚不支持自动{label}，请联系管理员核实处理方式；系统未发送请求", $($args)*)
    };
}

pub(crate) use supplier_api_orders;

macro_rules! supplier_messages {
    (supplier_read_failed, $($args:tt)*) => {
        ::std::format!("供应商消息读取失败：{} ({})", $($args)*)
    };
}

pub(crate) use supplier_messages;
