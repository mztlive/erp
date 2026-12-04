use crate::Error;

pub(crate) fn integration_error_tasks_ambiguous() -> Error {
    Error::ConflictError("这条异常关联了多个处理待办，请联系管理员核对负责的待办".into())
}

pub(crate) fn reconciliation_difference_tasks_ambiguous() -> Error {
    Error::ConflictError("这条对账差异关联了多个处理待办，请联系管理员核对负责的待办".into())
}
