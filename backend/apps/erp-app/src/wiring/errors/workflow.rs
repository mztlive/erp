pub fn approval_business_object_missing() -> erp_workflow::Error {
    erp_workflow::Error::NotFound("审批当前业务对象不存在".into())
}

pub fn unexpected_workflow_port_response() -> erp_workflow::Error {
    erp_workflow::Error::Internal("WORKFLOW_PORT_UNEXPECTED_COMMITTED_RESPONSE".into())
}

pub fn unsupported_order_approval_type() -> erp_workflow::Error {
    erp_workflow::Error::ValidationError("不是已接入的订单审批类型".into())
}

pub fn order_approval_source_missing() -> erp_workflow::Error {
    erp_workflow::Error::Internal("订单审批缺少权威来源".into())
}

pub fn fulfillment_purchase_order_missing() -> erp_workflow::Error {
    erp_workflow::Error::BusinessLogicError("履约任务引用的采购单不存在".into())
}

pub fn purchase_responsibility_ineligible() -> erp_workflow::Error {
    erp_workflow::Error::BusinessLogicError("已完成或已作废采购单不能变更责任人".into())
}

pub fn purchase_responsibility_mismatch() -> erp_workflow::Error {
    erp_workflow::Error::ConflictError("采购单责任人与当前履约任务责任不一致，请刷新责任事实后重试".into())
}

pub fn open_purchase_fulfillment_tasks_changed() -> erp_workflow::Error {
    erp_workflow::Error::ConflictError("采购单开放履约任务已变化，请刷新后重试".into())
}

pub fn replacement_task_missing() -> erp_workflow::Error {
    erp_workflow::Error::NotFound("替代任务不存在".into())
}

pub fn replacement_task_ineligible() -> erp_workflow::Error {
    erp_workflow::Error::ConflictError("替代任务必须在关闭事务中仍是同一 W29 对象类别的开放正式任务".into())
}

pub fn unsupported_controlled_close() -> erp_workflow::Error {
    erp_workflow::Error::BusinessLogicError("只有 W29 登记的异常对象允许受控关闭".into())
}

pub fn integration_error_task_missing() -> erp_workflow::Error {
    erp_workflow::Error::NotFound("集成异常任务不存在".into())
}

pub fn integration_error_task_category_changed() -> erp_workflow::Error {
    erp_workflow::Error::ConflictError("任务类型与集成异常分类不一致，请刷新".into())
}

pub fn reconciliation_difference_missing() -> erp_workflow::Error {
    erp_workflow::Error::NotFound("对账差异不存在".into())
}

pub fn reconciliation_difference_closed() -> erp_workflow::Error {
    erp_workflow::Error::ConflictError("对账差异已经关闭或形成正式结论".into())
}

pub fn handler_organization_missing() -> erp_workflow::Error {
    erp_workflow::Error::ValidationError("处理人缺少有效内部组织".into())
}

pub fn ambiguous_portal_subject() -> erp_query_error::Error {
    erp_query_error::Error::Internal("供应商申请身份重复，无法证明任务来源".into())
}
