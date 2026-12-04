use crate::Error;

pub(crate) fn acceptance_not_found() -> Error {
    Error::NotFound("验收单不存在".into())
}

pub(crate) fn acceptance_record_conflict() -> Error {
    Error::ConflictError("原验收冲正记录与验收单或销售单不符，请核对原单".into())
}

pub(crate) const ACCEPTANCE_RECORD_FAILED: &str = "验收成功事件未记录";
pub(crate) fn acceptance_record_sales_order_conflict() -> Error {
    Error::ConflictError("原验收记录与当前销售单不符，请核对所验收的订单".into())
}

pub(crate) fn acceptance_result_conflict() -> Error {
    Error::ConflictError("原验收结果与验收待办不符，请核对待办中的验收记录".into())
}

pub(crate) fn acceptance_sales_order_invalid() -> Error {
    Error::ValidationError("验收单未关联销售单，请先核对所验收的订单".into())
}

pub(crate) fn acceptance_work_item_unavailable() -> Error {
    Error::ConflictError("无法确认原验收登记对应的待办，请先核对验收记录".into())
}

pub(crate) fn address_conflict() -> Error {
    Error::ConflictError("请刷新后使用地址包裹登记".into())
}

pub(crate) fn address_missing() -> Error {
    Error::ConflictError("原包裹缺少可信地址，请先核对原发货记录".into())
}

pub(crate) fn address_shipment_invalid() -> Error {
    Error::ValidationError("请按地址和包裹填写发货信息，不要同时填写整单物流信息".into())
}

pub(crate) fn allocation_id_line_purchase_line_sales_allocation_id_conflict() -> Error {
    Error::ConflictError("销售交付安排缺失".into())
}

pub(crate) fn append_destinations_failed() -> Error {
    Error::Internal("收件资料无法规范化".into())
}

pub(crate) fn approval_disallowed() -> Error {
    Error::Internal("电子交付不得注册审批适配器".into())
}

pub(crate) fn binding_required() -> Error {
    Error::Internal("电子交付必须是 NO_APPROVAL，不得绑定流程".into())
}

pub(crate) fn close_sales_order_blocked() -> Error {
    Error::BusinessLogicError("仅可补充未关闭的生效销售单收货安排".into())
}

pub(crate) fn collect_destinations_product_changed() -> Error {
    Error::ConflictError("销售商品已变更，请核对发货明细".into())
}

pub(crate) fn create_approval_required() -> Error {
    Error::Internal("电子交付创建必须跳过审批绑定".into())
}

pub(crate) fn customer_acceptance_approval_disallowed() -> Error {
    Error::Internal("客户验收注册行不得预置审批绑定".into())
}

pub(crate) fn customer_acceptance_binding_required_disallowed() -> Error {
    Error::Internal("客户验收必须是 NO_APPROVAL，不得绑定流程".into())
}

pub(crate) fn customer_acceptance_changed() -> Error {
    Error::ConflictError("客户验收任务已变化，请刷新后重试".into())
}

pub(crate) fn customer_acceptance_create_binding_decision_customer_acceptance_mismatch() -> Error {
    Error::Internal("客户验收政策类型不匹配".into())
}

pub(crate) fn customer_acceptance_disallowed() -> Error {
    Error::Internal("客户验收不得注册审批适配器".into())
}

pub(crate) fn customer_acceptance_failed() -> Error {
    Error::ValidationError("客户验收结果核验状态异常，请刷新页面后重试".into())
}

pub(crate) fn customer_acceptance_invalid() -> Error {
    Error::BusinessLogicError("销售责任人账号无效或缺少客户验收完整操作权限，请先调整角色或责任配置".into())
}

pub(crate) fn customer_acceptance_mismatch() -> Error {
    Error::BusinessLogicError(
        "客户验收任务责任与销售单当前负责销售不一致，请先完成销售责任交接后再重试".into(),
    )
}

pub(crate) fn customer_acceptance_not_found() -> Error {
    Error::NotFound("客户验收单不存在".into())
}

pub(crate) fn customer_acceptance_required() -> Error {
    Error::Internal("客户验收创建必须跳过审批绑定".into())
}

pub(crate) fn customer_acceptance_restricted() -> Error {
    Error::Internal("客户验收创建只能注册 CustomerAcceptance 单据".into())
}

pub(crate) fn customer_acceptance_task_changed() -> Error {
    Error::ConflictError("客户验收任务版本已变化，请刷新后重试".into())
}

pub(crate) fn customer_acceptance_write_disallowed() -> Error {
    Error::Internal("客户验收为 NO_APPROVAL，不得写入审批绑定".into())
}

