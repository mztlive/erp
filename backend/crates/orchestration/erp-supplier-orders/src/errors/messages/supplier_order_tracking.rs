use crate::Error;

pub(crate) fn api_not_found() -> Error {
    Error::NotFound("原 API 发单执行依据不存在".into())
}

pub(crate) fn draft_handle_not_found() -> Error {
    Error::ConflictError("原直发草稿不存在或已处理，请核对分批发货".into())
}

pub(crate) fn ensure_source_progress_supplier_revision_conflict() -> Error {
    Error::ConflictError("供应商返回旧版本订单，请稍后补查".into())
}

pub(crate) fn erp_source_blocked() -> Error {
    Error::BusinessLogicError("来源发货结果尚未匹配全部 ERP 发货行，请核对采购分配".into())
}

pub(crate) fn fulfillment_blocked() -> Error {
    Error::BusinessLogicError("自动履约责任人已失效，请重新交接".into())
}

pub(crate) fn fulfillment_procurement_missing() -> Error {
    Error::BusinessLogicError("自动履约缺少采购责任人".into())
}

pub(crate) fn line_blocked() -> Error {
    Error::BusinessLogicError("多个包裹未提供明细关联，请核对后登记物流".into())
}

pub(crate) fn line_draft_missing() -> Error {
    Error::BusinessLogicError("包裹明细缺少原直发草稿，请核对采购分配".into())
}

pub(crate) fn line_procurement_invalid() -> Error {
    Error::ValidationError("包裹明细不属于冻结采购".into())
}

pub(crate) fn observe_supplier_not_found() -> Error {
    Error::NotFound("跟踪对应的供应商订单不存在".into())
}

pub(crate) fn procurement_not_found() -> Error {
    Error::NotFound("直发采购分配不存在".into())
}

pub(crate) fn query_missing() -> Error {
    Error::BusinessLogicError("本次查询缺少完整子单关系，请继续调查原订单".into())
}

pub(crate) fn record_not_found() -> Error {
    Error::NotFound("订单跟踪记录不存在".into())
}

pub(crate) fn save_unavailable() -> Error {
    Error::ValidationError("包裹身份无法保存".into())
}

pub(crate) fn source_draft_exceeded() -> Error {
    Error::ConflictError("来源包裹超过原草稿剩余范围，请核对原发货记录".into())
}

pub(crate) fn source_mismatch() -> Error {
    Error::ConflictError("来源包裹与销售分配不一致".into())
}

pub(crate) fn source_procurement_changed() -> Error {
    Error::BusinessLogicError("来源采购版本已变化，请核对已发供应商订单后处理履约".into())
}

pub(crate) fn source_shipment_not_found() -> Error {
    Error::NotFound("来源发货对应的真实交付不存在".into())
}

pub(crate) fn split_lines_conflict() -> Error {
    Error::ConflictError("包裹重复使用同一原直发行".into())
}

pub(crate) fn supplier_blocked() -> Error {
    Error::BusinessLogicError("供应商暂未返回原订单，请继续查询，禁止重新下单".into())
}

pub(crate) fn supplier_connection_mismatch() -> Error {
    Error::ConflictError("供应商订单跟踪连接不一致".into())
}

pub(crate) fn supplier_line_missing() -> Error {
    Error::ConflictError("原供应商订货明细缺失或与冻结数量不一致".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商订单观察不存在".into())
}

pub(crate) fn supplier_procurement_changed() -> Error {
    Error::ConflictError("原供应商执行已被采购变更替代，停止应用迟到结果".into())
}

pub(crate) fn supplier_query_mismatch() -> Error {
    Error::ConflictError("供应商查询结果与原订单不一致".into())
}

pub(crate) fn supplier_record_not_found() -> Error {
    Error::NotFound("供应商平台通知接收记录不存在，请刷新后核对".into())
}

pub(crate) fn supplier_result_disallowed() -> Error {
    Error::BusinessLogicError("供应商结果不能改写仓发或已冲正发货单".into())
}

pub(crate) fn supplier_revision_conflict() -> Error {
    Error::ConflictError("供应商同一订单版本内容冲突，请核对".into())
}

pub(crate) fn supplier_shipment_blocked() -> Error {
    Error::BusinessLogicError("同一供应商订货行关联多张完整发货单，请核对数量".into())
}

pub(crate) fn supplier_warehouse_disallowed() -> Error {
    Error::BusinessLogicError("供应商运单不能改写仓库发货单".into())
}

pub(crate) fn task_conflict() -> Error {
    Error::ConflictError("订单跟踪已由其他任务接管".into())
}
