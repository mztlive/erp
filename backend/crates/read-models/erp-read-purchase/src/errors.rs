use crate::Error;

pub(crate) const PURCHASE_APPROVAL_DEFINITION_MISSING: &str =
    "找不到采购单所用的审批流程，请联系管理员核对流程设置";

pub(crate) fn allocation_task_scope_missing() -> Error {
    Error::ConflictError("供给分配任务缺少冻结责任范围".into())
}

pub(crate) fn applied_quantity_overflow() -> Error {
    Error::BusinessLogicError("累计数量超出范围".into())
}

pub(crate) fn automatic_purchase_execution_not_visible() -> Error {
    Error::Forbidden("自动下单记录不属于这张采购单的当前版本或供应商，请从采购单详情重新打开".into())
}

pub(crate) fn automatic_purchase_fulfillment_not_found() -> Error {
    Error::NotFound("找不到本次自动下单生成的履约单，请联系采购经办人核对原下单结果，勿重复下单".into())
}

pub(crate) fn delivery_source_revision_missing() -> Error {
    Error::BusinessLogicError("来源销售单缺少当前版本".into())
}

pub(crate) fn fulfillment_purchase_facts_mismatch() -> Error {
    Error::BusinessLogicError("履约数量或交付方式与采购单不一致，请核对收货和发货记录".into())
}

pub(crate) fn funds_execution_supplier_mismatch() -> Error {
    Error::Forbidden("资金执行与原采购供应商不一致".into())
}

pub(crate) fn funds_record_scope_mismatch() -> Error {
    Error::Forbidden("资金记录与采购、付款主体或供应商归属不一致".into())
}

pub(crate) fn payment_purchase_revision_mismatch() -> Error {
    Error::ConflictError("付款申请采购版本与来源单不匹配".into())
}

pub(crate) fn payment_purchase_subject_mismatch() -> Error {
    Error::ConflictError("付款申请采购主体与精确销售来源不一致".into())
}

pub(crate) fn payment_request_source_paused() -> Error {
    Error::ConflictError(
        "来源销售已减少本采购的商品数量或移除商品，请先让采购经办人处理采购变更，再提交付款申请".into(),
    )
}

pub(crate) fn payment_source_sales_order_missing() -> Error {
    Error::ConflictError("付款申请来源销售单不存在".into())
}

pub(crate) fn payment_source_sales_revision_missing() -> Error {
    Error::ConflictError("付款申请来源销售版本不存在".into())
}

pub(crate) fn posted_receipt_without_purchase_line() -> Error {
    Error::BusinessLogicError("已过账收货存在未定位的采购版本行，请核对原记录".into())
}

pub(crate) fn purchase_assignment_rule_query_expired() -> Error {
    Error::ValidationError("本次采购责任规则查询已失效，请从第一页重新查询".into())
}

pub(crate) fn purchase_assignment_rule_scope_unavailable() -> Error {
    Error::ValidationError("暂时无法确认可查看的采购责任规则，请从第一页重新查询".into())
}

pub(crate) fn purchase_assignment_rules_unavailable() -> Error {
    Error::ValidationError("暂时无法查看采购责任规则，请刷新列表；如仍有问题，请联系管理员".into())
}

pub(crate) fn purchase_change_command_result_unavailable() -> Error {
    Error::ValidationError("暂时无法从此处查看采购变更结果，请打开采购变更单核对当前状态，勿重复操作".into())
}

pub(crate) fn purchase_change_not_visible() -> Error {
    Error::NotFound("采购变更单不存在或无权查看".into())
}

pub(crate) fn purchase_change_query_limit() -> Error {
    Error::ValidationError("采购变更查询超过上限，请收窄原采购单条件".into())
}

pub(crate) fn purchase_current_revision_not_found() -> Error {
    Error::NotFound("采购当前版本缺失".into())
}

pub(crate) fn purchase_delivery_unavailable() -> Error {
    Error::ValidationError("暂时无法查看采购交付安排，请从采购单详情重新打开".into())
}

pub(crate) fn purchase_detail_actor_required() -> Error {
    Error::Unauthenticated("采购详情必须提供当前身份".into())
}

pub(crate) fn purchase_effective_revision_missing_refresh() -> Error {
    Error::ConflictError("采购生效版本不存在，请刷新后重试".into())
}

pub(crate) fn purchase_item_price_missing() -> Error {
    Error::BusinessLogicError("采购商品缺少单价".into())
}

pub(crate) fn purchase_item_tax_rate_missing() -> Error {
    Error::BusinessLogicError("采购商品缺少税率".into())
}

pub(crate) fn purchase_order_not_effective_for_change() -> Error {
    Error::BusinessLogicError("采购单尚未生效，不能改单".into())
}

pub(crate) fn purchase_order_query_limit() -> Error {
    Error::ValidationError("采购单查询超过上限，请收窄供应商或负责人条件".into())
}

pub(crate) fn purchase_payment_arrangement_owners_ambiguous() -> Error {
    Error::ConflictError("采购付款安排责任重复，请联系管理员".into())
}

pub(crate) fn purchase_platform_connection_not_found() -> Error {
    Error::NotFound("未找到该采购单对应的平台连接，请刷新后重试".into())
}

pub(crate) fn purchase_related_sales_not_found() -> Error {
    Error::NotFound("采购来源销售单不存在".into())
}

pub(crate) fn purchase_related_sales_order_missing() -> Error {
    Error::Internal("采购单关联的销售单不存在".into())
}

pub(crate) fn purchase_remaining_quantity_overflow() -> Error {
    Error::BusinessLogicError("采购剩余数量超出范围".into())
}

pub(crate) fn purchase_remaining_sales_revision_missing() -> Error {
    Error::BusinessLogicError("销售单缺少当前版本，无法计算采购剩余量".into())
}

pub(crate) fn purchase_revision_changed() -> Error {
    Error::ConflictError("采购版本已变化，请刷新后查看资金进度".into())
}

pub(crate) fn purchase_sales_line_mismatch() -> Error {
    Error::BusinessLogicError("采购关联销售明细缺失或不一致，请联系经办人核对".into())
}

pub(crate) fn purchase_sales_material_not_downloadable() -> Error {
    Error::NotFound("采购关联销售材料不存在或无权下载".into())
}

pub(crate) fn purchase_sales_revision_not_found() -> Error {
    Error::NotFound("采购关联销售版本不存在".into())
}

pub(crate) fn purchase_source_revision_ambiguous() -> Error {
    Error::BusinessLogicError("采购明细关联多个销售版本，请联系经办人核对".into())
}

pub(crate) fn purchase_source_revision_owner_mismatch() -> Error {
    Error::BusinessLogicError("采购关联销售版本不属于来源销售单".into())
}

pub(crate) fn sales_coverage_changed() -> Error {
    Error::ConflictError("销售覆盖资料已变化，请重新加载".into())
}

pub(crate) fn sales_order_not_effective_for_purchase() -> Error {
    Error::NotFound("销售单未生效，不能作为采购创建依据".into())
}

pub(crate) fn shipped_quantity_overflow() -> Error {
    Error::BusinessLogicError("累计发货数量超出范围".into())
}

pub(crate) fn source_purchase_order_not_found() -> Error {
    Error::NotFound("来源采购单不存在".into())
}
