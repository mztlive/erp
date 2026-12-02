//! 带参数的错误文案。

macro_rules! order_to_cash {
    (approval_unsupported, $($args:tt)*) => {
        ::std::format!("该{}不支持此审批操作，请从对应审批待办办理", $($args)*)
    };
}

pub(crate) use order_to_cash;

macro_rules! sales_change {
    (fulfillment_quantity_disallowed, $($args:tt)*) => {
        ::std::format!("{label} 已履约 {}，改后数量不能低于已履约数量。请办理销售退货/售后单", $($args)*)
    };
}

pub(crate) use sales_change;

macro_rules! sales_inquiry {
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

pub(crate) use sales_inquiry;
