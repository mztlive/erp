use crate::Error;

pub(crate) fn approval_mismatch() -> Error {
    Error::ValidationError("审批进展授权模型不匹配".into())
}

pub(crate) const DUPLICATE_PUBLISHED_DEFINITION_STATUS: &str =
    "duplicate published definition catalog status";
pub(crate) const DUPLICATE_DRAFT_DEFINITION_STATUS: &str = "duplicate draft definition catalog status";
pub(crate) const RETIRED_DEFINITION_IN_CATALOG: &str = "retired definition in catalog projection";
pub(crate) const DUPLICATE_PUBLISHED_DEFINITION: &str = "duplicate published definition";
pub(crate) const DYNAMIC_APPROVAL_ASSIGNMENT: &str = "dynamic approval assignment";
pub(crate) const APPROVAL_ROUTE_NODE_LIMIT: &str = "approval route node limit";
