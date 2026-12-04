use crate::Error;

pub(crate) fn acceptance_cannot_reverse_completed_reship(return_no: &str) -> Error {
    Error::ConflictError(format!("该验收单已支撑补发/重做售后单「{}」结案，不能冲正验收", return_no))
}

pub(crate) fn customer_refund_not_visible() -> Error {
    Error::NotFound("客户退款单不存在或无权查看".into())
}

pub(crate) fn purchase_return_not_visible() -> Error {
    Error::NotFound("采购退货单不存在或无权查看".into())
}

pub(crate) fn purchase_return_query_limit() -> Error {
    Error::ValidationError("采购退货查询超过上限，请收窄原采购单条件".into())
}

pub(crate) fn purchase_return_result_source_mismatch() -> Error {
    Error::ValidationError("采购退货命令结果与原采购来源不一致".into())
}

pub(crate) fn purchase_return_scope_or_document_changed() -> Error {
    Error::data_scope_changed("数据范围或采购退货单已变化，请刷新")
}

pub(crate) fn purchase_return_total_overflow() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("采购退货总数超限")
}

pub(crate) fn return_command_result_unavailable() -> Error {
    Error::ValidationError(
        "暂时无法查看本次退款、退货或冲正结果，请打开原单据核对当前状态，勿重复操作".into(),
    )
}

pub(crate) fn return_page_number_limit() -> Error {
    Error::ValidationError("页码超出上限".into())
}

pub(crate) fn return_source_purchase_order_not_found() -> Error {
    Error::NotFound("售后单关联的原采购单不存在，请核对采购来源后再提交".into())
}

pub(crate) fn sales_return_batch_receipt_mismatch() -> Error {
    Error::Internal("售后批量建单回执与分单记录不一致".into())
}

pub(crate) fn sales_return_not_visible() -> Error {
    Error::NotFound("销售退货处理单不存在或无权查看".into())
}
