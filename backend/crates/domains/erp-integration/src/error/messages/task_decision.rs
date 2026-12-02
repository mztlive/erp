use crate::Error;

pub(crate) fn ensure_direct_version_revision_changed() -> Error {
    Error::ConflictError("差异决定版本已变化，请刷新后重试".into())
}

pub(crate) fn error_action_fact_requires_eligible_state() -> Error {
    Error::BusinessLogicError(
        "只有确认原操作没有产生结果，且此类失败允许重新处理时才能继续，请先查询原操作结果".into(),
    )
}

pub(crate) fn evidence_refs_invalid() -> Error {
    Error::ValidationError("终态对账必须提供证据引用".into())
}

pub(crate) fn is_open_latest_conflict() -> Error {
    Error::ConflictError("对账差异已形成正式结论".into())
}

pub(crate) fn load_difference_not_found() -> Error {
    Error::NotFound("对账差异不存在".into())
}

pub(crate) fn quantity_limit_limit_exceeded() -> Error {
    Error::ValidationError("证据引用数量超过上限".into())
}

pub(crate) fn reason_revision_must_be_positive() -> Error {
    Error::ValidationError("原因注册表版本必须大于 0".into())
}

pub(crate) fn result_required() -> Error {
    Error::ValidationError("关联补偿必须提供补偿结果证据".into())
}

pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("对账差异业务版本已变化".into())
}

pub(crate) fn revision_must_be_positive() -> Error {
    Error::ValidationError("证据策略版本必须大于 0".into())
}

pub(crate) fn summary_len_invalid() -> Error {
    Error::ValidationError("动作证据摘要过长".into())
}

pub(crate) fn task_conflict() -> Error {
    Error::ConflictError("集成错误任务已终结".into())
}

pub(crate) fn task_not_found() -> Error {
    Error::NotFound("集成错误任务不存在".into())
}

pub(crate) fn task_required() -> Error {
    Error::ValidationError("完成任务必须提供终态证据引用".into())
}

pub(crate) fn task_revision_changed() -> Error {
    Error::ConflictError("错误任务业务版本已变化".into())
}
