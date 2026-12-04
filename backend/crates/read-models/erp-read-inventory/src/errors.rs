use crate::Error;

pub(crate) fn stock_adjustment_approval_binding_missing() -> Error {
    Error::ConflictError("这张库存调整单没有可用的审批流程，请联系管理员核对流程设置后再提交".into())
}

pub(crate) fn stock_adjustment_approval_definition_missing() -> Error {
    Error::ConflictError("找不到库存调整单所用的审批流程，请联系管理员核对流程设置".into())
}

pub(crate) fn stock_adjustment_approval_route_not_found() -> Error {
    Error::NotFound("没有找到库存调整单可用的审批流程，请联系管理员核对流程设置".into())
}

pub(crate) fn stock_adjustment_approval_snapshot_mismatch() -> Error {
    Error::ConflictError("本次库存调整的审批记录与提交资料不一致，请联系管理员核对".into())
}

pub(crate) fn stock_adjustment_resubmit_blocked() -> Error {
    Error::ConflictError("这张库存调整单无法再次提交审批，请联系管理员核对历史提交记录".into())
}

pub(crate) fn stock_adjustment_signature_approval_missing() -> Error {
    Error::ConflictError("找不到本次库存调整签署对应的审批记录，请联系管理员核对，勿重复签署".into())
}

pub(crate) fn stock_adjustment_signature_result_mismatch() -> Error {
    Error::ConflictError("库存调整签署结果与本次审批记录不一致，请先核对审批进度，勿重复签署".into())
}

pub(crate) fn stock_adjustment_submission_snapshot_missing() -> Error {
    Error::ConflictError("本次库存调整审批缺少提交时的单据资料，请联系管理员核对".into())
}

pub(crate) fn stock_adjustment_task_progress_mismatch() -> Error {
    Error::ConflictError("库存调整单的审批进度与当前待办不一致，请从待办列表重新打开".into())
}
