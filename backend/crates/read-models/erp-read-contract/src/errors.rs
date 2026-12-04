use crate::Error;

pub(crate) fn contract_attachment_not_visible() -> Error {
    Error::NotFound("合同附件不存在或无权查看".into())
}

pub(crate) fn contract_attachment_unavailable() -> Error {
    Error::ValidationError("暂时无法查看合同附件，请从合同详情重新打开附件".into())
}
