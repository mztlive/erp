macro_rules! format_message {
    (quantity_err, $($args:tt)*) => {
        ::std::format!("数量须为正数且最多 {scale} 位小数", $($args)*)
    };
}

pub(crate) use format_message;
