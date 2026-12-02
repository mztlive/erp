use crate::Error;

pub(crate) fn catalog_organization_missing() -> Error {
    Error::ValidationError("目录组织筛选缺少主属关系查询".into())
}

pub(crate) fn query_limit_exceeded() -> Error {
    Error::ValidationError("页码超过查询上限".into())
}

pub(crate) fn staff_catalog_exceeded() -> Error {
    Error::ValidationError("人员目录超过查询上限，请收窄组织或搜索条件".into())
}

pub(crate) fn staff_catalog_mismatch() -> Error {
    Error::ValidationError("人员目录授权模型不匹配".into())
}
