use crate::Error;

pub(crate) fn role_required() -> Error {
    Error::ValidationError("修改角色必须提供原角色集合".into())
}

pub(crate) fn save_invalid() -> Error {
    Error::ValidationError("没有需要保存的修改".into())
}

pub(crate) fn staff_required() -> Error {
    Error::ValidationError("人员不能为空".into())
}

pub(crate) fn staff_role_changed() -> Error {
    Error::ConflictError("人员角色已变化，请刷新后重新编辑".into())
}
