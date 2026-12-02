//! 带参数的错误文案。

macro_rules! authorization {
    (field_invalid, $($args:tt)*) => {
        ::std::format!("授权责任字段{field}类型无效", $($args)*)
    };
}

pub(crate) use authorization;

macro_rules! catalog {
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

pub(crate) use catalog;

macro_rules! portal {
    (normalized_validation, $($args:tt)*) => {
        ::std::format!("{field}不能为空", $($args)*)
    };
    (normalized_value_validation, $($args:tt)*) => {
        ::std::format!("{field}标识不能含首尾空白", $($args)*)
    };
    (object_revision_changed, $($args:tt)*) => {
        ::std::format!("{field}所选对象或版本已变化，请重新核对", $($args)*)
    };
    (revision_must_be_positive, $($args:tt)*) => {
        ::std::format!("{field}审核版本必须为正数", $($args)*)
    };
    (revision_required, $($args:tt)*) => {
        ::std::format!("{field}标识与有效版本必须成对提供", $($args)*)
    };
    (sku_image_validation, $($args:tt)*) => {
        ::std::format!("SKU {} 须补充自身图片或商品公共图片后提交", $($args)*)
    };
    (sku_quantity_out_of_range, $($args:tt)*) => {
        ::std::format!("SKU {} 包装数量超出基础单位精度", $($args)*)
    };
    (sku_quantity_unit_out_of_range_precision, $($args:tt)*) => {
        ::std::format!("SKU {} 可供数量超出单位精度", $($args)*)
    };
    (sku_specification_disallowed, $($args:tt)*) => {
        ::std::format!("SKU {} 规格名不得包含 | 或 =，规格值不得包含 |", $($args)*)
    };
    (sku_unit_blocked, $($args:tt)*) => {
        ::std::format!("SKU {} 单位尚未匹配", $($args)*)
    };
    (sku_unit_mismatch, $($args:tt)*) => {
        ::std::format!("SKU {} 计量单位与公司档案不一致，请先确认单位换算关系或退回供应商修改", $($args)*)
    };
    (value_chars_count_validation, $($args:tt)*) => {
        ::std::format!("{field}过长", $($args)*)
    };
    (value_trim_chars_invalid, $($args:tt)*) => {
        ::std::format!("{label}为空或过长", $($args)*)
    };
}

pub(crate) use portal;
