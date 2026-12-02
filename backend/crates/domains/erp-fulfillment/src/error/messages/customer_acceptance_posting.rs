pub(crate) const ACCEPTANCE_DISALLOWED: &str = "反向验收单不能再次冲正";
pub(crate) const ACCEPTANCE_FAILED: &str = "原验收分配没有对应验收行";
pub(crate) const ACCEPTANCE_FULFILLMENT_MISSING: &str = "验收行缺少履约分配";
pub(crate) const ACCEPTANCE_UNAVAILABLE: &str = "原验收单没有可冲正的内容，无法冲正";
pub(crate) const BATCH_ACCEPTANCE_DISALLOWED: &str = "该批次的已验收数量仍关联退货，不能冲正本次验收";
pub(crate) const CUSTOMER_ACCEPTANCE_CONFLICT: &str = "客户验收草稿不属于当前销售单";
pub(crate) const CUSTOMER_ACCEPTANCE_DRAFT_NOT_FOUND: &str = "客户验收草稿不存在";
pub(crate) const CUSTOMER_ACCEPTANCE_INVALID: &str = "请同时提供客户验收任务与当前版本，请刷新后重试";
pub(crate) const CUSTOMER_ACCEPTANCE_MISSING: &str = "新建客户验收缺少服务端单号";
pub(crate) const CUSTOMER_ACCEPTANCE_NOT_FOUND: &str = "客户验收单不存在";
pub(crate) const DRAFT_SUBMISSION_INVALID: &str = "请打开已有草稿并刷新后再提交";
pub(crate) const LOAD_FULFILLMENT_FACT_INVALID: &str = "电子交付事实不存在";
pub(crate) const SERVICE_FULFILLMENT_NOT_FOUND: &str = "服务履约事实不存在";
pub(crate) const SHIPMENT_NOT_FOUND: &str = "发货事实不存在";

pub(crate) const ACCEPTANCE_REQUEST_LINE_MISSING: &str = "登记请求缺少验收行";
