macro_rules! format_message {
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

pub(crate) use format_message;
