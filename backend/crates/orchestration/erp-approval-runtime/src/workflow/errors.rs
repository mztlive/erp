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

pub(super) mod task_facts {
    pub(crate) fn exact_task_missing() -> erp_identity::Error {
        erp_identity::Error::NotFound("精确任务不存在".into())
    }

    pub(crate) fn task_source_missing() -> erp_identity::Error {
        erp_identity::Error::NotFound("任务真实业务来源缺失".into())
    }

    pub(crate) fn task_source_relation_unregistered() -> erp_identity::Error {
        erp_identity::Error::ValidationError("任务类型未登记真实业务关系".into())
    }

    pub(crate) fn approval_task_execution_reference_missing() -> erp_identity::Error {
        erp_identity::Error::ValidationError("审批任务缺少实际执行引用".into())
    }

    pub(crate) fn approval_task_execution_missing() -> erp_identity::Error {
        erp_identity::Error::NotFound("审批任务实际执行不存在".into())
    }

    pub(crate) fn task_source_facts_missing(resource: &str) -> erp_identity::Error {
        erp_identity::Error::ValidationError(format!("任务真实来源缺少事实绑定：{resource}"))
    }

    pub(crate) fn order_task_source_missing() -> erp_identity::Error {
        erp_identity::Error::NotFound("订单任务缺少权威业务来源".into())
    }

    pub(crate) fn task_subject_permission_mismatch() -> erp_identity::Error {
        erp_identity::Error::ValidationError("任务类型或真实业务来源与本次权限不符".into())
    }
}

pub(crate) mod work_item_responsibility {
    pub(crate) fn replacement_task_missing() -> erp_workflow::Error {
        erp_workflow::Error::NotFound("替代任务不存在".into())
    }

    pub(crate) fn replacement_task_ineligible() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError(
            "替代任务必须在关闭事务中仍是同一 W29 对象类别的开放正式任务".into(),
        )
    }

    pub(crate) fn unsupported_controlled_close() -> erp_workflow::Error {
        erp_workflow::Error::BusinessLogicError("只有 W29 登记的异常对象允许受控关闭".into())
    }

    pub(crate) fn integration_error_task_missing() -> erp_workflow::Error {
        erp_workflow::Error::NotFound("集成异常任务不存在".into())
    }

    pub(crate) fn integration_error_task_category_changed() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError("任务类型与集成异常分类不一致，请刷新".into())
    }

    pub(crate) fn reconciliation_difference_missing() -> erp_workflow::Error {
        erp_workflow::Error::NotFound("对账差异不存在".into())
    }

    pub(crate) fn reconciliation_difference_closed() -> erp_workflow::Error {
        erp_workflow::Error::ConflictError("对账差异已经关闭或形成正式结论".into())
    }

    pub(crate) fn handler_organization_missing() -> erp_workflow::Error {
        erp_workflow::Error::ValidationError("处理人缺少有效内部组织".into())
    }
}
