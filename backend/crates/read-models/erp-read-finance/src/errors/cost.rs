use crate::Error;

pub(crate) fn cost_allocation_created_at_missing() -> Error {
    Error::Internal("成本分配缺少持久化创建时间".into())
}

pub(crate) fn cost_allocation_query_limit() -> Error {
    Error::ValidationError("成本分配超过查询上限，请收窄业务条件".into())
}

pub(crate) fn cost_not_visible() -> Error {
    Error::NotFound("成本不存在或无权查看".into())
}

pub(crate) fn cost_query_limit() -> Error {
    Error::ValidationError("成本查询超过上限，请指定供应商或成本类型".into())
}
