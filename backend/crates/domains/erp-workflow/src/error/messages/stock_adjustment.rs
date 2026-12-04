use crate::Error;

pub(crate) fn inventory_approval_failed() -> Error {
    Error::Internal("库存调整单审批适配器登记不完整".into())
}

pub(crate) fn approval_record_withdraw_conflict() -> Error {
    Error::ConflictError("当前审批记录与要撤回的库存调整单不符，请重新核对单据".into())
}

pub(crate) fn ensure_cancel_instance_binding_inventory_approval_conflict() -> Error {
    Error::ConflictError("库存调整审批记录与送审时的审批流程版本不符，请联系管理员核对".into())
}

pub(crate) fn inventory_work_item_conflict() -> Error {
    Error::ConflictError("库存调整待办与当前审批进度不符，请刷新后核对待办".into())
}

pub(crate) fn approval_submission_not_found() -> Error {
    Error::ConflictError("找不到本次审批提交时的单据资料，请联系管理员核对".into())
}

pub(crate) fn approval_record_conflict() -> Error {
    Error::ConflictError("审批记录与提交时的单据资料不符，请联系管理员核对".into())
}

pub(crate) fn stock_adjustment_approval_route_not_found() -> Error {
    Error::NotFound("没有找到库存调整单可用的审批流程，请联系管理员核对流程设置".into())
}
