use crate::Error;

pub(crate) fn data_forbidden() -> Error {
    Error::Forbidden("仅启用的 admin 超级管理员可以清空演示数据库".into())
}

pub(crate) fn data_not_found() -> Error {
    Error::Forbidden("admin 账号不存在，拒绝清空数据库".into())
}

pub(crate) fn role_data_not_found() -> Error {
    Error::Forbidden("admin 超管角色不存在，拒绝清空数据库".into())
}
