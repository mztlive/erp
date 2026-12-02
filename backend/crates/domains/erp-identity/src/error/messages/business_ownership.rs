use crate::Error;

pub(crate) fn owner_organization_blocked() -> Error {
    Error::BusinessLogicError("负责人所属组织已停用".into())
}

pub(crate) fn owner_primary_organization_changed() -> Error {
    Error::ConflictError("负责人主属组织已变化，请重新创建".into())
}

pub(crate) fn owner_primary_organization_missing() -> Error {
    Error::BusinessLogicError("负责人缺少有效主属组织，请先维护组织成员".into())
}

pub(crate) fn owner_required() -> Error {
    Error::BusinessLogicError("业务负责人必须为有效后台账号".into())
}
