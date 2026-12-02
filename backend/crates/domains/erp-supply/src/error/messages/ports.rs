use crate::Error;

pub(crate) fn address_blocked() -> Error {
    Error::BusinessLogicError("地址或支付条件需要重新核验".into())
}

pub(crate) fn amount_overflow() -> Error {
    Error::ValidationError("下单预检金额溢出".into())
}

pub(crate) fn ensure_address_ready_invalid() -> Error {
    Error::ValidationError("请补齐已核验的收件坐标".into())
}

pub(crate) fn ensure_connected_supplier_invalid() -> Error {
    Error::ValidationError("供应商订单不属于原始根单".into())
}

pub(crate) fn ensure_valid_invalid() -> Error {
    Error::ValidationError("收件纬度尚未核验".into())
}

pub(crate) fn line_owner_mismatch() -> Error {
    Error::ValidationError("下单预检存在无归属明细".into())
}

pub(crate) fn line_procurement_invalid() -> Error {
    Error::ValidationError("下单预检明细未完整覆盖冻结采购行".into())
}

pub(crate) fn merge_supplier_missing() -> Error {
    Error::ConflictError("新订单关系缺失历史供应商订单".into())
}

pub(crate) fn merge_tracking_revision_conflict() -> Error {
    Error::ConflictError("订单关系版本超限".into())
}

pub(crate) fn name_trim_phone_invalid() -> Error {
    Error::ValidationError("请补齐冻结收件资料及联系电话".into())
}

pub(crate) fn node_map_supplier_invalid() -> Error {
    Error::ValidationError("供应商订单关系尚不完整".into())
}

pub(crate) fn order_invalid() -> Error {
    Error::ValidationError("收件经度尚未核验".into())
}

pub(crate) fn ports_supplier_invalid() -> Error {
    Error::ValidationError("供应商订单关系存在循环".into())
}

pub(crate) fn procurement_mismatch() -> Error {
    Error::ValidationError("原订单树与冻结采购行不一致".into())
}

pub(crate) fn procurement_quantity_invalid() -> Error {
    Error::ValidationError("冻结采购行身份或数量无效".into())
}

pub(crate) fn procurement_required() -> Error {
    Error::ValidationError("冻结采购行不能为空".into())
}

pub(crate) fn product_quantity_blocked() -> Error {
    Error::BusinessLogicError("商品数量、采购限制或报价未通过下单核验".into())
}

pub(crate) const RECORD_PROCUREMENT_BLOCKED: &str = "资金保障记录未覆盖原采购执行批准的预算";
pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("同一订单关系版本返回不同内容".into())
}

pub(crate) fn scope_invalid() -> Error {
    Error::ValidationError("收件坐标基准、范围或城市区县尚未核验".into())
}

pub(crate) fn seen_insert_value_invalid() -> Error {
    Error::ValidationError("订单跟踪冻结行重复".into())
}

pub(crate) fn selection_supplier_invalid() -> Error {
    Error::ValidationError("请逐级选择并确认供应商四级收货地址".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::ValidationError("供应商根单不能再有父单".into())
}

pub(crate) fn supplier_fulfillment_failed() -> Error {
    Error::Internal("供应商履约订单范围端口未接线".into())
}

pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("供应商叶子订单未完整核实".into())
}

pub(crate) fn supplier_line_duplicate() -> Error {
    Error::ValidationError("供应商订单明细身份、数量或重复映射无效".into())
}

pub(crate) fn supplier_line_missing() -> Error {
    Error::ValidationError("供应商订单缺少明细数量证据".into())
}

pub(crate) fn supplier_line_owner_mismatch() -> Error {
    Error::ValidationError("供应商订单存在无归属明细".into())
}

pub(crate) fn supplier_missing() -> Error {
    Error::ValidationError("供应商父订单缺失".into())
}

pub(crate) fn supplier_node_missing() -> Error {
    Error::ValidationError("供应商订单缺少原根节点".into())
}

pub(crate) fn supplier_order_no_empty() -> Error {
    Error::ValidationError("供应商订单号为空或重复".into())
}

pub(crate) fn supplier_product_out_of_range() -> Error {
    Error::BusinessLogicError("供应商商品金额或运费超出已批准执行范围".into())
}

pub(crate) fn supplier_quantity_conflict() -> Error {
    Error::ConflictError("供应商订单历史关系、数量或确认事实发生冲突".into())
}

pub(crate) fn supplier_quantity_invalid() -> Error {
    Error::ValidationError("供应商订单拆分数量与冻结采购行不守恒".into())
}

pub(crate) fn supplier_quantity_overflow() -> Error {
    Error::ValidationError("供应商订单数量溢出".into())
}

pub(crate) fn supplier_revision_mismatch() -> Error {
    Error::ConflictError("供应商根单或订单关系版本不一致".into())
}

pub(crate) fn supplier_shipping_address_changed() -> Error {
    Error::BusinessLogicError("供应商收货地址已变化，请重新确认四级地址".into())
}

pub(crate) fn supplier_shipping_address_invalid() -> Error {
    Error::ValidationError("请完整确认供应商四级收货地址".into())
}

pub(crate) fn validate_amounts_invalid() -> Error {
    Error::ValidationError("下单预检总额溢出".into())
}

pub(crate) fn validate_root_supplier_missing() -> Error {
    Error::ValidationError("缺少原始供应商根单".into())
}
