use super::Error;

impl Error {
    pub(crate) fn contract_attachment_not_visible() -> Self {
        Self::NotFound("合同附件不存在或无权查看".into())
    }

    pub(crate) fn contract_attachment_unavailable() -> Self {
        Self::ValidationError("暂时无法查看合同附件，请从合同详情重新打开附件".into())
    }

    pub(crate) fn customer_receipt_not_found() -> Self {
        Self::NotFound("客户回款单不存在".into())
    }

    pub(crate) fn customer_refund_not_found() -> Self {
        Self::NotFound("客户退款单不存在".into())
    }

    pub(crate) fn data_scope_changed(detail: &str) -> Self {
        Self::ConflictError(format!("DATA_SCOPE_CHANGED：{detail}"))
    }

    pub(crate) fn date_format_invalid() -> Self {
        Self::ValidationError("请选择有效日期，或按「2026-01-31」的格式填写".into())
    }

    pub(crate) fn end_date_invalid() -> Self {
        Self::ValidationError("结束日期无效".into())
    }

    pub(crate) fn historical_candidate_limit() -> Self {
        Self::ValidationError("历史候选超过 10000 项，请缩小期间或指定客户".into())
    }

    pub(crate) fn integration_detail_authorization_model_mismatch() -> Self {
        Self::ValidationError("集成详情授权模型与仓储不匹配".into())
    }

    pub(crate) fn integration_error_tasks_ambiguous() -> Self {
        Self::ConflictError("这条异常关联了多个处理待办，请联系管理员核对负责的待办".into())
    }

    pub(crate) fn integration_object_not_visible() -> Self {
        Self::NotFound("集成对象不存在或无权查看".into())
    }

    pub(crate) fn matching_sales_order_limit() -> Self {
        Self::ValidationError("匹配销售单超过 10000 单，请缩小期间或指定客户".into())
    }

    pub(crate) fn net_effective_quantity_overflow() -> Self {
        Self::ValidationError("净有效数量计算溢出".into())
    }

    pub(crate) fn organization_required_for_descendants() -> Self {
        Self::ValidationError("包含下级时必须提供组织筛选".into())
    }

    pub(crate) fn payment_reversal_not_found() -> Self {
        Self::NotFound("付款冲正单不存在".into())
    }

    pub(crate) fn purchase_change_not_found() -> Self {
        Self::NotFound("采购变更单不存在".into())
    }

    pub(crate) fn purchase_order_not_found() -> Self {
        Self::NotFound("采购单不存在".into())
    }

    pub(crate) fn purchase_order_not_visible() -> Self {
        Self::NotFound("采购单不存在或无权查看".into())
    }

    pub(crate) fn purchase_order_payment_request_limit() -> Self {
        Self::ValidationError("本采购单付款申请过多，请联系管理员核对".into())
    }

    pub(crate) fn purchase_return_not_found() -> Self {
        Self::NotFound("采购退货单不存在".into())
    }

    pub(crate) fn receipt_reversal_not_found() -> Self {
        Self::NotFound("回款冲正单不存在".into())
    }

    pub(crate) fn reconciliation_difference_tasks_ambiguous() -> Self {
        Self::ConflictError("这条对账差异关联了多个处理待办，请联系管理员核对负责的待办".into())
    }

    pub(crate) fn sales_order_not_found() -> Self {
        Self::NotFound("销售单不存在".into())
    }

    pub(crate) fn sales_order_not_visible() -> Self {
        Self::NotFound("销售单不存在或无权查看".into())
    }

    pub(crate) fn source_sales_line_price_missing() -> Self {
        Self::ConflictError("来源销售版本明细缺少成交价".into())
    }

    pub(crate) fn source_sales_order_not_found() -> Self {
        Self::NotFound("来源销售单不存在".into())
    }

    pub(crate) fn source_sales_revision_missing() -> Self {
        Self::ConflictError("来源销售版本不存在".into())
    }

    pub(crate) fn supplier_refund_not_found() -> Self {
        Self::NotFound("供应商退款单不存在".into())
    }

    pub(crate) fn report_text_filter_too_long() -> Self {
        Self::ValidationError("筛选文本过长".into())
    }

    pub(crate) fn report_date_range_invalid() -> Self {
        Self::ValidationError("结束日期不得早于开始日期，且查询期间最多 367 天，请重新选择日期".into())
    }

    pub(crate) fn data_scope_requires_refresh() -> Self {
        Self::data_scope_changed("数据范围已变化，请从第一页刷新")
    }

    pub(crate) fn data_scope_or_document_changed() -> Self {
        Self::data_scope_changed("数据范围或业务单据已变化，请刷新")
    }
}
