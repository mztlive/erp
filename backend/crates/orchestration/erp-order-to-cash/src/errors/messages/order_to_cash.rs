use crate::Error;

pub(crate) const ACCEPTANCE_READ_NOT_FOUND: &str = "目标账号不存在、已失效或不具备销售验收读取与执行资格";
pub(crate) fn contract_not_found_or_inaccessible() -> Error {
    Error::NotFound("合同不存在或无权查看".into())
}

pub(crate) fn contract_restricted() -> Error {
    Error::BusinessLogicError("只能补录当前已生效合同".into())
}

pub(crate) fn contract_revision_changed() -> Error {
    Error::ConflictError("所选合同版本已变化，请刷新后重试".into())
}

pub(crate) fn contract_revision_conflict() -> Error {
    Error::ConflictError("所选合同版本已不是当前可用版本，请刷新后重新选择".into())
}

pub(crate) fn contract_revision_invalid() -> Error {
    Error::ValidationError("合同版本不属于所选合同".into())
}

pub(crate) fn contract_revision_missing() -> Error {
    Error::ConflictError("缺少所选合同版本，请刷新后重试".into())
}

pub(crate) fn contract_revision_not_found() -> Error {
    Error::NotFound("合同版本不存在".into())
}

pub(crate) fn contract_revision_owner_mismatch() -> Error {
    Error::ConflictError("合同版本归属或结算主体已变化，请刷新后重试".into())
}

pub(crate) fn contract_sales_order_disallowed() -> Error {
    Error::ValidationError("无合同销售单不得指定合同版本".into())
}

pub(crate) fn contract_sales_order_required() -> Error {
    Error::ValidationError("无合同销售单必须选择客户".into())
}

pub(crate) fn contract_sales_order_selection_required() -> Error {
    Error::ValidationError("无合同销售单必须选择我方结算主体".into())
}

pub(crate) fn contract_sales_order_settlement_required() -> Error {
    Error::ValidationError("无合同销售单的结算主体必须填写在约定条款中".into())
}

pub(crate) fn contract_settlement_mismatch() -> Error {
    Error::ConflictError("合同当前结算主体与所选版本不一致，请刷新后重试".into())
}

pub(crate) fn contract_submission_unavailable() -> Error {
    Error::BusinessLogicError("合同当前不可用于新销售提交".into())
}

pub(crate) fn create_mismatch() -> Error {
    Error::Internal("销售建单幂等收据与创建人不一致".into())
}

pub(crate) fn customer_create_blocked() -> Error {
    Error::BusinessLogicError("客户已停用，禁止创建新销售单".into())
}

pub(crate) fn customer_inquiry_required() -> Error {
    Error::ValidationError("销售客户必须与询价客户一致".into())
}

pub(crate) fn delete_not_found() -> Error {
    Error::ValidationError("销售建单凭证不存在或已删除".into())
}

pub(crate) fn handle_task_mismatch() -> Error {
    Error::ConflictError("待处理的供给分配任务与当前销售责任范围不一致，请刷新后核对".into())
}

pub(crate) const HANDOVER_SALES_ORDER_FAILED: &str = "销售交接幂等收据缺失";
pub(crate) fn inquiry_source_disallowed() -> Error {
    Error::ValidationError("询价来源只适用于实物与服务销售，不能同时使用选品方案来源".into())
}

pub(crate) fn line_handle_conflict() -> Error {
    Error::ConflictError("同一销售明细组存在多条待处理的供给分配任务，请联系管理员核对".into())
}

pub(crate) fn line_invalid() -> Error {
    Error::ValidationError("销售明细行数过多，请分单处理".into())
}

pub(crate) const NUMBER_MISSING: &str = "缺少本次操作编号，请重新打开当前页面后再办理";
pub(crate) fn order_to_cash_number_missing() -> Error {
    Error::ValidationError("缺少本次操作编号，请重新打开当前页面后再办理".into())
}

pub(crate) const OWNER_APPROVER_DISALLOWED: &str =
    "拟交接的负责人是当前审批人，不能同时负责提交和审批，请另选负责人";
pub(crate) const OWNER_BLOCKED: &str = "目标已是当前负责人，无需交接";
pub(crate) fn party_name_invalid() -> Error {
    Error::ValidationError("主体不存在或已停用，请重新选择".into())
}

pub(crate) const PREPARE_HANDOVER_ORDER_SALES_ORDER_REVISION_CHANGED: &str =
    "销售单责任或版本已变化，请刷新后重试";
pub(crate) const READ_SALES_ORDER_FORBIDDEN: &str = "接收人无权读取交接后的销售单，请核对数据范围和个人上限";
pub(crate) const REASON_REQUIRED: &str = "交接原因不能为空";
pub(crate) const RECEIPT_RESULT_INVALID: &str = "销售交接回执结果种类无效";
pub(crate) fn replay_creation_with_executor_receipt_result_invalid() -> Error {
    Error::Internal("销售建单回执结果种类无效".into())
}

