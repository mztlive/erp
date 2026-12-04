use erp_query_error::Error;

pub fn organization_required_for_descendants() -> Error {
    Error::ValidationError("包含下级时必须提供组织筛选".into())
}
