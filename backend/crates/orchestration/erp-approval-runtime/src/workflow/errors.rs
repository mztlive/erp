pub(super) mod purchase_responsibility {
    pub(crate) fn fulfillment_purchase_order_missing() -> erp_workflow::Error {
        erp_workflow::Error::BusinessLogicError("履约任务引用的采购单不存在".into())
    }

    pub(crate) fn purchase_responsibility_ineligible() -> erp_workflow::Error {
        erp_workflow::Error::BusinessLogicError("已完成或已作废采购单不能变更责任人".into())
    }

    pub(crate) fn purchase_responsibility_mismatch() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError(
            "采购单责任人与当前履约任务责任不一致，请刷新责任事实后重试".into(),
        )
    }

    pub(crate) fn open_purchase_fulfillment_tasks_changed() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError("采购单开放履约任务已变化，请刷新后重试".into())
    }
}

pub(super) fn approval_business_object_missing() -> erp_workflow::Error {
    erp_workflow::Error::NotFound("审批当前业务对象不存在".into())
}
