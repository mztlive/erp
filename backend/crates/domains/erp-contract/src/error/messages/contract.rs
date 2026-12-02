use crate::Error;

pub(crate) fn contract_conflict() -> Error {
    Error::ConflictError("合同已被修改，请刷新后重新核对共享人员".into())
}

pub(crate) const CONTRACT_CONTRACT_REQUIRED: &str = "合同负责销售不能为空";
pub(crate) const CONTRACT_CUSTOMER_MISMATCH: &str = "合同引用的客户、身份或编号不匹配";
pub(crate) const CONTRACT_DISALLOWED: &str = "已终止或已到期的合同不允许修改";
pub(crate) const CONTRACT_INVALID: &str = "一份合同最多共享给100名销售";
pub(crate) fn contract_not_found() -> Error {
    Error::NotFound("合同不存在".into())
}

pub(crate) fn contract_not_found_or_inaccessible() -> Error {
    Error::NotFound("合同不存在或无权修改".into())
}

pub(crate) const CONTRACT_NUMBER_REQUIRED: &str = "合同编号不能为空";
pub(crate) const CONTRACT_NUMBER_TOO_LONG: &str = "合同编号过长";
pub(crate) const CONTRACT_REQUIRED: &str = "合同有效期止必须晚于有效期起";
pub(crate) const CONTRACT_REVISION_MUST_BE_POSITIVE: &str = "合同版本号必须为正整数";
pub(crate) const CONTRACT_REVISION_OVERFLOW: &str = "合同版本号溢出";
pub(crate) const CONTRACT_REVISION_UNSUPPORTED: &str = "合同版本是不可变修订，不支持更新";
pub(crate) fn contract_scope_limit_exceeded() -> Error {
    Error::ValidationError("合同基础范围超过上限，请收窄客户、组织、合同号或状态条件".into())
}

pub(crate) fn contract_selection_required() -> Error {
    Error::ValidationError("归档合同必须明确选择我方结算主体".into())
}

pub(crate) const CONTRACT_STAFF_INVALID: &str = "请先核对并补齐合同负责销售，再调整共享人员";
pub(crate) const CONTRACT_TRANSACTION_REQUIRED: &str = "合同列表必须使用快照事务";
pub(crate) fn customer_contract_blocked() -> Error {
    Error::BusinessLogicError("客户已停用，禁止归档新合同".into())
}

pub(crate) const CUSTOMER_NAME_REQUIRED: &str = "客户名称不能为空";
pub(crate) const CUSTOMER_NAME_TOO_LONG: &str = "客户名称过长";
pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("客户不存在".into())
}

pub(crate) const ENTITY_NORMALIZE_REQUIRED_TEXT: &str = "负责销售账号过长";
pub(crate) const INVOICING_REQUIRED: &str = "开票类型不能为空";
pub(crate) const INVOICING_TOO_LONG: &str = "开票类型过长";
pub(crate) const LOAD_CONTRACT_DETAIL_CONTRACT_NOT_FOUND_OR_INACCESSIBLE: &str = "合同不存在或无权查看";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "税点不能为空";
pub(crate) const NORMALIZED_ORGANIZATION_INVALID: &str = "勾选包含下级组织时，请先选择一个组织";
pub(crate) fn organization_invalid() -> Error {
    Error::ValidationError("勾选包含下级组织时，请先选择一个组织".into())
}

pub(crate) fn organization_query_exceeded() -> Error {
    Error::ValidationError("组织成员超过查询上限，请收窄组织筛选".into())
}

pub(crate) const PAYMENT_NAME_REQUIRED: &str = "付款条件名称不能为空";
pub(crate) const PAYMENT_NAME_TOO_LONG: &str = "付款条件名称过长";
pub(crate) const PAYMENT_REQUIRED: &str = "付款条件代码不能为空";
pub(crate) const PAYMENT_TOO_LONG: &str = "付款条件代码过长";
pub(crate) fn require_active_sales_not_found() -> Error {
    Error::NotFound("共享销售账号不存在".into())
}

pub(crate) const SETTLEMENT_NAME_REQUIRED: &str = "结算主体名称不能为空";
pub(crate) const SETTLEMENT_NAME_TOO_LONG: &str = "结算主体名称过长";
pub(crate) fn settlement_required() -> Error {
    Error::ValidationError("我方结算主体必须是启用且资料完整的我方公司".into())
}

pub(crate) const SNAPSHOT_NORMALIZE_REQUIRED_TEXT: &str = "税点过长";
pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}

pub(crate) const USER_LEN_INVALID: &str = "共享销售账号无效";
