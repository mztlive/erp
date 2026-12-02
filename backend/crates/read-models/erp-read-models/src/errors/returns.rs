use super::Error;

impl Error {
    pub(crate) fn acceptance_cannot_reverse_completed_reship(return_no: &str) -> Self {
        Self::ConflictError(format!("该验收单已支撑补发/重做售后单「{}」结案，不能冲正验收", return_no))
    }

    pub(crate) fn customer_refund_not_visible() -> Self {
        Self::NotFound("客户退款单不存在或无权查看".into())
    }

    pub(crate) fn purchase_return_not_visible() -> Self {
        Self::NotFound("采购退货单不存在或无权查看".into())
    }

    pub(crate) fn purchase_return_query_limit() -> Self {
        Self::ValidationError("采购退货查询超过上限，请收窄原采购单条件".into())
    }

    pub(crate) fn purchase_return_result_source_mismatch() -> Self {
        Self::ValidationError("采购退货命令结果与原采购来源不一致".into())
    }

    pub(crate) fn return_case_for_original_buyer_not_found() -> Self {
        Self::NotFound("找不到售后单，无法解析原采购负责人".into())
    }

    pub(crate) fn return_case_id_missing() -> Self {
        Self::ValidationError("缺少售后单 ID，无法解析原采购负责人".into())
    }

    pub(crate) fn return_command_result_unavailable() -> Self {
        Self::ValidationError(
            "暂时无法查看本次退款、退货或冲正结果，请打开原单据核对当前状态，勿重复操作".into(),
        )
    }

    pub(crate) fn return_page_number_limit() -> Self {
        Self::ValidationError("页码超出上限".into())
    }

    pub(crate) fn return_page_size_limit() -> Self {
        Self::ValidationError("分页大小超出上限".into())
    }

    pub(crate) fn return_procurement_source_unconfirmed() -> Self {
        Self::ConflictError("售后单尚未确认原采购来源，请完成采购溯源后再提交".into())
    }

    pub(crate) fn return_source_purchase_id_invalid() -> Self {
        Self::ValidationError("售后单关联的原采购单 ID 无效，请核对采购来源".into())
    }

    pub(crate) fn return_source_purchase_order_not_found() -> Self {
        Self::NotFound("售后单关联的原采购单不存在，请核对采购来源后再提交".into())
    }

    pub(crate) fn sales_return_batch_receipt_mismatch() -> Self {
        Self::Internal("售后批量建单回执与分单记录不一致".into())
    }

    pub(crate) fn sales_return_not_visible() -> Self {
        Self::NotFound("销售退货处理单不存在或无权查看".into())
    }

    pub(crate) fn purchase_return_scope_or_document_changed() -> Self {
        Self::data_scope_changed("数据范围或采购退货单已变化，请刷新")
    }
}

pub(crate) fn purchase_return_total_overflow() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("采购退货总数超限")
}
