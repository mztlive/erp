use crate::Error;

pub(crate) fn completed_inquiry_records_missing() -> Error {
    Error::NotFound("已处理询价的需求或反馈记录缺失，请联系管理员核对".into())
}

pub(crate) fn fee_feedback_round_invalid() -> Error {
    Error::ValidationError("费用反馈轮次无效".into())
}

pub(crate) fn inquiry_fee_attachment_not_readable() -> Error {
    Error::NotFound("询价费用附件不存在或无权读取".into())
}

pub(crate) fn inquiry_pagination_invalid() -> Error {
    Error::ValidationError("询价页码须为 1 至 500，搜索内容不能超过 100 字".into())
}

pub(crate) fn inquiry_scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：询价访问范围已变化，请从第一页刷新".into())
}

pub(crate) fn inquiry_task_not_accessible() -> Error {
    Error::NotFound("当前询价任务不存在或无权操作".into())
}

pub(crate) fn inquiry_task_scope_or_version_changed() -> Error {
    Error::ConflictError("询价任务责任或版本已变化，请刷新".into())
}

pub(crate) fn purchase_inquiry_task_permission_mismatch() -> Error {
    Error::ValidationError("采购询价任务不能使用其他资源权限".into())
}

pub(crate) fn sales_inquiry_access_permission_mismatch() -> Error {
    Error::ValidationError("销售询价访问器收到其他资源权限".into())
}

pub(crate) fn sales_proposal_not_visible() -> Error {
    Error::NotFound("销售方案不存在或无权查看".into())
}

pub(crate) fn selection_booklet_not_visible() -> Error {
    Error::NotFound("选品册不存在或无权查看".into())
}

pub(crate) fn document_business_org_disabled() -> Error {
    Error::BusinessLogicError("单据业务组织已停用，必须先完成交接".into())
}

pub(crate) fn document_business_org_missing() -> Error {
    Error::BusinessLogicError("单据业务组织缺失".into())
}

pub(crate) fn original_sales_owner_inactive() -> Error {
    Error::BusinessLogicError("首次生效的负责销售已失效".into())
}

pub(crate) fn sales_attribution_changed() -> Error {
    Error::ConflictError("销售归属事实已变化，请重新提交生效".into())
}

pub(crate) fn sales_effective_attribution_missing() -> Error {
    Error::BusinessLogicError("这张销售单缺少生效时的归属记录，请联系销售经办人核对".into())
}
