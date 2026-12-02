//! 带参数的错误文案。

macro_rules! procurement_responsibility {
    (delete_not_found, $($args:tt)*) => {
        ::std::format!("{label}不存在或已删除，请重新选择", $($args)*)
    };
    (procurement_owner_failed, $($args:tt)*) => {
        ::std::format!("匹配采购负责人失败：同一层级存在多条启用的{rule_label}规则，请联系管理员调整", $($args)*)
    };
    (product_effective_revision_missing, $($args:tt)*) => {
        ::std::format!("商品 {} 缺少生效版本资料，请先维护商品档案", $($args)*)
    };
}

pub(crate) use procurement_responsibility;

macro_rules! purchase_order {
    (date_invalid, $($args:tt)*) => {
        ::std::format!("非法业务日期: {value}", $($args)*)
    };
    (ensure_bulk_direct_minimum_quantity_invalid, $($args:tt)*) => {
        ::std::format!("集采直发数量合计须不少于集采起订量 {minimum}", $($args)*)
    };
    (expense_line_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 行{error}", $($args)*)
    };
    (fee_amount_must_be_positive, $($args:tt)*) => {
        ::std::format!("第 {} 行费用金额必须大于 0", $($args)*)
    };
    (fulfillment_invalid, $($args:tt)*) => {
        ::std::format!("第 {} 行 {} 预计交付日 {expected} 晚于销售履约期限 {due}，请调整预计交付日", $($args)*)
    };
    (fulfillment_quantity_disallowed, $($args:tt)*) => {
        ::std::format!("第 {} 行 {} 已履约 {}，改后数量不能少于已履约数量。请办理采购退货", $($args)*)
    };
    (parse_optional_invalid, $($args:tt)*) => {
        ::std::format!("非法{field}: {value}", $($args)*)
    };
    (quantity_configuration_precision, $($args:tt)*) => {
        ::std::format!("{unit}的数量精度未配置，请检查计量单位", $($args)*)
    };
    (quantity_invalid, $($args:tt)*) => {
        ::std::format!("{unit}的分配数量{rule}", $($args)*)
    };
    (shipping_address_scope_invalid, $($args:tt)*) => {
        ::std::format!("收货地址 {} 不在该供给{}配送范围内", $($args)*)
    };
    (tax_rate_required, $($args:tt)*) => {
        ::std::format!("第 {} 行税率必须在 0 到 1 之间", $($args)*)
    };
    (warehouse_scope_invalid, $($args:tt)*) => {
        ::std::format!("目标仓库所在地区 {} 不在该供给{}配送范围内", $($args)*)
    };
}

pub(crate) use purchase_order;
