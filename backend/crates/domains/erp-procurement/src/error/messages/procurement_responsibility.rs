use crate::Error;

pub(crate) const ACTOR_REQUIRED: &str = "操作人不能为空";
pub(crate) const ACTOR_TOO_LONG: &str = "操作人过长";
pub(crate) fn owner_changed() -> Error {
    Error::ConflictError("负责人池分配顺序已变化，请重新提交".into())
}

pub(crate) fn owner_product_required() -> Error {
    Error::ValidationError("同一单命中同一负责人池的商品必须由同一采购负责".into())
}

pub(crate) const OWNER_UNSUPPORTED_DEPLOYMENT: &str =
    "默认负责人池须包含 1 至 100 人，请维护旧规则后重新启动";
pub(crate) fn procurement_catalog_failed() -> Error {
    Error::Internal("采购责任目录事实未完整返回".into())
}

pub(crate) fn procurement_changed() -> Error {
    Error::ConflictError("采购责任规则已变化，请重新提交".into())
}

pub(crate) fn procurement_not_found() -> Error {
    Error::NotFound("采购责任规则不存在".into())
}

pub(crate) const PROCUREMENT_OWNER_LOGIN_REQUIRED: &str = "采购负责人必须为可登录后台账号";
pub(crate) fn procurement_owner_required() -> Error {
    Error::ValidationError("所选采购负责人必须为可登录后台账号，请重新选择".into())
}

pub(crate) const PROCUREMENT_OWNER_TOO_LONG: &str = "采购负责人过长";
pub(crate) const PROCUREMENT_PARSE_DISALLOWED: &str = "采购责任解析行键不能重复";
pub(crate) const PROCUREMENT_PARSE_FAILED: &str = "采购责任解析失败：未配置具体默认调度人";
pub(crate) const PROCUREMENT_PARSE_INVALID: &str = "采购责任解析发现分类父级环";
pub(crate) const PROCUREMENT_PARSE_KEY_REQUIRED: &str = "采购责任解析行键不能为空";
pub(crate) const PROCUREMENT_PARSE_KEY_TOO_LONG: &str = "采购责任解析行键过长";
pub(crate) const PROCUREMENT_PARSE_MISSING: &str = "采购责任解析缺少商品分类";
pub(crate) const PROCUREMENT_PARSE_REQUIRED: &str = "采购责任解析行数必须在1-200之间";
pub(crate) const PROCUREMENT_PARSE_TOO_LONG: &str = "采购责任解析行键过长";
pub(crate) fn procurement_product_not_found() -> Error {
    Error::ValidationError("采购责任规则关联的商品、分类或品牌不存在或已删除，请重新选择".into())
}

pub(crate) const PROCUREMENT_REQUIRED: &str = "采购责任规则不能为空";
pub(crate) const PROCUREMENT_RESPONSIBILITY_PROCUREMENT_OWNER_REQUIRED: &str = "采购负责人不能为空";
pub(crate) const PROCUREMENT_RESPONSIBILITY_PROCUREMENT_PARSE_REQUIRED: &str = "采购责任解析行键不能为空";
pub(crate) const RESOLUTION_LINE_KEY_REQUIRES_CANONICAL_VALUE: &str = "采购责任解析行键必须使用规范化稳定值";
pub(crate) fn procurement_revision_changed() -> Error {
    Error::ConflictError("采购责任规则版本已变化".into())
}

pub(crate) const PROCUREMENT_SELECTION_MISMATCH: &str = "采购责任规则类型与选择器字段不一致";
pub(crate) const PROCUREMENT_TOO_LONG: &str = "采购责任规则过长";
pub(crate) const PRODUCT_EFFECTIVE_REVISION_MISSING: &str = "所选商品缺少生效版本资料，请先维护商品档案";
pub(crate) const PRODUCT_EFFECTIVE_REVISION_NOT_FOUND: &str =
    "所选商品的生效版本不存在或已删除，请刷新商品档案";
pub(crate) const PRODUCT_INVALID: &str = "商品分类父级关系存在环";
pub(crate) const PRODUCT_NOT_FOUND: &str = "所选商品分类不存在，请核对商品分类设置";
pub(crate) const SKU_DELETE_NOT_FOUND: &str = "所选 SKU 不存在或已删除，请重新选择";
pub(crate) const SKU_PRODUCT_NOT_FOUND: &str = "所选 SKU 关联的商品不存在或已删除，请重新选择";
