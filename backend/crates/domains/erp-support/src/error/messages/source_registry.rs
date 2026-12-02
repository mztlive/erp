use crate::Error;

pub(crate) const EXPIRE_REQUIRES_ELIGIBLE_STATE: &str = "只有有效映射目标可以失效";
pub(crate) const MAPPING_REQUIRED: &str = "映射责任人不能为空";
pub(crate) const MAPPING_TIME_REQUIRED: &str = "映射失效时间必须晚于生效时间";
pub(crate) const MAPPING_TOO_LONG: &str = "映射责任人过长";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "外部ID不能为空";
pub(crate) const OBJECT_REQUIRED: &str = "内部对象ID不能为空";
pub(crate) const OBJECT_TOO_LONG: &str = "内部对象ID过长";
pub(crate) const SOURCE_REGISTRY_NORMALIZE_REQUIRED_TEXT: &str = "外部ID过长";
pub(crate) const SOURCE_SYSTEM_NAME_REQUIRED: &str = "来源系统名称不能为空";
pub(crate) const SOURCE_SYSTEM_NAME_TOO_LONG: &str = "来源系统名称过长";
pub(crate) fn source_system_not_found() -> Error {
    Error::NotFound("来源系统不存在".into())
}

pub(crate) const SOURCE_SYSTEM_REQUIRED: &str = "来源系统代码不能为空";
pub(crate) const SOURCE_SYSTEM_TOO_LONG: &str = "来源系统代码过长";

pub(crate) const MAPPING_TIME_AND_ACTOR_MISMATCH: &str = "映射时间与映射责任人必须同时提供或同时省略";

pub(crate) const CONFIRMATION_TIME_AND_ACTOR_MISMATCH: &str = "确认时间与确认人必须同时提供或同时省略";
