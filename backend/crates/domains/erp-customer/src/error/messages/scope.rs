use crate::Error;

pub(crate) fn customer_invalid() -> Error {
    Error::ValidationError("客户总数超限".into())
}

pub(crate) fn customer_query_mismatch() -> Error {
    Error::ValidationError("客户查询模型不匹配".into())
}

pub(crate) const CUSTOMER_QUERY_LIMIT: &str = "客户查询超过上限，请收窄组织或负责人条件";

pub(crate) const ORGANIZATION_MEMBER_LIMIT: &str = "组织成员超过查询上限，请收窄组织筛选";
