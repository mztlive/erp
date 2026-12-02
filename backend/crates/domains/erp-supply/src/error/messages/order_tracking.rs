use crate::Error;

pub(crate) fn complete_delivery_coverage_supplier_shipment_blocked() -> Error {
    Error::BusinessLogicError("供应商子单只覆盖部分发货行，请拆分核对后处理".into())
}

pub(crate) fn ensure_current_observation_shipment_blocked() -> Error {
    Error::BusinessLogicError("订单已经存在真实分批发货，请沿原履约流程处理取消".into())
}

pub(crate) fn ensure_leaf_quantities_blocked() -> Error {
    Error::BusinessLogicError("包裹不属于当前已核实子单，请核对再次拆单".into())
}

pub(crate) fn line_quantity_duplicate() -> Error {
    Error::ValidationError("包裹明细重复或数量无效".into())
}

pub(crate) fn line_source_invalid() -> Error {
    Error::ValidationError("包裹明细不属于该来源子单".into())
}

pub(crate) fn observation_order_id_base_conflict() -> Error {
    Error::ConflictError("订单跟踪观察已变化，请重新查询".into())
}

pub(crate) fn quantity_exceeded() -> Error {
    Error::BusinessLogicError("包裹累计数量超过所属子单的核实数量".into())
}

pub(crate) fn shipment_blocked() -> Error {
    Error::BusinessLogicError("相关子单尚未全部核实取消，或存在发货、返款待核实，请先处理原单".into())
}

pub(crate) fn shipment_missing() -> Error {
    Error::ValidationError("按量发货缺少稳定包裹身份".into())
}

pub(crate) fn shipment_quantity_invalid() -> Error {
    Error::ValidationError("子单发货数量超限".into())
}

pub(crate) fn shipment_record_mismatch() -> Error {
    Error::ConflictError("包裹对应的原发货记录不一致".into())
}

pub(crate) fn shipment_record_missing() -> Error {
    Error::ValidationError("包裹缺少真实发货记录".into())
}

pub(crate) fn shipment_source_missing() -> Error {
    Error::ValidationError("按量发货缺少来源订单或数量明细".into())
}

pub(crate) fn shipment_source_order_no_observation_blocked() -> Error {
    Error::BusinessLogicError("包裹所属子单尚未完整核实，请继续查询原订单".into())
}

pub(crate) fn source_conflict() -> Error {
    Error::ConflictError("来源订单树不属于原始根单".into())
}

pub(crate) fn source_duplicate() -> Error {
    Error::ConflictError("来源包裹身份重复，请核对物流资料".into())
}

pub(crate) fn source_line_invalid() -> Error {
    Error::ValidationError("来源包裹包含非原订单明细".into())
}

pub(crate) fn source_quantity_conflict() -> Error {
    Error::ConflictError("同一来源包裹数量发生变化，请核对原发货记录".into())
}

pub(crate) fn source_quantity_exceeded() -> Error {
    Error::BusinessLogicError("来源包裹累计数量超过批准数量，请核对分批发货".into())
}

pub(crate) fn source_shipment_invalid() -> Error {
    Error::ValidationError("来源发货数量超限".into())
}

pub(crate) fn source_shipment_quantity_invalid() -> Error {
    Error::ValidationError("来源发货累计数量超限".into())
}

pub(crate) fn supplier_line_out_of_range() -> Error {
    Error::ValidationError("供应商包裹明细不属于原订单或超出限制".into())
}

pub(crate) fn supplier_quantity_disallowed() -> Error {
    Error::BusinessLogicError("供应商子单数量不能证明整张发货单已发货，请核对分包裹数量".into())
}

pub(crate) fn supplier_query_missing() -> Error {
    Error::ValidationError("供应商查询缺少订单身份".into())
}

pub(crate) fn supplier_refund_blocked() -> Error {
    Error::BusinessLogicError("供应商退款进度需关联单笔退款记录，不会自动生成退款或成本冲减".into())
}

pub(crate) fn supplier_shipment_blocked() -> Error {
    Error::BusinessLogicError("供应商取消尚未核实或存在已发货、未决退款，请核对原单后处理".into())
}

pub(crate) fn supplier_shipment_missing() -> Error {
    Error::BusinessLogicError("供应商平台直发缺少关联的发货单，请核对".into())
}

pub(crate) fn supplier_shipment_product_blocked() -> Error {
    Error::BusinessLogicError(
        "供应商已报告发货进度，但商品发货数量待核实；请核对子单和发货凭证，通过原发货入口办理".into(),
    )
}

pub(crate) fn supplier_source_invalid() -> Error {
    Error::ValidationError("供应商订单跟踪来源无效".into())
}
