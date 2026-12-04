pub fn grant_relationship_mismatch() -> erp_identity::Error {
    erp_identity::Error::ConflictError("自动授权业务关联或正式分配事实不一致".into())
}

pub fn invoice_grant_assignment_mismatch() -> erp_identity::Error {
    erp_identity::Error::ConflictError("开票申请的审批、待办或人员分派记录不一致，请核对开票申请".into())
}

pub fn approval_assignment_mismatch() -> erp_identity::Error {
    erp_identity::Error::ConflictError("审批记录与该步骤的人员分派不一致，请核对审批待办".into())
}
