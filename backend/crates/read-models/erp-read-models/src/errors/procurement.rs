use super::Error;

pub(crate) const PURCHASE_APPROVAL_DEFINITION_MISSING: &str =
    "找不到采购单所用的审批流程，请联系管理员核对流程设置";

impl Error {
    pub(crate) fn allocation_task_scope_missing() -> Self {
        Self::ConflictError("供给分配任务缺少冻结责任范围".into())
    }

    pub(crate) fn applied_quantity_overflow() -> Self {
        Self::BusinessLogicError("累计数量超出范围".into())
    }

    pub(crate) fn approval_purchase_submission_missing() -> Self {
        Self::ConflictError("本次审批对应的采购提交不存在".into())
    }

    pub(crate) fn automatic_purchase_execution_not_visible() -> Self {
        Self::Forbidden("自动下单记录不属于这张采购单的当前版本或供应商，请从采购单详情重新打开".into())
    }

    pub(crate) fn automatic_purchase_fulfillment_not_found() -> Self {
        Self::NotFound("找不到本次自动下单生成的履约单，请联系采购经办人核对原下单结果，勿重复下单".into())
    }

    pub(crate) fn delivery_source_revision_missing() -> Self {
        Self::BusinessLogicError("来源销售单缺少当前版本".into())
    }

    pub(crate) fn fulfillment_purchase_facts_mismatch() -> Self {
        Self::BusinessLogicError("履约数量或交付方式与采购单不一致，请核对收货和发货记录".into())
    }

    pub(crate) fn funds_execution_supplier_mismatch() -> Self {
        Self::Forbidden("资金执行与原采购供应商不一致".into())
    }

    pub(crate) fn funds_record_scope_mismatch() -> Self {
        Self::Forbidden("资金记录与采购、付款主体或供应商归属不一致".into())
    }

    pub(crate) fn posted_purchase_return_source_line_missing() -> Self {
        Self::NotFound("已过账采购退货缺少原采购版本行".into())
    }

    pub(crate) fn posted_receipt_without_purchase_line() -> Self {
        Self::BusinessLogicError("已过账收货存在未定位的采购版本行，请核对原记录".into())
    }

    pub(crate) fn purchase_assignment_rule_query_expired() -> Self {
        Self::ValidationError("本次采购责任规则查询已失效，请从第一页重新查询".into())
    }

    pub(crate) fn purchase_assignment_rule_scope_unavailable() -> Self {
        Self::ValidationError("暂时无法确认可查看的采购责任规则，请从第一页重新查询".into())
    }

    pub(crate) fn purchase_assignment_rules_unavailable() -> Self {
        Self::ValidationError("暂时无法查看采购责任规则，请刷新列表；如仍有问题，请联系管理员".into())
    }

    pub(crate) fn purchase_change_command_result_unavailable() -> Self {
        Self::ValidationError(
            "暂时无法从此处查看采购变更结果，请打开采购变更单核对当前状态，勿重复操作".into(),
        )
    }

    pub(crate) fn purchase_change_not_visible() -> Self {
        Self::NotFound("采购变更单不存在或无权查看".into())
    }

    pub(crate) fn purchase_change_query_limit() -> Self {
        Self::ValidationError("采购变更查询超过上限，请收窄原采购单条件".into())
    }

    pub(crate) fn purchase_current_revision_not_found() -> Self {
        Self::NotFound("采购当前版本缺失".into())
    }

    pub(crate) fn purchase_delivery_unavailable() -> Self {
        Self::ValidationError("暂时无法查看采购交付安排，请从采购单详情重新打开".into())
    }

    pub(crate) fn purchase_detail_actor_required() -> Self {
        Self::Unauthenticated("采购详情必须提供当前身份".into())
    }

    pub(crate) fn purchase_detail_sales_revision_missing() -> Self {
        Self::BusinessLogicError("销售单缺少当前生效版本".into())
    }

    pub(crate) fn purchase_effective_revision_missing_refresh() -> Self {
        Self::ConflictError("采购生效版本不存在，请刷新后重试".into())
    }

    pub(crate) fn purchase_impact_sales_revision_missing() -> Self {
        Self::BusinessLogicError("销售单缺少当前版本，无法预判采购影响".into())
    }

    pub(crate) fn purchase_item_price_missing() -> Self {
        Self::BusinessLogicError("采购商品缺少单价".into())
    }

    pub(crate) fn purchase_item_tax_rate_missing() -> Self {
        Self::BusinessLogicError("采购商品缺少税率".into())
    }

    pub(crate) fn purchase_order_not_effective_for_change() -> Self {
        Self::BusinessLogicError("采购单尚未生效，不能改单".into())
    }

