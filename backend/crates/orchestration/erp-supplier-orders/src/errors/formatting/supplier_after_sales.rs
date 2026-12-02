macro_rules! format_message {
    (api_refund_disallowed, $($args:tt)*) => {
        ::std::format!("API 退款动作已绑定其他{label}，不能覆盖", $($args)*)
    };
    (serialization_failed, $($args:tt)*) => {
        ::std::format!("序列化售后关联失败: {e}", $($args)*)
    };
}

pub(crate) use format_message;
