use crate::Error;

pub(crate) fn customer_conflict() -> Error {
    Error::ConflictError(
        "该企业已建立客户档案，请联系有权限的人员添加负责销售；停用或删除的客户须先恢复".into(),
    )
}

pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("客户关联主体不存在".into())
}

pub(crate) fn customer_unsupported() -> Error {
    Error::ValidationError("客户资料不支持此操作，请从客户详情重新选择".into())
}

pub(crate) fn name_conflict() -> Error {
    Error::ConflictError("名称或信用代码对应多个主体，请先核对并处理重复主体".into())
}

pub(crate) fn number_customer_conflict() -> Error {
    Error::ConflictError("本次操作编号已用于另一项客户资料办理，请核对原操作记录".into())
}

pub(crate) fn reuse_identity_conflict() -> Error {
    Error::ConflictError("已有主体的当前资料不完整，请先修复主体资料".into())
}

pub(crate) fn reuse_identity_customer_conflict() -> Error {
    Error::ConflictError("该企业已有主体资料但尚未建立客户档案。请勾选“复用已有企业资料”后提交，原有名称、信用代码和联系方式等资料将予以保留".into())
}

pub(crate) fn selection_customer_invalid() -> Error {
    Error::ValidationError("未选择要修订的客户，请返回客户列表重新选择".into())
}
