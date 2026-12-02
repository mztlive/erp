use crate::Error;

pub(crate) fn accept_cancellation_not_found() -> Error {
    Error::NotFound("原取消动作不存在".into())
}

pub(crate) fn acceptance_supplier_blocked() -> Error {
    Error::BusinessLogicError("验收关联的供应商执行过多，请分批核对原记录".into())
}

pub(crate) fn amount_scope_out_of_range() -> Error {
    Error::ValidationError("原取消金额超出范围".into())
}

pub(crate) fn begin_confirmation_supplier_disallowed() -> Error {
    Error::ConflictError("原确认动作不能复用于其他供应商子单".into())
}

pub(crate) fn begin_receipt_confirmation_supplier_blocked() -> Error {
    Error::BusinessLogicError("原供应商叶子尚未核实".into())
}

pub(crate) fn cancellation_blocked() -> Error {
    Error::BusinessLogicError("当前子单关系尚未核实".into())
}

pub(crate) fn cancellation_request_blocked() -> Error {
    Error::BusinessLogicError("原取消子单当前暂不可见，继续调查".into())
}

pub(crate) fn cancellation_request_not_found() -> Error {
    Error::NotFound("原子单取消动作不存在".into())
}

pub(crate) fn confirmations_values_any_blocked() -> Error {
    Error::BusinessLogicError("原订单确认尚未查明，请先查询确认结果后取消".into())
}

pub(crate) fn execution_id_execution_payload_hash_conflict() -> Error {
    Error::ConflictError("同一配送操作号不得改变订单或内容".into())
}

pub(crate) fn funds_finality_blocked() -> Error {
    Error::BusinessLogicError("原执行缺少完整叶子终态".into())
}

pub(crate) fn next_action_state_conflict() -> Error {
    Error::ConflictError("原子单取消终态发生冲突，请核实来源证据".into())
}

pub(crate) fn node_is_action_target_confirmation_blocked() -> Error {
    Error::BusinessLogicError("当前子单不可确认，请先查询原结果".into())
}

pub(crate) fn observe_confirmation_not_found() -> Error {
    Error::NotFound("找不到原订单确认动作".into())
}

pub(crate) fn order_tree_as_ref_is_some_and_conflict() -> Error {
    Error::ConflictError("当前子单关系与已应用取消证据不一致，请重新查询".into())
}

pub(crate) fn prepare_cancellations_blocked() -> Error {
    Error::BusinessLogicError("当前有效子单尚未核实，请先查询原订单".into())
}

pub(crate) fn previous_request_conflict() -> Error {
    Error::ConflictError("待确认的订单或确认内容已变化，请先查询原确认结果".into())
}

pub(crate) fn procurement_revision_invalid() -> Error {
    Error::ValidationError("替代采购版本无效".into())
}

pub(crate) fn procurement_revision_mismatch() -> Error {
    Error::ConflictError("执行组批准预算与原采购版本不一致".into())
}

pub(crate) fn procurement_save_blocked() -> Error {
    Error::BusinessLogicError("原采购执行未保存可核实的费用分配，请先核查原采购单".into())
}

pub(crate) fn product_procurement_invalid() -> Error {
    Error::ValidationError("取消商品不属于本次原采购执行".into())
}

pub(crate) fn quantity_blocked() -> Error {
    Error::BusinessLogicError("实际收到数量尚未完整对应本执行全部冻结行，请核对原验收或入库记录".into())
}

pub(crate) fn quantity_procurement_required() -> Error {
    Error::ValidationError("取消数量必须完整对应原冻结采购组，部分数量须先明确子单范围".into())
}

pub(crate) fn query_supplier_blocked() -> Error {
    Error::BusinessLogicError("当前没有可查询的原供应商请求".into())
}

pub(crate) fn read_unreadable() -> Error {
    Error::Internal("执行组批准预算无法读取".into())
}

pub(crate) fn reason_supplier_invalid() -> Error {
    Error::ValidationError("请填写有效的取消原因，并选齐本次向供应商下单的原商品".into())
}

pub(crate) fn reason_supplier_mismatch() -> Error {
    Error::BusinessLogicError("释放原因与已经核实的原供应商执行终态不一致".into())
}

pub(crate) fn receiving_blocked() -> Error {
    Error::BusinessLogicError("实际收货关联执行过多，请分批处理原业务单据".into())
}

