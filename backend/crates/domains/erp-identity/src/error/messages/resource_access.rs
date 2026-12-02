use crate::Error;

pub(crate) const ACTOR_REQUIRED: &str = "操作人不能为空";
pub(crate) const ACTOR_TOO_LONG: &str = "操作人过长";
pub(crate) fn apply_invalid() -> Error {
    Error::ValidationError("接收账号不可用".into())
}

pub(crate) fn handle_source_disallowed() -> Error {
    Error::Forbidden("自动处理器不能修改人工来源".into())
}

pub(crate) fn key_mismatch() -> Error {
    Error::ConflictError("同事件键的业务证据不一致".into())
}

pub(crate) fn normalize_required_text_ref_id_invalid() -> Error {
    Error::ValidationError("业务事件证据不能带首尾空白".into())
}

pub(crate) const NORMALIZE_REQUIRED_TEXT_REF_ID_NORMALIZE_REQUIRED_TEXT_REF: &str = "业务事件证据不能为空";
pub(crate) fn normalize_required_text_ref_recipient_invalid() -> Error {
    Error::ValidationError("请去掉账号开头和结尾的空格".into())
}

pub(crate) const NORMALIZE_REQUIRED_TEXT_REF_RECIPIENT_NORMALIZE_REQUIRED_TEXT_REF: &str = "接收账号不能为空";
pub(crate) fn pagination_invalid() -> Error {
    Error::ValidationError("分页位置无效，请回到第一页重新查询".into())
}

pub(crate) const PAGINATION_MISSING: &str = "缺少分页位置，请回到第一页重新查询";
pub(crate) fn publish_transaction_required() -> Error {
    Error::Internal("授权发布必须加入调用方事务".into())
}

pub(crate) const REASON_REQUIRED: &str = "原因不能为空";
pub(crate) const REASON_TOO_LONG: &str = "原因过长";
pub(crate) fn record_mismatch() -> Error {
    Error::ConflictError("授权事件记录不一致".into())
}

pub(crate) fn record_read_disallowed() -> Error {
    Error::Forbidden("指定记录读取授权不能用于原单据写入".into())
}

pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("授权事实或规则版本倒退".into())
}

pub(crate) fn revision_result_mismatch() -> Error {
    Error::ConflictError("同版本授权结果不一致".into())
}

pub(crate) fn revision_time_must_be_positive() -> Error {
    Error::ValidationError("业务事件事实版本和发生时间必须为正数".into())
}

pub(crate) const REVOKE_REASON_REQUIRED: &str = "撤销原因不能为空";
pub(crate) fn source_conflict() -> Error {
    Error::ConflictError("授权来源已经终止".into())
}

pub(crate) fn source_disallowed() -> Error {
    Error::ValidationError("来源身份不能带首尾空白".into())
}

pub(crate) fn source_invalid() -> Error {
    Error::ValidationError("单来源最多 1000 个目标".into())
}

pub(crate) const SOURCE_NORMALIZE_REQUIRED_TEXT_REF: &str = "业务事件证据过长";
pub(crate) fn source_not_found() -> Error {
    Error::NotFound("授权来源不存在".into())
}

pub(crate) fn source_read_invalid() -> Error {
    Error::ValidationError("授权来源读取跨越执行阶段".into())
}

pub(crate) fn source_read_missing() -> Error {
    Error::ValidationError("授权来源读取缺少执行边界".into())
}

pub(crate) const SOURCE_REQUIRED: &str = "来源身份不能为空";
pub(crate) fn source_revision_changed() -> Error {
    Error::ConflictError("授权来源版本已变化".into())
}

pub(crate) const SOURCE_TOO_LONG: &str = "来源身份过长";
pub(crate) fn source_unsupported() -> Error {
    Error::ValidationError("管理员仅支持手动添加授权来源，请核对授权方式后重试".into())
}

pub(crate) fn status_lease_owner_as_deref_conflict() -> Error {
    Error::ConflictError("授权事件领取已失效".into())
}

pub(crate) fn update_key_event_conflict() -> Error {
    Error::ConflictError("自动授权业务关联或正式分配事实不一致".into())
}

pub(crate) const VALIDATE_GRANT_CURSOR_PAGINATION_INVALID: &str = "分页位置无效，请回到第一页重新查询";
pub(crate) const VALIDATE_NORMALIZE_REQUIRED_TEXT_REF: &str = "接收账号过长";
