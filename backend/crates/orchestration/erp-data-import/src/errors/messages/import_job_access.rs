use crate::Error;

pub(crate) fn import_task_changed() -> Error {
    Error::ConflictError("导入任务已变化，请重新下载".into())
}