    pub(crate) fn purchase_order_query_limit() -> Self {
        Self::ValidationError("采购单查询超过上限，请收窄供应商或负责人条件".into())
    }

    pub(crate) fn purchase_pagination_invalid() -> Self {
        Self::ValidationError("页码须大于零，搜索内容不能超过 100 字".into())
    }

    pub(crate) fn purchase_payment_arrangement_owners_ambiguous() -> Self {
        Self::ConflictError("采购付款安排责任重复，请联系管理员".into())
    }

    pub(crate) fn purchase_platform_connection_not_found() -> Self {
        Self::NotFound("未找到该采购单对应的平台连接，请刷新后重试".into())
    }

    pub(crate) fn purchase_related_sales_not_found() -> Self {
        Self::NotFound("采购来源销售单不存在".into())
    }

    pub(crate) fn purchase_related_sales_order_missing() -> Self {
        Self::Internal("采购单关联的销售单不存在".into())
    }

    pub(crate) fn purchase_remaining_quantity_overflow() -> Self {
        Self::BusinessLogicError("采购剩余数量超出范围".into())
    }

    pub(crate) fn purchase_remaining_sales_revision_missing() -> Self {
        Self::BusinessLogicError("销售单缺少当前版本，无法计算采购剩余量".into())
    }

    pub(crate) fn purchase_return_line_ambiguous() -> Self {
        Self::BusinessLogicError("采购退货数量无法唯一归属当前采购拆分明细".into())
    }

    pub(crate) fn purchase_return_quantity_overflow() -> Self {
        Self::BusinessLogicError("采购退货累计数量超出范围".into())
    }

    pub(crate) fn purchase_revision_changed() -> Self {
        Self::ConflictError("采购版本已变化，请刷新后查看资金进度".into())
    }

    pub(crate) fn purchase_sales_line_mismatch() -> Self {
        Self::BusinessLogicError("采购关联销售明细缺失或不一致，请联系经办人核对".into())
    }

    pub(crate) fn purchase_sales_material_not_downloadable() -> Self {
        Self::NotFound("采购关联销售材料不存在或无权下载".into())
    }

    pub(crate) fn purchase_sales_revision_not_found() -> Self {
        Self::NotFound("采购关联销售版本不存在".into())
    }

    pub(crate) fn purchase_sales_revision_snapshot_mismatch() -> Self {
        Self::ConflictError("采购关联的销售资料与审批提交时不一致，请核对原销售单和提交资料".into())
    }

    pub(crate) fn purchase_source_revision_ambiguous() -> Self {
        Self::BusinessLogicError("采购明细关联多个销售版本，请联系经办人核对".into())
    }

    pub(crate) fn purchase_source_revision_owner_mismatch() -> Self {
        Self::BusinessLogicError("采购关联销售版本不属于来源销售单".into())
    }

    pub(crate) fn purchase_submission_approval_mismatch() -> Self {
        Self::ConflictError("采购提交与本次审批资料不一致".into())
    }

    pub(crate) fn purchase_submission_frozen_source_line_mismatch() -> Self {
        Self::ConflictError("采购提交与冻结销售来源行不匹配".into())
    }

    pub(crate) fn rating_approval_purchase_submission_missing() -> Self {
        Self::ConflictError("本次审批对应的采购提交不存在，无法核对供应商评估".into())
    }

    pub(crate) fn rating_approval_source_mismatch() -> Self {
        Self::ConflictError("供应商评估来源与本次采购审批不一致".into())
    }

    pub(crate) fn rating_purchase_submission_mismatch() -> Self {
        Self::ConflictError("供应商评估与采购提交不一致".into())
    }

    pub(crate) fn sales_coverage_changed() -> Self {
        Self::ConflictError("销售覆盖资料已变化，请重新加载".into())
    }

    pub(crate) fn sales_order_not_effective_for_purchase() -> Self {
        Self::NotFound("销售单未生效，不能作为采购创建依据".into())
    }

    pub(crate) fn sales_order_not_eligible_for_fee_purchase() -> Self {
        Self::NotFound("销售单不存在或不在费用采购可选范围内".into())
    }

    pub(crate) fn shipped_quantity_overflow() -> Self {
        Self::BusinessLogicError("累计发货数量超出范围".into())
    }

    pub(crate) fn source_purchase_order_not_found() -> Self {
        Self::NotFound("来源采购单不存在".into())
    }
}

pub(crate) fn purchase_creation_task_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("采购创建任务不提供该事实维度".into())
}

pub(crate) fn purchase_creation_task_source_relation_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("采购创建任务没有来源授权关系".into())
}
