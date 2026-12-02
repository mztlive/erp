use crate::Error;

pub(crate) fn authorization_claimed_conflict() -> Error {
    Error::ConflictError("原授权领取身份缺失".into())
}

pub(crate) const AUTHORIZATION_CONFLICT: &str = "授权发送期限已到，禁止兑换";
pub(crate) const AUTHORIZATION_EVENT_INDEX_CONFLICT: &str = "原授权操作历史或所有者不匹配";
pub(crate) fn authorization_sent_conflict() -> Error {
    Error::ConflictError("原授权发送身份缺失".into())
}

pub(crate) const AUTHORIZATION_SOURCE_CONFLICT: &str = "原刷新或授权仍在发送期限内，禁止并发授权";
pub(crate) const AUTHORIZED_UID_FINGERPRINT_AS_DEREF_IS_SOME_AND_CONFLICT: &str =
    "京东返回账号身份与原授权不一致";
pub(crate) const AUTHORIZED_UID_FINGERPRINT_UID_CONFLICT: &str =
    "京东响应缺少原授权已确认的账号身份，需继续核实";
pub(crate) fn binding_mismatch() -> Error {
    Error::ConflictError("技术凭据与原账号或应用绑定不一致".into())
}

pub(crate) fn binding_not_found() -> Error {
    Error::NotFound("原技术凭据不存在或绑定不符".into())
}

pub(crate) fn changed_revision_changed() -> Error {
    Error::ConflictError("技术凭据版本或刷新所有者已变化，请查询原结果".into())
}

pub(crate) const CLAIM_REFRESH_INVALID: &str = "刷新租期超限";
pub(crate) fn claimed_conflict() -> Error {
    Error::ConflictError("技术凭据没有原领取身份".into())
}

pub(crate) fn code_unavailable() -> Error {
    Error::Internal("技术凭据无法编码为存储格式".into())
}

pub(crate) const COMPLETE_AUTHORIZATION_CONFLICT: &str = "原授权候选身份缺失";
pub(crate) const CONTAINS_CLAIM_LEASE_SECONDS_INVALID: &str = "刷新租期或原操作身份无效";
pub(crate) fn data_invalid() -> Error {
    Error::ConflictError("原技术凭据元数据无效或已停用".into())
}

pub(crate) const DEADLINE_INVALID: &str = "授权租期超限";
pub(crate) const END_CONFIGURATION_CONFLICT: &str = "原授权操作尚未结束或配置已更新，请刷新状态";
pub(crate) fn expires_at_now_invalid() -> Error {
    Error::ValidationError("技术凭据密文或授权有效期无效".into())
}

pub(crate) fn import_disallowed() -> Error {
    Error::ConflictError("原技术凭据正在刷新或需要明确重新授权，不能普通导入覆盖".into())
}

pub(crate) fn import_required() -> Error {
    Error::ConflictError("页面授权凭据必须由原账号重新核验授权，不能直接导入覆盖".into())
}

pub(crate) const INVALIDATE_REFRESH_CONFLICT: &str = "原刷新不允许标记授权失效";
pub(crate) const LEASE_UNTIL_NOW_CONFLICT: &str = "原刷新领取已到期，不能发送";
pub(crate) const LIMIT_HANDLE_BLOCKED: &str = "授权操作历史已达上限，需受控处理";
pub(crate) const LOCKED_IS_SOME_AND_ORIGINAL_CONFLICT: &str = "原凭据账号身份未核实或与候选账号不一致";
pub(crate) const LOGIN_CONFLICT: &str = "本次重新授权操作不可更换核验凭证或登录信息，请刷新后重试";
pub(crate) const MARK_AUTHORIZATION_EXCHANGE_SENT_CONFLICT: &str = "授权兑换没有有效的原发送身份";
pub(crate) const MARK_AUTHORIZATION_SENT_CONFLICT: &str = "授权没有有效的原领取";
pub(crate) const MARK_REFRESH_SENT_CONFLICT: &str = "原刷新没有有效的未发送领取";
pub(crate) const MATCHES_REFRESH_LEASE_UNTIL_CONFLICT: &str = "原刷新已发送或领取无效，不能释放";
pub(crate) const NUMBER_TOKEN_CONFLICT: &str = "授权操作编号已被令牌配置使用";
pub(crate) const REAUTHORIZATION_SOURCE_CONFLICT: &str = "原授权未到期、刷新仍在发送期限内或不需要重新授权";
pub(crate) const REJECT_AUTHORIZATION_CONFLICT: &str = "授权未得到可安全释放候选身份的明确拒绝";
pub(crate) const REQUIRE_REPLAY_REVISION_CONFLICT: &str =
    "本次授权操作不可更换账号、原版本或核验凭证，请刷新后重试";
pub(crate) const RESTORE_CONFLICT: &str = "恢复授权时请补充新授权信息与核验凭证";
pub(crate) const RESTORE_LIMIT_BLOCKED: &str = "技术凭据授权恢复历史已达上限，需受控归档后处理";
pub(crate) const RETRY_REQUIRED: &str = "必须明确登记新的授权，不能将重试当作重新授权";
pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("技术凭据版本已变化，请查询原结果后处理".into())
}

pub(crate) fn revision_conflict() -> Error {
    Error::ConflictError("技术凭据版本已达到存储边界".into())
}

pub(crate) fn revision_duplicate() -> Error {
    Error::ConflictError("技术凭据已存在或所见版本缺失，不能隐式覆盖或新建".into())
}

pub(crate) const REVISION_INVALID: &str = "授权租期或所见版本无效";
pub(crate) fn revision_missing() -> Error {
    Error::ConflictError("原授权缺少所见版本".into())
}

pub(crate) fn revision_out_of_range() -> Error {
    Error::ValidationError("技术凭据版本超出存储边界".into())
}

pub(crate) const REVISION_REQUIRED: &str = "原凭据授权必须指定所见版本";
pub(crate) const REVISION_RESTORE_DISALLOWED: &str = "首次授权不能携带原版本或冒充原授权恢复";
pub(crate) const SAVE_RESULT_DISALLOWED: &str = "原刷新不允许保存成功结果";
pub(crate) fn sent_conflict() -> Error {
    Error::ConflictError("技术凭据没有原发送身份".into())
}

pub(crate) fn service_time_conflict() -> Error {
    Error::ConflictError("服务器时间早于原技术凭据操作，请先核实时间".into())
}

pub(crate) const STATUS_CHANGED: &str = "原授权状态已变化";
pub(crate) const SUPPLIER_CREDENTIAL_CONFLICT: &str = "授权领取已到期，禁止发送";
pub(crate) fn supplier_credential_time_invalid() -> Error {
    Error::ValidationError("技术凭据时间无效".into())
}

pub(crate) const TIME_INVALID: &str = "技术凭据时间无效";
pub(crate) const TOKEN_CONFIGURATION_DISALLOWED: &str = "同一令牌配置操作不能更换内容或操作人";
pub(crate) const TOKEN_CONFIGURATION_INVALID: &str = "令牌配置所见版本无效";
pub(crate) const TOKEN_RECORD_NOT_FOUND: &str = "原令牌记录不存在，请刷新状态";
pub(crate) const TOKEN_SAVE_DISALLOWED: &str = "原授权未登记令牌兑换发送，不能保存结果";
pub(crate) const VALUE_LEN_BYTES_INVALID: &str = "授权账号核验信息无效，请重新核对";
pub(crate) fn value_trim_len_invalid() -> Error {
    Error::ValidationError("凭据标识或操作信息无效，请核对后重试".into())
}
