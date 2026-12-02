use crate::Error;

pub(crate) fn limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("订单资金线索超过上限，请按时间范围核查".into())
}

pub(crate) fn page_evidence_limit_limit_exceeded() -> Error {
    Error::ValidationError("资金证据页超过上限".into())
}

pub(crate) fn read_limit_invalid() -> Error {
    Error::ValidationError("资金证据读取上限须为1至1000".into())
}
