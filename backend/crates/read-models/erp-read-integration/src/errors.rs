use crate::Error;

pub(crate) fn integration_detail_authorization_model_mismatch() -> Error {
    Error::ValidationError("集成详情授权模型与仓储不匹配".into())
}

pub(crate) fn integration_error_tasks_ambiguous() -> Error {
    Error::ConflictError("这条异常关联了多个处理待办，请联系管理员核对负责的待办".into())
}

pub(crate) fn integration_object_not_visible() -> Error {
    Error::NotFound("集成对象不存在或无权查看".into())
}

pub(crate) fn reconciliation_difference_tasks_ambiguous() -> Error {
    Error::ConflictError("这条对账差异关联了多个处理待办，请联系管理员核对负责的待办".into())
}