pub(crate) fn draft_revision_changed() -> Error {
    Error::ConflictError("电子交付草稿版本已变化，请刷新后重试".into())
}

pub(crate) fn ensure_customer_acceptance_owner_eligible_blocked() -> Error {
    Error::BusinessLogicError("销售责任人账号无效，请先调整角色或责任配置".into())
}

pub(crate) fn fee_disallowed() -> Error {
    Error::BusinessLogicError("物流费用行不能入库".into())
}

pub(crate) fn fulfillment_handle_blocked() -> Error {
    Error::BusinessLogicError("当前履约单存在多个待处理的执行任务，请联系管理员处理后重试".into())
}

pub(crate) fn fulfillment_handle_missing() -> Error {
    Error::BusinessLogicError("当前履约单缺少待处理的执行任务，请联系管理员补齐责任后重试".into())
}

pub(crate) fn fulfillment_handle_task_blocked() -> Error {
    Error::BusinessLogicError("当前履约单据存在多个待处理的执行任务，请联系管理员处理后重试".into())
}

pub(crate) fn fulfillment_object_failed() -> Error {
    Error::Internal("履约对象未登记完整执行权限，请联系管理员修复后重试".into())
}

pub(crate) fn fulfillment_permission_invalid() -> Error {
    Error::BusinessLogicError("履约责任人账号无效或缺少完成当前操作所需权限，请先调整角色或责任配置".into())
}

pub(crate) fn fulfillment_procurement_not_found() -> Error {
    Error::NotFound("履约成本的采购版本明细不存在".into())
}

pub(crate) fn fulfillment_source_not_found() -> Error {
    Error::BusinessLogicError("履约来源采购单不存在，无法形成责任任务".into())
}

pub(crate) fn fulfillment_task_missing() -> Error {
    Error::Internal("履约任务缺少固定办理入口".into())
}

pub(crate) fn fulfillment_task_object_mismatch() -> Error {
    Error::BusinessLogicError("履约任务责任身份与业务对象不一致，请联系管理员修复后重试".into())
}

pub(crate) fn fulfillment_warehouse_not_found() -> Error {
    Error::BusinessLogicError("履约仓库不存在，请重新选择".into())
}

pub(crate) const IMAGE_NOT_FOUND: &str = "现场图片凭证不存在";
pub(crate) fn line_generate_not_found() -> Error {
    Error::BusinessLogicError("销售明细不存在，无法生成仓发草稿".into())
}

pub(crate) fn line_not_found() -> Error {
    Error::ValidationError("包裹关联的销售明细不存在".into())
}

pub(crate) fn line_procurement_missing() -> Error {
    Error::ValidationError("直发包裹明细缺少采购销售分配".into())
}

pub(crate) fn line_shipment_invalid() -> Error {
    Error::ValidationError("包裹关联明细不在本次发货中".into())
}

pub(crate) fn no_approval_document_type_failed() -> Error {
    Error::Internal("电子交付政策类型不匹配".into())
}

pub(crate) fn original_procurement_not_found() -> Error {
    Error::ConflictError("采购销售分配不存在".into())
}

pub(crate) const PDF_RECEIPT_INVALID: &str = "请上传签收单凭证（图片或 PDF）";
pub(crate) fn post_fulfillment_procurement_not_found() -> Error {
    Error::NotFound("履约成本的采购销售分配不存在".into())
}

pub(crate) fn procurement_effective_revision_not_found() -> Error {
    Error::NotFound("采购生效版本不存在".into())
}

pub(crate) fn procurement_line_missing() -> Error {
    Error::BusinessLogicError("采购销售分配缺少销售明细归属".into())
}

pub(crate) fn procurement_not_found() -> Error {
    Error::BusinessLogicError("采购销售分配不存在".into())
}

pub(crate) fn procurement_product_not_found() -> Error {
    Error::ConflictError("采购商品明细不存在".into())
}

pub(crate) fn procurement_purchase_order_mismatch() -> Error {
    Error::BusinessLogicError("采购入库仓与采购单目标仓不一致，请修正后重试".into())
}

pub(crate) fn procurement_receiving_approval_disallowed() -> Error {
    Error::Internal("采购收货注册行不得预置审批绑定".into())
}

pub(crate) fn procurement_receiving_binding_required_disallowed() -> Error {
    Error::Internal("采购收货必须是 NO_APPROVAL，不得绑定流程".into())
}

pub(crate) fn procurement_receiving_disallowed() -> Error {
    Error::Internal("采购收货不得注册审批适配器".into())
}

pub(crate) fn procurement_receiving_invalid() -> Error {
    Error::ValidationError("采购收货未填写入库仓库，请补全后再提交".into())
}

