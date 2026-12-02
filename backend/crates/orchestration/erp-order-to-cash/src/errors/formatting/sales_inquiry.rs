macro_rules! format_message {
    (freight_invalid, $($args:tt)*) => {
        ::std::format!("{}：请填写运费，已含运费填写 0", $($args)*)
    };
    (procurement_unavailable, $($args:tt)*) => {
        ::std::format!("无法自动分派采购，请检查采购责任配置：{reason}", $($args)*)
    };
    (product_inquiry_mismatch, $($args:tt)*) => {
        ::std::format!("{}：商品与原询价行不一致", $($args)*)
    };
    (row_error_source_message, $($args:tt)*) => {
        ::std::format!("{source}：{message}", $($args)*)
    };
    (source_message, $($args:tt)*) => {
        ::std::format!("{source}：{message}", $($args)*)
    };
    (source_message_invalid, $($args:tt)*) => {
        ::std::format!("{source}：{message}", $($args)*)
    };
    (supplier_product_duplicate, $($args:tt)*) => {
        ::std::format!("{}：同一供应商的商品回复重复，请只保留一份", $($args)*)
    };
}

pub(crate) use format_message;
