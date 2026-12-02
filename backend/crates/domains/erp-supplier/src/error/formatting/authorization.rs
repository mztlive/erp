macro_rules! format_message {
    (field_invalid, $($args:tt)*) => {
        ::std::format!("授权责任字段{field}类型无效", $($args)*)
    };
}

pub(crate) use format_message;
