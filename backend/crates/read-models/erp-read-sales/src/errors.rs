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

pub(crate) fn inquiry_template_product_selection_invalid() -> Error {
    Error::ValidationError("请选择 1 至 1000 个不重复的商品".into())
}

pub(crate) fn inquiry_template_products_unavailable(count: usize, details: &str) -> Error {
    Error::ValidationError(format!(
        "有 {count} 个商品无法生成询价模板，本次未下载：{details}{}",
        if count > 5 { "；仅显示前 5 项，请处理后重试" } else { "" }
    ))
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
