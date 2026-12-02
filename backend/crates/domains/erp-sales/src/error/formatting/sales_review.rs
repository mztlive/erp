macro_rules! format_message {
    (sales_order_current_revision_changed, $($args:tt)*) => {
        ::std::format!("销售单当前版本已变更：期望 {}，实际 {}", $($args)*)
    };
    (sales_order_current_revision_missing, $($args:tt)*) => {
        ::std::format!("销售单当前版本第 {} 行缺少实物或服务资料，请核对原单后再办理变更", $($args)*)
    };
}

pub(crate) use format_message;
