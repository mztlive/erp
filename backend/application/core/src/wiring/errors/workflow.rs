pub fn approval_business_object_missing() -> erp_workflow::Error {
    erp_workflow::Error::NotFound("审批当前业务对象不存在".into())
}

pub fn unexpected_workflow_port_response() -> erp_workflow::Error {
    erp_workflow::Error::Internal("WORKFLOW_PORT_UNEXPECTED_COMMITTED_RESPONSE".into())
}
