use crate::Error;

pub(crate) const CUSTOMER_NAME_REQUIRED: &str = "客户名称不能为空";
pub(crate) const CUSTOMER_NAME_TOO_LONG: &str = "客户名称过长";
pub(crate) const DRAFT_REVISION_MUST_BE_POSITIVE: &str = "草稿版本必须为正整数";
pub(crate) const FULFILLMENT_REQUIRED: &str = "卡券类目与卡券履约期限必须同时提供或同时省略";
pub(crate) const LINE_NO_MUST_BE_POSITIVE: &str = "行号必须为正整数";
pub(crate) const NAME_REQUIRED: &str = "销售项名称不能为空";
pub(crate) const NAME_TOO_LONG: &str = "销售项名称过长";
pub(crate) const ORGANIZATION_REQUIRED: &str = "业务组织不能为空";
pub(crate) const SALES_ORDER_SUBMISSION_MISMATCH: &str = "销售单业务性质与提交不一致";
pub(crate) const SUBMISSION_MUST_BE_POSITIVE: &str = "提交序号必须为正整数";
pub(crate) const SUBMISSION_REQUIRED: &str = "提交人不能为空";
pub(crate) const SUBMISSION_TOO_LONG: &str = "提交人过长";
pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}
