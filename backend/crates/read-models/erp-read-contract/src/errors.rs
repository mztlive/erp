use crate::Error;

pub(crate) fn contract_detail_not_visible() -> Error {
    Error::NotFound("合同不存在或无权查看".into())
}

pub(crate) fn contract_attachment_not_visible() -> Error {
    Error::NotFound("合同附件不存在或无权查看".into())
}

pub(crate) fn contract_attachment_unavailable() -> Error {
    Error::ValidationError("暂时无法查看合同附件，请从合同详情重新打开附件".into())
}

pub(crate) const CONTRACT_TRANSACTION_REQUIRED: &str = "合同列表必须使用快照事务";

pub(crate) fn contract_scope_limit_exceeded() -> Error {
    Error::ValidationError("合同基础范围超过上限，请收窄客户、组织、合同号或状态条件".into())
}

pub(crate) fn organization_invalid() -> Error {
    Error::ValidationError("勾选包含下级组织时，请先选择一个组织".into())
}

pub(crate) fn organization_query_exceeded() -> Error {
    Error::ValidationError("组织成员超过查询上限，请收窄组织筛选".into())
}
