use super::Error;

impl Error {
    pub(crate) fn acceptance_command_result_expired() -> Self {
        Self::ValidationError("本次验收结果查询已失效，请刷新销售单后核对验收进度，勿重复提交".into())
    }

    pub(crate) fn acceptance_command_result_unavailable() -> Self {
        Self::ValidationError("暂时无法查看本次验收结果，请在销售单中核对验收进度，勿重复提交".into())
    }

    pub(crate) fn acceptance_page_offset_limit() -> Self {
        Self::ValidationError("验收分页偏移超过上限".into())
    }

    pub(crate) fn acceptance_sales_order_mismatch() -> Self {
        Self::ConflictError("验收结果与当前销售单不一致，请在原销售单中核对验收记录".into())
    }

    pub(crate) fn acceptance_source_record_missing() -> Self {
        Self::BusinessLogicError("可验收履约批次缺少来源记录".into())
    }

    pub(crate) fn acceptance_total_limit() -> Self {
        Self::ValidationError("验收总数超过上限".into())
    }

    pub(crate) fn customer_acceptance_not_visible() -> Self {
        Self::NotFound("客户验收单不存在或无权查看".into())
    }

    pub(crate) fn net_fulfillment_quantity_overflow() -> Self {
        Self::ValidationError("净履约数量计算溢出".into())
    }

    pub(crate) fn purchase_source_unconfirmed(fact_id: &str, reason: &str) -> Self {
        Self::BusinessLogicError(format!("履约批次 {fact_id} 的采购来源无法确认：{reason}"))
    }

    pub(crate) fn return_quantity_overflow() -> Self {
        Self::ValidationError("退货数量汇总溢出".into())
    }

    pub(crate) fn sales_effective_revision_not_found() -> Self {
        Self::NotFound("销售生效版本不存在".into())
    }

    pub(crate) fn sales_fulfillment_quantity_overflow() -> Self {
        Self::BusinessLogicError("销售单累计履约数量超出范围".into())
    }

    pub(crate) fn sales_order_has_no_effective_revision() -> Self {
        Self::NotFound("销售单没有生效版本".into())
    }

    pub(crate) fn source_purchase_order_missing(id: &impl std::fmt::Display) -> Self {
        Self::BusinessLogicError(format!("来源采购单 {id} 不存在，请核对原履约记录"))
    }

    pub(crate) fn direct_shipment_purchase_missing(fact_id: &str) -> Self {
        Self::purchase_source_unconfirmed(fact_id, "直发单缺少原采购单")
    }

    pub(crate) fn warehouse_shipment_reservation_missing(fact_id: &str) -> Self {
        Self::purchase_source_unconfirmed(fact_id, "仓发行缺少有效库存预占")
    }

    pub(crate) fn purchase_receipt_source_missing(fact_id: &str) -> Self {
        Self::purchase_source_unconfirmed(fact_id, "采购入库预占缺少采购分配及来源入库行")
    }

    pub(crate) fn direct_shipment_purchase_allocation_mismatch(fact_id: &str) -> Self {
        Self::purchase_source_unconfirmed(fact_id, "直发单与采购分配的原采购单不一致或采购分配无效")
    }

    pub(crate) fn reservation_purchase_allocation_untraceable(fact_id: &str) -> Self {
        Self::purchase_source_unconfirmed(fact_id, "库存预占的采购分配无法追溯原采购单")
    }

    pub(crate) fn reservation_receipt_line_untraceable(fact_id: &str) -> Self {
        Self::purchase_source_unconfirmed(fact_id, "库存预占的入库行无法追溯原采购单")
    }
}

pub(crate) fn fulfillment_queue_authorization_missing() -> persistence_core::Error {
    persistence_core::Error::UnsupportedDeployment("履约队列缺少任务授权")
}

pub(crate) fn fulfillment_queue_authorization_model_mismatch() -> persistence_core::Error {
    persistence_core::Error::UnsupportedDeployment("履约队列任务授权模型不匹配")
}

pub(crate) fn fulfillment_queue_offset_overflow() -> persistence_core::Error {
    persistence_core::Error::EntityMetadataOutOfRange("fulfillment_queue_offset")
}
