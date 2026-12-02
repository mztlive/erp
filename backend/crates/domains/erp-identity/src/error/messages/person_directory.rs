use crate::Error;

pub(crate) fn catalog_revision_too_long() -> Error {
    Error::ValidationError("目录授权版本过长".into())
}

pub(crate) fn catalog_scope_required() -> Error {
    Error::ValidationError("后续页必须携带目录范围版本".into())
}

pub(crate) fn data_scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：数据范围已变化，请从第一页刷新".into())
}

pub(crate) fn maintenance_query_invalid() -> Error {
    Error::ValidationError("只允许维护后台账号查询资格".into())
}

pub(crate) fn maintenance_reason_invalid() -> Error {
    Error::ValidationError("维护原因须为 1 到 500 字".into())
}

pub(crate) fn manage_target_not_found() -> Error {
    Error::NotFound("后台账号不存在".into())
}

pub(crate) fn organization_not_found() -> Error {
    Error::ValidationError("组织筛选目标不存在或已停用".into())
}

pub(crate) fn page_size_invalid() -> Error {
    Error::ValidationError("页大小必须在 1 到 100 之间".into())
}

pub(crate) fn parse_requires_eligible_state() -> Error {
    Error::ValidationError("只有指定组织时才能包含下级".into())
}

pub(crate) fn query_conflict() -> Error {
    Error::ConflictError("查询资格已终止".into())
}

pub(crate) fn query_not_found() -> Error {
    Error::ConflictError("查询资格不存在，须先显式授予".into())
}

pub(crate) fn query_required() -> Error {
    Error::ValidationError("查询资格账号不能为空".into())
}

pub(crate) fn query_revision_changed() -> Error {
    Error::ConflictError("查询资格版本已变化".into())
}

pub(crate) fn search_chars_count_invalid() -> Error {
    Error::ValidationError("搜索词最多 200 个字符".into())
}

pub(crate) fn staff_catalog_invalid() -> Error {
    Error::ValidationError("后台人员目录不使用岗位资格记录".into())
}

pub(crate) fn staff_catalog_missing() -> Error {
    Error::Internal("人员目录版本索引缺少身份".into())
}

pub(crate) fn staff_catalog_query_invalid() -> Error {
    Error::ValidationError("后台人员目录无需查询资格".into())
}

pub(crate) fn staff_invalid() -> Error {
    Error::ValidationError("已选人员须为 1 到 100 项".into())
}

pub(crate) fn start_required() -> Error {
    Error::ValidationError("页码必须从 1 开始".into())
}
