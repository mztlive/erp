use crate::Error;

pub(crate) fn accounts_iter_any_invalid() -> Error {
    Error::ValidationError("抄送人不存在、已停用或不是内部账号，请重新选择".into())
}

pub(crate) const AUTHORIZED_RECEIPT_UNSUPPORTED_DEPLOYMENT: &str = "抄送授权阶段已失效";
pub(crate) fn configuration_invalid() -> Error {
    Error::ValidationError("最多配置 54 条抄送规则".into())
}

pub(crate) fn configuration_restricted() -> Error {
    Error::ValidationError("同一抄送时机只能配置一次".into())
}

pub(crate) fn id_len_invalid() -> Error {
    Error::ValidationError("抄送人身份无效".into())
}

pub(crate) const MODEL_RESOURCE_APPROVAL_COPY_UNSUPPORTED_DEPLOYMENT: &str = "抄送授权模型不匹配";
pub(crate) fn node_invalid() -> Error {
    Error::ValidationError("抄送节点不属于当前流程".into())
}

pub(crate) const PREDICATE_INVALID: &str = "抄送仅提供真实收件人事实";
pub(crate) fn prepare_configuration_invalid() -> Error {
    Error::ValidationError("每条抄送规则须配置 1 至 50 人".into())
}

pub(crate) const SCOPE_INVALID: &str = "抄送不继承当前业务单据范围";
