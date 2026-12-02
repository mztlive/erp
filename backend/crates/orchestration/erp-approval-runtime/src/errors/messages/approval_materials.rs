use crate::Error;

pub(crate) fn approval_attachment_changed() -> Error {
    Error::ConflictError("审批附件在读取期间已变化，请重新打开".into())
}

pub(crate) fn approval_attachment_forbidden() -> Error {
    Error::Forbidden("审批附件当前不可读取".into())
}

pub(crate) fn approval_attachment_not_found() -> Error {
    Error::NotFound("审批附件不存在，请刷新后重新打开".into())
}

pub(crate) fn approval_changed() -> Error {
    Error::ConflictError("审批资料已变化，请重新读取".into())
}

pub(crate) fn checked_approval_attachment_changed() -> Error {
    Error::ConflictError("审批附件已变化，请重新核对提交资料".into())
}

pub(crate) fn staff_submission_restricted() -> Error {
    Error::Forbidden("抄送人员只能查看本次提交所附的文件，请向提交人核对".into())
}