pub(crate) fn revalidate_sales_order_revision_changed() -> Error {
    Error::ConflictError("销售单责任或版本已变化，请刷新后重试".into())
}

pub(crate) fn revision_missing() -> Error {
    Error::ConflictError("主体缺少有效资料版本".into())
}

pub(crate) fn revision_not_found() -> Error {
    Error::ConflictError("主体资料版本不存在或归属不一致".into())
}

pub(crate) fn sales_order_approval_changed() -> Error {
    Error::ConflictError("销售单的审批状态已变化，未能提交审批，请刷新后核对".into())
}

pub(crate) fn sales_order_approval_conflict() -> Error {
    Error::ConflictError("卡券销售单请从统一审批待办办理".into())
}

pub(crate) fn sales_order_approval_workflow_conflict() -> Error {
    Error::ConflictError("该销售单没有可用的审批流程，请联系管理员核对流程后再提交".into())
}

pub(crate) fn sales_order_approval_workflow_mismatch() -> Error {
    Error::ConflictError("销售单的审批流程版本不一致，请联系管理员核对".into())
}

pub(crate) fn sales_order_binding_required() -> Error {
    Error::Internal("销售单必须绑定已发布定义".into())
}

pub(crate) fn sales_order_contract_changed() -> Error {
    Error::ConflictError("销售单合同或版本已变化，请刷新后重试".into())
}

pub(crate) fn sales_order_contract_disallowed() -> Error {
    Error::ConflictError("不能移除销售单合同".into())
}

pub(crate) fn sales_order_create_unsupported() -> Error {
    Error::ConflictError("卡券销售单不支持单独创建审批待办，请从销售单提交审批".into())
}

pub(crate) fn sales_order_customer_not_found() -> Error {
    Error::NotFound("销售单客户不存在，无法形成应收".into())
}

pub(crate) fn sales_order_line_unavailable() -> Error {
    Error::ValidationError("销售单没有明细，无法启动审批".into())
}

pub(crate) fn sales_order_missing() -> Error {
    Error::Internal("销售建单幂等收据对应销售单缺失".into())
}

pub(crate) fn sales_order_not_found_or_inaccessible() -> Error {
    Error::NotFound("销售单不存在或无权操作".into())
}

pub(crate) fn sales_order_revision_changed() -> Error {
    Error::ConflictError("销售单版本已变化，请刷新后重试".into())
}

pub(crate) fn sales_order_settlement_missing() -> Error {
    Error::ValidationError("销售单缺少结算主体，请补全后再提交审批".into())
}

pub(crate) fn sales_order_submission_not_found() -> Error {
    Error::BusinessLogicError("找不到销售单提交时的归属信息，请联系销售经办人核对".into())
}

pub(crate) fn sales_order_withdraw_conflict() -> Error {
    Error::ConflictError("销售单没有可撤回的提交版本".into())
}

pub(crate) fn sales_proposal_not_found_or_inaccessible() -> Error {
    Error::NotFound("销售方案不存在或无权查看".into())
}

pub(crate) fn selection_contract_required() -> Error {
    Error::ValidationError("有关同时必须选择合同版本".into())
}

pub(crate) fn settlement_required() -> Error {
    Error::ValidationError("我方结算主体必须是启用的我方公司".into())
}

pub(crate) fn submission_command_missing() -> Error {
    Error::Internal("销售提交启动收据缺少领域命令结果".into())
}

pub(crate) const SUBMISSION_MISSING: &str = "销售提交幂等收据对应快照缺失";
pub(crate) const SUBMISSION_OBJECT_MISMATCH: &str = "销售提交幂等收据与业务对象不一致";
pub(crate) const SUBMISSION_RECEIPT_INVALID: &str = "销售提交回执结果种类无效";
pub(crate) fn task_key_missing() -> Error {
    Error::Internal("供给分配任务缺少责任键".into())
}

pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}

pub(crate) fn working_copy_not_found() -> Error {
    Error::NotFound("工作副本不存在".into())
}

pub(crate) fn working_copy_owner_mismatch() -> Error {
    Error::ConflictError("工作副本归属已变化".into())
}

pub(crate) fn replay_conflict(action: &str) -> Error {
    let message = match action {
        "sales_order.create" => "本次操作编号已用于另一张销售单的创建，请核对原建单记录",
        "sales_order.submit" => "本次操作编号已用于另一项销售提交，请核对原提交记录",
        "sales_order.handover" => "本次操作编号已用于另一项销售交接，请核对原交接记录",
        _ => "本次操作编号已用于另一项销售操作，请核对原办理记录",
    };
    Error::ConflictError(message.to_string())
}

pub(crate) const ORDER_APPROVAL_DEFINITION_MISSING: &str = "销售单绑定的审批定义不存在";
