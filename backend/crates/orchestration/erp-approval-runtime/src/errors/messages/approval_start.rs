use crate::Error;

pub(crate) fn approval_task_submission_not_found() -> Error {
    Error::ConflictError("找不到该审批任务提交时的单据资料，请联系管理员核对".into())
}
