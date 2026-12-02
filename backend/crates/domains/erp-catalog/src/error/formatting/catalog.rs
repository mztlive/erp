macro_rules! format_message {
    (actual_expected_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 列应为「{expected}」，请使用原产品报价表模板", $($args)*)
    };
    (owners_iter_any_blocked, $($args:tt)*) => {
        ::std::format!("条码已被其他在用SKU使用: {barcode}", $($args)*)
    };
    (product_specification_blocked, $($args:tt)*) => {
        ::std::format!("所选商品规格已不可售或资料已更新，请刷新公司商品池后重新选择（涉及 {} 项）", $($args)*)
    };
    (sku_query_invalid, $($args:tt)*) => {
        ::std::format!("一次最多查询 {MAX_REQUESTED_SKUS} 个 SKU", $($args)*)
    };
    (value_is_some_and_quantity_invalid, $($args:tt)*) => {
        ::std::format!("{label}必须大于零", $($args)*)
    };
    (value_is_some_and_to_decimal_invalid, $($args:tt)*) => {
        ::std::format!("{label}不能为负数", $($args)*)
    };
}

pub(crate) use format_message;