pub(crate) fn procurement_receiving_mismatch() -> Error {
    Error::Internal("采购收货政策类型不匹配".into())
}

pub(crate) fn procurement_receiving_required() -> Error {
    Error::Internal("采购收货创建必须跳过审批绑定".into())
}

pub(crate) fn procurement_receiving_restricted() -> Error {
    Error::Internal("采购收货创建只能注册 PurchaseReceipt 单据".into())
}

pub(crate) fn procurement_receiving_write_disallowed() -> Error {
    Error::Internal("采购收货为 NO_APPROVAL，不得写入审批绑定".into())
}

pub(crate) fn procurement_source_not_found() -> Error {
    Error::BusinessLogicError("采购入库单来源采购单不存在，无法形成责任任务".into())
}

pub(crate) fn product_changed() -> Error {
    Error::ConflictError("销售商品已变化".into())
}

pub(crate) fn product_task_invalid() -> Error {
    Error::ValidationError("商品不属于当前任务".into())
}

pub(crate) fn purchase_line_not_found() -> Error {
    Error::BusinessLogicError("采购明细不存在".into())
}

pub(crate) fn purchase_line_quantity_missing() -> Error {
    Error::BusinessLogicError("采购明细缺少数量".into())
}

pub(crate) fn purchase_order_effective_revision_missing() -> Error {
    Error::ConflictError("采购单缺少生效版本，请核对来源".into())
}

pub(crate) fn purchase_order_effective_revision_unavailable() -> Error {
    Error::BusinessLogicError("采购单没有生效版本，无法履约".into())
}

pub(crate) fn purchase_order_source_not_found() -> Error {
    Error::BusinessLogicError("采购单来源销售单不存在，无法形成责任任务".into())
}

pub(crate) fn quantity_limit_out_of_range() -> Error {
    Error::BusinessLogicError("累计数量超出精度上限".into())
}

pub(crate) fn reason_too_long() -> Error {
    Error::ValidationError("修改原因过长".into())
}

pub(crate) const RECEIPT_ACTOR_ID_ACTOR_FORBIDDEN: &str = "当前账号不能复用其他账号的操作号";
pub(crate) fn receipt_not_found() -> Error {
    Error::NotFound("签收单凭证不存在，请重新上传".into())
}

pub(crate) fn receiving_changed() -> Error {
    Error::ConflictError("收货安排已变化，请从销售单核对后更新安排".into())
}

pub(crate) fn receiving_missing() -> Error {
    Error::ValidationError("缺少可核对的收货分配，请先补充来源交付安排".into())
}

pub(crate) fn receiving_read_unreadable() -> Error {
    Error::Internal("收货安排无法读取".into())
}

pub(crate) const RECEIVING_REASON_NORMALIZE_REQUIRED_TEXT: &str = "修改已有收货安排请填写原因";
pub(crate) fn receiving_save_unavailable() -> Error {
    Error::Internal("收货安排无法保存".into())
}

pub(crate) fn receiving_shipment_changed() -> Error {
    Error::ConflictError("收货安排或发货进度已变化，请刷新后重试".into())
}

pub(crate) fn receiving_source_failed() -> Error {
    Error::Internal("收货来源未载入".into())
}

pub(crate) fn record_address_missing() -> Error {
    Error::ConflictError("历史已发记录缺少地址分配，请先核对收货安排".into())
}

pub(crate) fn sales_order_changed() -> Error {
    Error::ConflictError("销售单已变化，请刷新后重新核对履约记录".into())
}

pub(crate) fn sales_order_customer_blocked() -> Error {
    Error::BusinessLogicError("卡券销售单不形成客户验收登记任务".into())
}

pub(crate) fn sales_order_customer_not_found() -> Error {
    Error::NotFound("销售单不存在，无法形成客户验收责任".into())
}

pub(crate) fn sales_order_effective_revision_missing() -> Error {
    Error::ConflictError("销售单缺少生效版本".into())
}

pub(crate) fn sales_order_generate_changed() -> Error {
    Error::BusinessLogicError("该销售单已生成供应商直连订单，收货地址需按供应商订单变更流程核对".into())
}

pub(crate) fn sales_order_handle_blocked() -> Error {
    Error::BusinessLogicError("当前销售单存在多个待处理的客户验收任务，请联系管理员处理后重试".into())
}

pub(crate) fn sales_order_not_effective() -> Error {
    Error::ConflictError("销售单尚未生效".into())
}

pub(crate) fn sales_order_not_found() -> Error {
    Error::NotFound("销售单不存在".into())
}

