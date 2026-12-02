use crate::Error;

pub(crate) fn account_handle_blocked() -> Error {
    Error::BusinessLogicError("账户在平衡核对后仍有新的资金风险或处理记录，请先完成最新核对后再操作".into())
}

pub(crate) fn account_handle_limit_exceeded() -> Error {
    Error::BusinessLogicError("账户待处理占用超过上限，请先分批核实原执行".into())
}

pub(crate) fn account_source_conflict() -> Error {
    Error::BusinessLogicError("账户仍有未应用资金、来源冲突或未完成核销，请先处理原记录".into())
}

pub(crate) fn limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("待人工核验资金超过上限，请先分批处理原资金".into())
}

pub(crate) fn query_scope_invalid() -> Error {
    Error::BusinessLogicError("资金查询覆盖范围无效或过大".into())
}

pub(crate) fn record_limit_limit_exceeded() -> Error {
    Error::BusinessLogicError("未结案对账记录超过上限，请先分批核实原差异".into())
}

pub(crate) fn scope_blocked() -> Error {
    Error::BusinessLogicError("资金证据尚未连续覆盖所选核对范围，请先补查原资金明细".into())
}

pub(crate) fn scope_query_incomplete() -> Error {
    Error::BusinessLogicError("所选范围仍有未完成资金查询，不能解除风险限制".into())
}
