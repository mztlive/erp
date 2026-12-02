use crate::Error;

pub(crate) fn adapter_from_spec_sales_change_approval_changed() -> Error {
    Error::Internal("销售变更单审批适配器登记不完整".into())
}

pub(crate) fn approval_binding_changed() -> Error {
    Error::ConflictError("无有效审批绑定的销售变更单不得提交".into())
}

pub(crate) fn approval_submission_record_changed() -> Error {
    Error::ConflictError("原销售变更的审批提交记录不完整，请先查看审批状态，不要重复提交".into())
}

pub(crate) fn cancel_change_stage_sales_change_changed() -> Error {
    Error::NotFound("销售变更单不存在或无权操作".into())
}

pub(crate) fn invoicing_amount_changed() -> Error {
    Error::ConflictError("销售变更后的可开票金额不足以覆盖已有申请，请先处理占用额度的开票申请".into())
}

pub(crate) fn line_changed() -> Error {
    Error::ValidationError("销售变更明细行数过多，请减少明细后再保存".into())
}

pub(crate) fn line_quantity_changed() -> Error {
    Error::ValidationError("销售变更明细没有数量，无法启动审批".into())
}

pub(crate) fn sales_change_approval_changed() -> Error {
    Error::ValidationError("该销售变更单不支持此审批操作，请从对应审批待办办理".into())
}

pub(crate) fn sales_change_approval_status_changed() -> Error {
    Error::ConflictError("销售变更单的审批状态已变化，未能提交审批，请刷新后核对".into())
}

pub(crate) fn sales_change_approval_workflow_changed() -> Error {
    Error::ConflictError("销售变更单的审批流程版本不一致，请联系管理员核对".into())
}

pub(crate) fn sales_change_binding_changed() -> Error {
    Error::Internal("销售变更单必须绑定已发布定义".into())
}

pub(crate) fn sales_change_changed() -> Error {
    Error::NotFound("销售变更单不存在".into())
}

pub(crate) const SALES_CHANGE_CHANGED_NOT_FOUND_OR_INACCESSIBLE: &str = "销售变更单不存在或无权操作";
pub(crate) fn sales_change_line_changed() -> Error {
    Error::ValidationError("销售变更单没有明细，无法启动审批".into())
}

pub(crate) fn sales_change_settlement_changed() -> Error {
    Error::ValidationError("销售变更单缺少结算主体，请补充后再提交".into())
}

pub(crate) fn sales_order_base_revision_not_found() -> Error {
    Error::NotFound("销售单基准版本不存在".into())
}

pub(crate) fn sales_order_current_revision_changed() -> Error {
    Error::ConflictError("销售单当前版本已变化，请重新核对变更基准".into())
}

pub(crate) fn source_sales_order_not_found() -> Error {
    Error::NotFound("来源销售单不存在".into())
}

pub(crate) const SUBMISSION_APPROVAL_NOT_FOUND: &str =
    "找不到销售变更原先提交审批的单据内容，请联系管理员核对";

pub(crate) const CHANGE_APPROVAL_DEFINITION_MISSING: &str = "销售变更单绑定的审批定义不存在";
