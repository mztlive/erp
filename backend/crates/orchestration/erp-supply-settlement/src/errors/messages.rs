//! 按业务能力管理的错误文案。

pub(crate) mod supply_settlement {
    use crate::Error;

    pub(crate) const APPLY_HANDOVER_SETTLEMENT_ORDER_REVISION_CHANGED: &str =
        "结算单责任或版本已变化，请刷新后重试";
    pub(crate) fn difference_id_req_invalid() -> Error {
        Error::ValidationError("本次补证与当前打开的差异不符，请重新选择差异记录".into())
    }

    pub(crate) fn ensure_reviewer_invalid() -> Error {
        Error::ValidationError("复核人不存在，请重新选择".into())
    }

    pub(crate) fn handle_record_conflict() -> Error {
        Error::ConflictError("原差异处理记录不属于这张结算单，请核对结算单详情".into())
    }

    pub(crate) fn handle_record_invalid() -> Error {
        Error::ConflictError("原差异处理记录中的结算单版本无效，请联系管理员核对".into())
    }

    pub(crate) fn handle_result_conflict() -> Error {
        Error::ConflictError("原差异处理结果与当前结算资料不符，请核对差异处理记录".into())
    }

    pub(crate) fn load_replayed_difference_failed() -> Error {
        Error::Internal("差异决定收据引用的差异不存在".into())
    }

    pub(crate) fn replay_difference_decision_settlement_receipt_invalid() -> Error {
        Error::Internal("结算差异决定回执类型非法".into())
    }

    pub(crate) fn replay_review_decision_settlement_receipt_invalid() -> Error {
        Error::Internal("结算复核决定回执类型非法".into())
    }

    pub(crate) fn result_settlement_conflict() -> Error {
        Error::ConflictError("原复核结果与当前结算资料不符，请核对结算单详情".into())
    }

    pub(crate) fn reviewer_options_apply_requires_eligible_state() -> Error {
        Error::Forbidden("仅当前经办人可为待提交的结算单选择复核人".into())
    }

    pub(crate) fn settlement_changed() -> Error {
        Error::ConflictError("结算复核主题已变化，请刷新后重试".into())
    }

    pub(crate) fn settlement_draft_invalid() -> Error {
        Error::ValidationError("请在结算草稿详情中选择刷新试算".into())
    }

    pub(crate) fn settlement_generate_failed() -> Error {
        Error::Internal("结算复核审计收据未生成".into())
    }

    pub(crate) fn settlement_line_not_found() -> Error {
        Error::Internal("差异决定收据引用的结算明细不存在".into())
    }

    pub(crate) const SETTLEMENT_MAINTENANCE_NOT_FOUND: &str = "目标账号不存在、已失效或不具备结算维护资格";
    pub(crate) fn settlement_order_invalid() -> Error {
        Error::ValidationError("本次操作与当前打开的结算单不符，请重新选择结算单".into())
    }

    pub(crate) fn settlement_order_revision_changed() -> Error {
        Error::ConflictError("结算单版本或主题已变化，请刷新后重试".into())
    }

    pub(crate) fn settlement_order_selection_invalid() -> Error {
        Error::ValidationError("驳回结算单前请选择驳回原因".into())
    }

    pub(crate) fn settlement_receipt_invalid() -> Error {
        Error::Internal("结算刷新回执类型非法".into())
    }

    pub(crate) fn settlement_source_conflict() -> Error {
        Error::ConflictError("结算来源资料已再次更新，请查看当前结算单详情".into())
    }

    pub(crate) fn settlement_tax_rate_unavailable() -> Error {
        Error::BusinessLogicError(
            "目前无法确认结算差额所需的原成本、税率及费用分摊，暂不能完成复核，请联系财务核对".into(),
        )
    }

    pub(crate) fn staff_disallowed() -> Error {
        Error::Forbidden("所选人员不能复核本单，请重新选择".into())
    }

    pub(crate) fn submission_receipt_invalid() -> Error {
        Error::Internal("提交复核回执类型非法".into())
    }

    pub(crate) fn submission_record_conflict() -> Error {
        Error::ConflictError("原复核提交记录与当前复核待办不符，请刷新后核对待办".into())
    }

    pub(crate) fn submission_record_settlement_conflict() -> Error {
        Error::ConflictError("原复核提交记录与当前结算资料不符，请核对结算单详情".into())
    }

    pub(crate) fn submission_task_not_found() -> Error {
        Error::Internal("提交复核收据引用的任务不存在".into())
    }

    pub(crate) fn supplier_settlement_not_found() -> Error {
        Error::NotFound("供应商结算复核待办不存在".into())
    }

    pub(crate) fn task_end_already_ended() -> Error {
        Error::ConflictError("复核任务已结束，请刷新后重试".into())
    }

    pub(crate) fn task_not_found() -> Error {
        Error::Internal("复核决定收据引用的任务不存在".into())
    }

    pub(crate) fn task_revision_changed() -> Error {
        Error::ConflictError("复核任务责任或版本已变化，请刷新后重试".into())
    }

    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) fn work_item_revision_invalid() -> Error {
        Error::ValidationError("复核待办版本无效，请刷新后重新打开待办".into())
    }

    pub(crate) fn work_item_supplier_mismatch() -> Error {
        Error::BusinessLogicError("待办与当前供应商结算复核不匹配".into())
    }

    pub(crate) fn handover_receipt_invalid() -> Error {
        Error::Internal("结算交接回执类型非法".into())
    }

    pub(crate) fn handler_reassignment_receipt_invalid() -> Error {
        Error::Internal("差异处理人改派回执类型非法".into())
    }

    pub(crate) const REVIEW_SUBMISSION_COMMAND_CONFLICT: &str =
        "本次操作编号已用于其他结算复核提交，请核对原提交记录";
    pub(crate) const REVIEW_DECISION_COMMAND_CONFLICT: &str =
        "本次操作编号已用于其他结算复核，请核对原复核结果";
    pub(crate) const HANDOVER_COMMAND_CONFLICT: &str = "本次操作编号已用于其他结算交接，请核对原交接记录";
    pub(crate) const DIFFERENCE_REASSIGNMENT_COMMAND_CONFLICT: &str =
        "本次操作编号已用于其他差异改派，请核对原改派记录";
    pub(crate) const DIFFERENCE_DECISION_COMMAND_CONFLICT: &str =
        "本次操作编号已用于其他结算差异处理，请核对原处理记录";
    pub(crate) const DRAFT_REFRESH_COMMAND_CONFLICT: &str =
        "本次操作编号已用于其他结算试算刷新，请核对原办理记录";
}
