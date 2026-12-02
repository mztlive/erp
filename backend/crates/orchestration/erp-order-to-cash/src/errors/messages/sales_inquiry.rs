use crate::Error;

pub(crate) fn attachment_not_found() -> Error {
    Error::Forbidden("内部附件不存在或不可使用".into())
}

pub(crate) fn customer_name_missing() -> Error {
    Error::BusinessLogicError("客户主体缺少有效名称".into())
}

pub(crate) fn customer_not_found() -> Error {
    Error::NotFound("客户不存在或当前不可选用".into())
}

pub(crate) fn fee_duplicate() -> Error {
    Error::ValidationError("费用分摊身份重复".into())
}

pub(crate) fn fee_invalid() -> Error {
    Error::ValidationError("费用分摊须为 1 至 100 项".into())
}

pub(crate) fn import_source_missing() -> Error {
    Error::ValidationError("导入来源文件及行号缺失或过长".into())
}

pub(crate) fn import_supplier_invalid() -> Error {
    Error::ValidationError("每次须导入 1 至 1000 条供应商回复".into())
}

pub(crate) fn inquiry_command_failed() -> Error {
    Error::Internal("询价销售命令分派错误".into())
}

pub(crate) const INQUIRY_COMMAND_MISSING: &str = "询价命令回执缺少冻结状态";
pub(crate) fn inquiry_command_receipt_missing() -> Error {
    Error::Internal("询价命令回执缺少冻结结果".into())
}

pub(crate) fn inquiry_fee_blocked() -> Error {
    Error::BusinessLogicError("仅可向本询价关联的生效销售分摊费用".into())
}

pub(crate) const INQUIRY_FEE_CHANGED: &str = "询价费用或可用余额已变化，请重新查询";
pub(crate) const INQUIRY_FEE_MISSING: &str = "询价费用快照缺失";
pub(crate) const INQUIRY_FEE_SOURCE_NOT_FOUND: &str = "询价费用来源不存在或不适用";
pub(crate) fn inquiry_not_found_or_inaccessible() -> Error {
    Error::NotFound("询价不存在或无权查看".into())
}

pub(crate) fn inquiry_permission_forbidden() -> Error {
    Error::Forbidden("当前账号不具备此次询价操作所需的全部权限，请联系管理员".into())
}

pub(crate) fn inquiry_procurement_blocked() -> Error {
    Error::BusinessLogicError("询价责任采购账号已失效".into())
}

pub(crate) fn inquiry_procurement_failed() -> Error {
    Error::Internal("询价采购命令分派错误".into())
}

pub(crate) fn inquiry_product_disallowed() -> Error {
    Error::Forbidden("当前已不负责该询价商品，不能发起新一轮报价".into())
}

pub(crate) fn inquiry_product_disallowed_exceeded() -> Error {
    Error::ValidationError("询价商品行不能超过 200 行".into())
}

pub(crate) const INQUIRY_RESULT_MISSING: &str = "询价接受结果缺少费用快照";
pub(crate) fn inquiry_scope_out_of_range() -> Error {
    Error::Internal("询价反馈轮次超出范围".into())
}

pub(crate) fn inquiry_task_changed() -> Error {
    Error::ConflictError("询价任务责任或版本已变化，请刷新".into())
}

pub(crate) fn inquiry_task_mismatch() -> Error {
    Error::ConflictError("询价任务与当前询价需求或责任范围不一致，请刷新后重试".into())
}

pub(crate) fn inquiry_task_missing() -> Error {
    Error::ConflictError("询价任务缺少当前责任人".into())
}

pub(crate) fn inquiry_task_not_found_or_inaccessible() -> Error {
    Error::NotFound("当前询价任务不存在或无权操作".into())
}

pub(crate) fn key_chars_count_invalid() -> Error {
    Error::ValidationError("操作号不能为空且不得超过 256 字符".into())
}

pub(crate) fn procurement_configuration_not_found() -> Error {
    Error::ValidationError("采购责任配置中的人员不存在或已停用，请维护配置后重新提交".into())
}

pub(crate) fn procurement_inquiry_blocked() -> Error {
    Error::BusinessLogicError("目标采购已负责本询价其他任务，请保持一人一组责任行".into())
}

pub(crate) fn procurement_inquiry_disallowed() -> Error {
    Error::ValidationError("采购询价任务不能使用其他资源权限".into())
}

pub(crate) const PROCUREMENT_INQUIRY_INVALID: &str = "请从采购询价页面办理此操作";
pub(crate) fn query_exceeded() -> Error {
    Error::BusinessLogicError("关联销售超过单次查询限制".into())
}

pub(crate) fn record_inquiry_conflict() -> Error {
    Error::ConflictError("原办理记录不属于当前询价，请核对所选询价单".into())
}

pub(crate) fn record_inquiry_unavailable() -> Error {
    Error::ConflictError("无法确认原办理记录与本次询价操作相符，请先核对询价进度".into())
}

pub(crate) fn renew_work_inquiry_task_changed() -> Error {
    Error::ConflictError("询价需求或任务已变化，请从采购询价列表刷新后重试".into())
}

pub(crate) const REPLAY_RECEIPT_RECORD_INQUIRY_CONFLICT: &str = "原办理记录不属于当前询价，请核对所选询价单";
pub(crate) fn request_requirement_version_inquiry_conflict() -> Error {
    Error::ConflictError("报价表对应的需求或反馈轮次已变化，请重新生成报价表".into())
}

pub(crate) fn require_customer_customer_not_found() -> Error {
    Error::NotFound("客户主体不存在".into())
}

pub(crate) fn sales_inquiry_customer_not_found() -> Error {
    Error::BusinessLogicError("客户主体修订不存在".into())
}

pub(crate) const SALES_INQUIRY_INVALID: &str = "请从销售询价页面办理此操作";
pub(crate) fn sales_inquiry_resource_invalid() -> Error {
    Error::ValidationError("销售询价访问器收到其他资源权限".into())
}

pub(crate) fn sales_order_not_found() -> Error {
    Error::NotFound("关联销售单不存在".into())
}

pub(crate) fn sku_product_not_found() -> Error {
    Error::ValidationError("商品不存在或当前不可选用，SKU 版本或单位已失效".into())
}