pub(crate) const SAVE_REASON_TOO_LONG: &str = "修改原因过长";
pub(crate) fn service_fulfillment_binding_required_disallowed() -> Error {
    Error::Internal("服务履约必须是 NO_APPROVAL，不得绑定流程".into())
}

pub(crate) fn service_fulfillment_disallowed() -> Error {
    Error::Internal("服务履约不得注册审批适配器".into())
}

pub(crate) fn service_fulfillment_mismatch() -> Error {
    Error::Internal("服务履约政策类型不匹配".into())
}

pub(crate) fn service_fulfillment_required() -> Error {
    Error::Internal("服务履约创建必须跳过审批绑定".into())
}

pub(crate) fn shipment_address_missing() -> Error {
    Error::ConflictError("历史发货缺少可核对的地址，请先核对原发货记录".into())
}

pub(crate) fn shipment_address_unavailable() -> Error {
    Error::Internal("发货地址快照无法保存".into())
}

pub(crate) fn shipment_address_unreadable() -> Error {
    Error::Internal("发货地址快照无法读取".into())
}

pub(crate) fn shipment_approval_disallowed() -> Error {
    Error::Internal("发货不得注册审批适配器".into())
}

pub(crate) fn shipment_binding_required() -> Error {
    Error::Internal("发货必须是 NO_APPROVAL，不得绑定流程".into())
}

pub(crate) fn shipment_create_required() -> Error {
    Error::Internal("发货创建必须跳过审批绑定".into())
}

pub(crate) fn shipment_mismatch() -> Error {
    Error::Internal("发货政策类型不匹配".into())
}

pub(crate) fn shipment_missing() -> Error {
    Error::Internal("发货包裹缺失".into())
}

pub(crate) fn shipment_not_found() -> Error {
    Error::NotFound("发货单不存在".into())
}

pub(crate) fn shipment_supplier_disallowed() -> Error {
    Error::BusinessLogicError("已发货或供应商直连订单不能在此修改收货地址，请核对订单状态后再试".into())
}

pub(crate) fn shipment_task_changed() -> Error {
    Error::ConflictError("发货任务已变化".into())
}

pub(crate) fn shipment_task_not_found() -> Error {
    Error::NotFound("发货任务不存在".into())
}

pub(crate) fn shipment_warehouse_missing() -> Error {
    Error::BusinessLogicError("仓发单缺少发货仓库，无法形成责任任务".into())
}

pub(crate) fn shipment_warehouse_validation_missing_unavailable() -> Error {
    Error::BusinessLogicError("仓发单缺少发货仓库，无法校验责任任务".into())
}

pub(crate) fn shipping_address_shipment_invalid() -> Error {
    Error::ValidationError("请按收货地址登记包裹和本次发货数量后再确认".into())
}

pub(crate) fn source_changed() -> Error {
    Error::ConflictError("来源交付安排已变化，请核对原发货草稿后重新分配".into())
}

pub(crate) fn source_context_source_purchase_order_not_found() -> Error {
    Error::NotFound("来源采购单不存在".into())
}

pub(crate) const SOURCE_PURCHASE_ORDER_NOT_FOUND: &str = "来源采购单不存在";
pub(crate) fn source_sales_order_not_found() -> Error {
    Error::NotFound("来源销售单不存在".into())
}

pub(crate) fn submission_customer_required() -> Error {
    Error::ValidationError("提交客户验收时必须同时提供验收任务信息与当前版本，请刷新后重试".into())
}

pub(crate) fn supplier_purchase_order_missing() -> Error {
    Error::BusinessLogicError("供应商直发单缺少采购单，无法形成责任任务".into())
}

pub(crate) fn supplier_purchase_order_validation_missing_unavailable() -> Error {
    Error::BusinessLogicError("供应商直发单缺少采购单，无法校验责任任务".into())
}

pub(crate) fn supplier_warehouse_disallowed() -> Error {
    Error::BusinessLogicError("供应商观察不能替代仓库出库".into())
}

pub(crate) fn task_address_unavailable() -> Error {
    Error::ConflictError("其他任务地址无法核对".into())
}

pub(crate) fn task_plan_product_changed() -> Error {
    Error::ConflictError("销售商品已变化，请核对来源".into())
}

pub(crate) fn update_acceptance_required() -> Error {
    Error::ValidationError("更新已有验收草稿时必须同时提供草稿信息与当前版本，请刷新后重试".into())
}

pub(crate) fn acceptance_cannot_reverse_completed_reship(return_no: &str) -> Error {
    Error::ConflictError(format!("该验收单已支撑补发/重做售后单「{}」结案，不能冲正验收", return_no))
}
