use crate::Error;

pub(crate) fn membership_validity_valid_from_conflict() -> Error {
    Error::ConflictError("关系刚生效，请稍后再调岗".into())
}

pub(crate) fn organization_conflict() -> Error {
    Error::ConflictError("组织仍有成员或有效下级，请先完成交接".into())
}

pub(crate) fn organization_invalid() -> Error {
    Error::ValidationError("组织已停用".into())
}

pub(crate) fn organization_revision_overflow() -> Error {
    Error::Internal("组织版本溢出".into())
}

pub(crate) fn organization_scope_changed() -> Error {
    Error::ConflictError("组织范围已变化，请刷新后重试".into())
}

pub(crate) fn reason_required() -> Error {
    Error::ValidationError("必须填写不超过1000字的变更原因".into())
}

pub(crate) fn selection_owner_invalid() -> Error {
    Error::ValidationError("请选择负责人，或明确清除负责人".into())
}

pub(crate) fn selection_staff_invalid() -> Error {
    Error::ValidationError("请选择人员".into())
}

pub(crate) fn staff_duplicate() -> Error {
    Error::ValidationError("人员重复或为空".into())
}

pub(crate) fn submission_number_invalid() -> Error {
    Error::ValidationError("本次操作的提交编号格式无效，请刷新页面后重试".into())
}

pub(crate) fn user_organization_conflict() -> Error {
    Error::ConflictError("用户已属于该组织".into())
}

pub(crate) fn user_primary_organization_disallowed() -> Error {
    Error::ConflictError("同一用户主属组织有效期不得重叠".into())
}
