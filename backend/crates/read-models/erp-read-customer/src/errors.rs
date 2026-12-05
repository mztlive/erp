use crate::Error;

pub(crate) fn account_inactive() -> Error {
    Error::Forbidden("账号已失效".into())
}

pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("客户不存在".into())
}

pub(crate) fn customer_party_not_found() -> Error {
    Error::NotFound("客户关联主体不存在".into())
}

pub(crate) fn system_time_invalid() -> Error {
    Error::Internal("系统时间非法".into())
}

pub(crate) const CUSTOMER_LIST_SNAPSHOT_REQUIRED: &str = "客户列表必须使用快照事务";
pub(crate) const CUSTOMER_QUERY_LIMIT: &str = "客户查询超过上限，请收窄组织或负责人条件";
pub(crate) const ORGANIZATION_MEMBER_LIMIT: &str = "组织成员超过查询上限，请收窄组织筛选";

pub(crate) fn customer_detail_snapshot_required() -> Error {
    Error::ValidationError("客户详情必须使用快照事务".into())
}

pub(crate) fn customer_not_found_or_inaccessible() -> Error {
    Error::NotFound("客户不存在或无权查看".into())
}

pub(crate) fn selection_organization_invalid() -> Error {
    Error::ValidationError("请选择一个组织后再勾选包含下级组织".into())
}

pub(crate) fn query_limit_exceeded(message: &str) -> Error {
    Error::ValidationError(format!("{message}，请收窄授权范围"))
}
