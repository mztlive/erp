use crate::Error;

pub(crate) fn assignee_organization_missing() -> Error {
    Error::ValidationError("处理人缺少有效内部组织".into())
}

pub(crate) fn authorized_order_supplier_not_found() -> Error {
    Error::NotFound("供应商订单不存在".into())
}

pub(crate) fn authorized_order_task_not_found() -> Error {
    Error::NotFound("调查任务不存在".into())
}

pub(crate) fn command_receipt_missing() -> Error {
    Error::Internal("命令回执缺少结果定位".into())
}

pub(crate) fn ensure_target_qualified_supplier_not_found() -> Error {
    Error::Forbidden("目标账号不存在、已失效或不具备供应商订单跟进资格".into())
}

pub(crate) fn ensure_task_subject_matches_order_task_revision_changed() -> Error {
    Error::ConflictError("任务关联的订单版本已变化，请刷新后重试".into())
}

pub(crate) fn handle_task_mismatch() -> Error {
    Error::BusinessLogicError("当前处理任务与供应商履约订单不匹配，请刷新后核对".into())
}

pub(crate) fn handle_work_item_failed() -> Error {
    Error::ConflictError("该订单已有异常处理待办，请从待办发起调查".into())
}

pub(crate) fn load_completion_evidence_supplier_not_found() -> Error {
    Error::NotFound("没有找到供应商回复所对应的原操作，请核对履约记录".into())
}

pub(crate) fn load_failed() -> Error {
    Error::Internal("W26 调查幂等证据不存在".into())
}

pub(crate) fn load_investigation_facts_supplier_not_found() -> Error {
    Error::NotFound("被调查的供应商原动作不存在".into())
}

pub(crate) fn load_object_mismatch() -> Error {
    Error::Internal("W26 调查幂等证据对象不一致".into())
}

pub(crate) fn number_conflict() -> Error {
    Error::ConflictError("本次操作编号已用于其他调查办理方式，请从原待办核对".into())
}

pub(crate) fn number_missing() -> Error {
    Error::ValidationError("缺少本次交接的操作编号，请重新打开交接页面".into())
}

pub(crate) fn number_supplier_conflict() -> Error {
    Error::ConflictError(INVESTIGATION_COMMAND_CONFLICT.into())
}

pub(crate) fn object_mismatch() -> Error {
    Error::Internal("W26 调查幂等收据对象不一致".into())
}

pub(crate) fn organization_invalid() -> Error {
    Error::ValidationError("所选跟进人不属于有效的内部组织，请调整人员所属组织后再办理".into())
}

pub(crate) fn pick_follow_up_user_invalid() -> Error {
    Error::ValidationError("该固定供应关系没有可用的内部跟进人，请先维护跟进人设置".into())
}

pub(crate) fn prepare_after_sales_intent_blocked() -> Error {
    Error::BusinessLogicError("不支持的售后动作类型".into())
}

pub(crate) fn prepare_submission_invalid() -> Error {
    Error::ValidationError("不支持的售后动作类型".into())
}

pub(crate) fn primary_organization_missing() -> Error {
    Error::ValidationError("跟进人缺少有效主属组织".into())
}

pub(crate) fn receipt_failed() -> Error {
    Error::Internal("W26 调查幂等收据身份非法".into())
}

pub(crate) fn source_procurement_blocked() -> Error {
    Error::BusinessLogicError(
        "此订单由来源采购自动向供应商发单并跟踪，请从来源采购核对配送资料和办理进度，不要手工发单或补录结果"
            .into(),
    )
}

pub(crate) fn staff_invalid() -> Error {
    Error::ValidationError("跟进人不是合格内部人员".into())
}

pub(crate) fn supplier_connection_not_found() -> Error {
    Error::NotFound("供应商连接不存在".into())
}

pub(crate) fn supplier_fulfillment_changed() -> Error {
    Error::ConflictError("供应商履约订单版本已变化，请刷新后重试".into())
}

pub(crate) fn supplier_fulfillment_conflict() -> Error {
    Error::ConflictError("该供应商履约待办已不可办理，请刷新查看状态".into())
}

pub(crate) fn supplier_fulfillment_not_found() -> Error {
    Error::NotFound("供应商履约订单不存在".into())
}

pub(crate) fn supplier_fulfillment_task_not_found() -> Error {
    Error::NotFound("供应商履约任务不存在，请刷新工作台后重试".into())
}

pub(crate) fn supplier_handle_conflict() -> Error {
    Error::ConflictError("本次供应商调查已有处理结果，请刷新查看".into())
}

pub(crate) fn supplier_handle_not_found() -> Error {
    Error::NotFound("没有找到供应商返回的处理结果，请核对履约记录".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("供应商不存在".into())
}

pub(crate) fn supplier_receipt_invalid() -> Error {
    Error::Internal("供应商订单交接回执类型非法".into())
}

pub(crate) fn supplier_record_not_found() -> Error {
    Error::Internal("供应商调查意图记录不存在".into())
}

pub(crate) fn supplier_refund_conflict() -> Error {
    Error::ConflictError("该供应商退款编号已用于其他订单或退款结果，请核对原退款记录".into())
}

pub(crate) fn supplier_result_conflict() -> Error {
    Error::ConflictError("该供应商拒单通知已用于其他订单或结果，请核对供应商的原通知".into())
}

pub(crate) fn system_supplier_invalid() -> Error {
    Error::ValidationError("禁止用系统账号、停用账号或供应商联系人作为跟进人".into())
}

pub(crate) fn task_invalid() -> Error {
    Error::Internal("W26 任务完成幂等收据身份非法".into())
}

pub(crate) fn task_mismatch() -> Error {
    Error::Internal("W26 任务完成幂等收据与业务证据不一致".into())
}

pub(crate) fn task_not_found() -> Error {
    Error::Internal("W26 任务完成业务证据不存在".into())
}

pub(crate) fn task_revision_changed() -> Error {
    Error::ConflictError("任务主体版本已变化，请刷新后重试".into())
}

pub(crate) const HANDOVER_COMMAND_CONFLICT: &str = "本次操作编号已用于其他供应商订单交接，请核对原交接记录";
pub(crate) const COMPLETION_COMMAND_CONFLICT: &str = "本次操作编号已用于其他履约待办，请核对原办理记录";
pub(crate) const INVESTIGATION_COMMAND_CONFLICT: &str = "本次操作编号已用于其他供应商调查，请核对原调查记录";