pub(crate) fn receiving_conflict() -> Error {
    Error::ConflictError("原收货通知已登记，请查询原结果，不能改换目标或重复发送".into())
}

pub(crate) fn receiving_line_mismatch() -> Error {
    Error::ConflictError("收货通知与原订单明细数量、拆分关系或实收信息不一致".into())
}

pub(crate) fn receiving_restricted() -> Error {
    Error::BusinessLogicError("收货通知只能指向已核实的当前物流子单".into())
}

pub(crate) fn receiving_result_conflict() -> Error {
    Error::ConflictError("原收货通知结果或协议适用性发生冲突，请核实原目标".into())
}

pub(crate) fn request_conflict() -> Error {
    Error::ConflictError("原取消请求内容不同，请先查询原取消结果".into())
}

pub(crate) fn request_generate_unavailable() -> Error {
    Error::ValidationError("取消请求无法生成稳定摘要".into())
}

pub(crate) fn request_query_mismatch() -> Error {
    Error::ConflictError("取消受理身份与原请求不一致，继续查询原结果".into())
}

pub(crate) fn result_blocked() -> Error {
    Error::BusinessLogicError("原执行仍有未发送或结果未知的动作，请先查询原结果".into())
}

pub(crate) fn result_conflict() -> Error {
    Error::ConflictError("原订单确认结果发生冲突".into())
}

pub(crate) fn result_missing() -> Error {
    Error::BusinessLogicError("取消结果缺少原订单关系".into())
}

pub(crate) fn revision_mismatch() -> Error {
    Error::ConflictError("订单确认身份或版本不一致".into())
}

pub(crate) fn save_unavailable() -> Error {
    Error::ValidationError("子单取消内容无法保存".into())
}

pub(crate) fn scope_conflict() -> Error {
    Error::ConflictError("原取消子单已拆分或范围改变，请先核查当前全部子单".into())
}

pub(crate) fn scope_missing() -> Error {
    Error::ValidationError("取消范围或动作身份缺失".into())
}

pub(crate) fn scope_request_mismatch() -> Error {
    Error::ConflictError("取消范围与原请求不一致".into())
}

pub(crate) fn shipment_result_blocked() -> Error {
    Error::BusinessLogicError("原子单已有发货或确认结果待核实，请先处理原单".into())
}

pub(crate) fn supplier_blocked() -> Error {
    Error::BusinessLogicError("供应商当前子单尚未核实".into())
}

pub(crate) fn supplier_connection_mismatch() -> Error {
    Error::ConflictError("取消订单与原供应商连接或根单不一致".into())
}

pub(crate) fn supplier_create_blocked() -> Error {
    Error::BusinessLogicError(
        "供应商订单已发送或创建结果尚未查明；当前协议不支持自动改单，请先处理原供应商订单".into(),
    )
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::BusinessLogicError("原供应商全部有效子单尚未核实完成，不能释放尾款".into())
}

pub(crate) fn supplier_handle_blocked() -> Error {
    Error::BusinessLogicError(
        "请先在供应商侧处理原单并等待系统核实取消；已发货、结果未知或退款未决时不能重新发单".into(),
    )
}

pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("供应商消息订单身份无效".into())
}

pub(crate) fn supplier_mismatch() -> Error {
    Error::BusinessLogicError("原供应商最新完整观察与执行身份或拓扑不一致".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("当前供应商子单不存在".into())
}

pub(crate) fn supplier_owner_mismatch() -> Error {
    Error::ConflictError("供应商子单归属不唯一，请保留消息并核对原单".into())
}

pub(crate) fn supplier_owner_mismatch_mismatch() -> Error {
    Error::BusinessLogicError("资金风险核实的原执行与供应商订单归属不一致".into())
}

pub(crate) fn supplier_query_blocked() -> Error {
    Error::BusinessLogicError("原供应商订单终态尚未取得可靠查询证据".into())
}

pub(crate) fn supplier_receiving_disallowed() -> Error {
    Error::BusinessLogicError("原供应商子单尚未核实，不能通知收货".into())
}

pub(crate) fn supplier_record_conflict() -> Error {
    Error::ConflictError("原供应商下单记录已被新的采购版本替代，请查看当前采购单".into())
}

pub(crate) fn supplier_revision_conflict() -> Error {
    Error::ConflictError("供应商订单关系版本已耗尽".into())
}

pub(crate) fn time_out_of_range() -> Error {
    Error::ValidationError("原执行时间越界".into())
}
