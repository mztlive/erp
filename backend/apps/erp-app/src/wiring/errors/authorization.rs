use erp_identity::Permission;

pub fn approval_source_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批类型未接入真实来源".into())
}

pub fn approval_source_incomplete() -> erp_identity::Error {
    erp_identity::Error::NotFound("审批真实业务来源不存在或不完整".into())
}

pub fn approval_not_order_source() -> erp_identity::Error {
    erp_identity::Error::ValidationError("此审批不是订单来源类型".into())
}

pub fn approval_order_source_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("审批订单缺少权威业务来源".into())
}

pub fn approval_source_facts_missing(resource: &str) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("审批来源缺少事实绑定：{resource}"))
}

pub fn unknown_identity_directory() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知身份目录资源".into())
}

pub fn owner_mapping_existence_check_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("主属关系映射必须提供存在性校验".into())
}

pub fn unsupported_directory_fact() -> erp_identity::Error {
    erp_identity::Error::ValidationError("身份目录不支持此事实维度".into())
}

pub fn directory_relation_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("身份目录没有来源关系".into())
}

pub fn procurement_facts_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("缺少采购事实实现".into())
}

pub fn shared_mapping_missing(permission: &Permission) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("缺少共享来源实现：{permission}"))
}

pub fn incomplete_resource_grant_history() -> erp_identity::Error {
    erp_identity::Error::ConflictError(
        "原审批、待办或人员分派记录缺失或不一致，无法补齐查看权限，请核对该笔记录".into(),
    )
}

pub fn grant_target_order_missing() -> erp_identity::Error {
    erp_identity::Error::ConflictError("找不到要授权查看的销售单或采购单，请核对所选单据".into())
}

pub fn grant_relationship_mismatch() -> erp_identity::Error {
    erp_identity::Error::ConflictError("自动授权业务关联或正式分配事实不一致".into())
}

pub fn invoice_grant_assignment_mismatch() -> erp_identity::Error {
    erp_identity::Error::ConflictError("开票申请的审批、待办或人员分派记录不一致，请核对开票申请".into())
}

pub fn approval_assignment_mismatch() -> erp_identity::Error {
    erp_identity::Error::ConflictError("审批记录与该步骤的人员分派不一致，请核对审批待办".into())
}

pub fn sales_order_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("销售单不存在".into())
}

pub(crate) fn customer_quality_resource_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("客户质量查询资源错配".into())
}

pub(crate) fn customer_quality_relation_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知客户质量关系".into())
}

pub fn sales_facts_changed() -> erp_identity::Error {
    erp_identity::Error::ConflictError("销售事实读取期间发生变化".into())
}

pub fn task_detail_relation_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("任务详情来源关系未登记".into())
}

pub fn task_detail_reference_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("任务详情来源引用未登记".into())
}

pub fn exact_task_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("精确任务不存在".into())
}

pub fn task_source_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("任务真实业务来源缺失".into())
}

pub fn task_source_relation_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("任务类型未登记真实业务关系".into())
}

pub fn approval_task_execution_reference_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批任务缺少实际执行引用".into())
}

pub fn approval_task_execution_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("审批任务实际执行不存在".into())
}

pub fn task_source_facts_missing(resource: &str) -> erp_identity::Error {
    erp_identity::Error::ValidationError(format!("任务真实来源缺少事实绑定：{resource}"))
}

pub fn order_task_source_missing() -> erp_identity::Error {
    erp_identity::Error::NotFound("订单任务缺少权威业务来源".into())
}

pub fn task_subject_permission_mismatch() -> erp_identity::Error {
    erp_identity::Error::ValidationError("任务类型或真实业务来源与本次权限不符".into())
}

pub fn internal_organization_requires_validation() -> erp_identity::Error {
    erp_identity::Error::ValidationError("内部组织必须由组织域校验".into())
}

pub fn scope_target_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("范围目标在对应身份域不存在或已删除".into())
}

pub const GRANT_HISTORY_BACKFILL_INELIGIBLE: &str =
    "原审批或人员分派资料不符合补齐查看权限的要求，请核对该笔记录";

pub(crate) fn actual_finance_source_unknown() -> erp_identity::Error {
    erp_identity::Error::ValidationError("未知财务实际来源".into())
}
