use crate::Error;

pub(crate) fn catalog_blocked() -> Error {
    Error::BusinessLogicError("消息目录刷新身份尚未支持".into())
}

pub(crate) fn catalog_scope_blocked() -> Error {
    Error::BusinessLogicError("消息涉及的目录范围需先完成全量基线核验".into())
}

pub(crate) fn ensure_message_binding_supplier_connection_forbidden() -> Error {
    Error::Forbidden("供应商消息不属于当前账号连接".into())
}

pub(crate) fn execution_connection_id_message_conflict() -> Error {
    Error::ConflictError("消息订单执行关联不一致".into())
}

pub(crate) fn external_key_execution_not_found() -> Error {
    Error::NotFound("消息子单缺少原根单关联".into())
}

pub(crate) fn order_db_supplier_fulfillment_orders_not_found() -> Error {
    Error::NotFound("消息对应的原订单缺少直连订单执行关联，请核对原订单后再试".into())
}

pub(crate) fn product_blocked() -> Error {
    Error::BusinessLogicError("消息商品暂不可见，保留原消息继续核验".into())
}

pub(crate) fn product_time_mismatch() -> Error {
    Error::ConflictError("消息补查的商品身份或观察时间不一致".into())
}

pub(crate) fn refresh_await_errors_blocked() -> Error {
    Error::BusinessLogicError("原订单补查应用或资金调查尚未完成，消息继续保留".into())
}

pub(crate) fn refresh_blocked() -> Error {
    Error::BusinessLogicError("资金调查尚未装配，消息继续保留待核实".into())
}

pub(crate) fn refresh_order_blocked() -> Error {
    Error::BusinessLogicError("订单消息缺少可核验的原单身份".into())
}

pub(crate) fn refresh_order_intent_not_found() -> Error {
    Error::NotFound("消息原订单尚未登记跟踪".into())
}

pub(crate) fn release_supplier_conflict() -> Error {
    Error::ConflictError("供应商消息消费资格已被替换".into())
}

pub(crate) fn resolve_execution_blocked() -> Error {
    Error::BusinessLogicError("消息原订单尚未定位，请核对原根单及子单".into())
}

pub(crate) fn source_connection_missing() -> Error {
    Error::Forbidden("消息来源不属于当前连接或缺少刷新意图".into())
}

pub(crate) fn source_incomplete() -> Error {
    Error::BusinessLogicError("消息所需来源地区或资金核验尚未完成".into())
}

pub(crate) fn source_mismatch() -> Error {
    Error::Forbidden("消息来源账号与当前平台对接渠道不一致，请核对连接配置".into())
}

pub(crate) fn source_product_unsupported() -> Error {
    Error::BusinessLogicError("消息来源不支持定向商品查询".into())
}

pub(crate) fn supplier_address_blocked() -> Error {
    Error::BusinessLogicError("供应商地址已更新，请稍后重试读取最新地址".into())
}

pub(crate) fn supplier_address_changed() -> Error {
    Error::ValidationError("供应商地址变更提示身份无效".into())
}

pub(crate) fn supplier_address_query_blocked() -> Error {
    Error::BusinessLogicError("当前供应商未提供实时地址查询，请先核实连接能力".into())
}

pub(crate) fn supplier_address_update_blocked() -> Error {
    Error::BusinessLogicError("供应商最新地址尚未完整核实，保留原更新提示".into())
}

pub(crate) fn supplier_batch_exceeded() -> Error {
    Error::BusinessLogicError("供应商消息响应超过批次上限".into())
}

pub(crate) fn supplier_batch_owner_mismatch() -> Error {
    Error::ValidationError("供应商消息账号归属或批次数量无效".into())
}

pub(crate) fn supplier_binding_conflict() -> Error {
    Error::ConflictError("该供应商账号已绑定其他消息消费连接".into())
}

pub(crate) fn supplier_binding_not_found() -> Error {
    Error::NotFound("供应商消息账号绑定不存在".into())
}

pub(crate) fn supplier_binding_unavailable() -> Error {
    Error::ConflictError("供应商消息账号绑定无法核实".into())
}

pub(crate) fn supplier_conflict() -> Error {
    Error::ConflictError("供应商消息消费资格已失效".into())
}

pub(crate) fn supplier_connection_forbidden() -> Error {
    Error::Forbidden("供应商消息不属于当前消费连接".into())
}

pub(crate) fn supplier_connection_owner_mismatch() -> Error {
    Error::Forbidden("供应商消息能力与当前连接归属不一致".into())
}

pub(crate) fn supplier_connection_owner_mismatch_conflict() -> Error {
    Error::Forbidden("供应商消息账号连接归属冲突".into())
}

pub(crate) fn supplier_handle_invalid() -> Error {
    Error::ValidationError("供应商消息消费期限或处理身份无效".into())
}

pub(crate) fn supplier_limit_exceeded() -> Error {
    Error::ValidationError("供应商消息正文超过接收上限".into())
}

pub(crate) fn supplier_owner_mismatch() -> Error {
    Error::Forbidden("供应商消息账号归属不一致".into())
}

pub(crate) fn tracking_connection_id_message_forbidden() -> Error {
    Error::Forbidden("消息跟踪归属不一致".into())
}
