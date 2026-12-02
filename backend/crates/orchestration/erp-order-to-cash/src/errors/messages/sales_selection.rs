use crate::Error;

pub(crate) fn accepted_forbidden() -> Error {
    Error::Forbidden("访问密码有误，请核对后重新输入".into())
}

pub(crate) fn input_selection_forbidden() -> Error {
    Error::Forbidden("请先输入选品访问密码".into())
}

pub(crate) fn owner_organization_required() -> Error {
    Error::ValidationError("销售负责人与业务组织必填".into())
}

pub(crate) fn password_hash_failed() -> Error {
    Error::Internal("密码设置失败".into())
}

pub(crate) fn password_hash_invalid() -> Error {
    Error::ValidationError("访问密码须为8至64个字符".into())
}

pub(crate) fn public_access_failed() -> Error {
    Error::Internal("密码设置暂不可用".into())
}

pub(crate) fn public_unlock_failed() -> Error {
    Error::Internal("密码验证失败".into())
}

pub(crate) const READ_CUSTOMER_NOT_FOUND: &str = "未能读取所选客户资料，请刷新后重新选择客户";
pub(crate) fn request_blocked() -> Error {
    Error::BusinessLogicError("请求过于频繁，请稍后重试".into())
}

pub(crate) fn sales_selection_failed() -> Error {
    Error::Internal("密码验证暂不可用".into())
}

pub(crate) const SAVE_SELECTION_SELECTION_PREPARE_FAILED: &str = "未能保存选品图片，请重新准备选品资料";
pub(crate) fn selection_booklet_forbidden() -> Error {
    Error::Forbidden("选品册尚未设置访问密码，请联系业务员".into())
}

pub(crate) fn selection_booklet_not_found_or_inaccessible() -> Error {
    Error::NotFound("选品册不存在或无权查看".into())
}

pub(crate) const SELECTION_IMAGE_UNAVAILABLE: &str = "选品图片暂无法打开，请刷新后重新查看";
