use erp_identity::Permission;

pub(crate) fn approval_source_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批类型未接入真实来源".into())
}

pub(crate) fn approval_source_incomplete() -> erp_identity::Error {
    erp_identity::Error::NotFound("审批真实业务来源不存在或不完整".into())
}

pub(crate) fn approval_not_order_source() -> erp_identity::Error {
    erp_identity::Error::ValidationError("此审批不是订单来源类型".into())
}

pub(crate) fn approval_order_source_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("审批订单缺少权威业务来源".into())
}

pub(crate) fn approval_source_facts_missing(resource: &str) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("审批来源缺少事实绑定：{resource}"))
}

pub(crate) fn procurement_facts_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("缺少采购事实实现".into())
}

pub(crate) fn shared_mapping_missing(permission: &Permission) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("缺少共享来源实现：{permission}"))
}

pub(crate) fn sales_order_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("销售单不存在".into())
}

pub(crate) fn sales_facts_changed() -> erp_identity::Error {
    erp_identity::Error::ConflictError("销售事实读取期间发生变化".into())
}

pub(crate) fn exact_task_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("精确任务不存在".into())
}

pub(crate) fn task_source_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("任务真实业务来源缺失".into())
}

pub(crate) fn task_source_relation_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("任务类型未登记真实业务关系".into())
}

pub(crate) fn approval_task_execution_reference_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批任务缺少实际执行引用".into())
}

pub(crate) fn approval_task_execution_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("审批任务实际执行不存在".into())
}

pub(crate) fn task_source_facts_missing(resource: &str) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("任务真实来源缺少事实绑定：{resource}"))
}

pub(crate) fn order_task_source_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("订单任务缺少权威业务来源".into())
}

pub(crate) fn task_subject_permission_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("任务类型或真实业务来源与本次权限不符".into())
}

pub(crate) fn actual_finance_source_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知财务实际来源".into())
}
