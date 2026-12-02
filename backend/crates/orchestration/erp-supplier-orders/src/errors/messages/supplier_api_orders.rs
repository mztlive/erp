use crate::Error;

pub(crate) fn acceptance_missing() -> Error {
    Error::BusinessLogicError("净验收分配缺少原验收单".into())
}

pub(crate) fn acceptance_quantity_blocked() -> Error {
    Error::BusinessLogicError("原验收已冲正但反向数量依据不完整，请核对原记录".into())
}

pub(crate) fn acceptance_shipment_blocked() -> Error {
    Error::BusinessLogicError("实际验收的发货单不属于原采购直发执行".into())
}

pub(crate) fn acceptance_shipment_disallowed() -> Error {
    Error::BusinessLogicError("实际验收分配不是原发货事实，不能通知收到商品".into())
}

pub(crate) fn acceptance_shipment_missing() -> Error {
    Error::BusinessLogicError("实际验收缺少原发货单".into())
}

pub(crate) fn acceptance_status_mismatch() -> Error {
    Error::BusinessLogicError("原验收状态、签收依据或销售行与实际交付不一致".into())
}

pub(crate) fn address_conflict() -> Error {
    Error::ConflictError("地址候选已失效或不属于当前订单，请重新选择".into())
}

pub(crate) fn address_incomplete() -> Error {
    Error::BusinessLogicError("地址准备尚未完成".into())
}

pub(crate) fn address_invalid() -> Error {
    Error::ValidationError("地址候选无效，请重新选择".into())
}

pub(crate) fn address_quantity_invalid() -> Error {
    Error::ValidationError("地址数量超限".into())
}

pub(crate) fn address_save_unavailable() -> Error {
    Error::Internal("地址候选无法保存".into())
}

pub(crate) fn allocations_for_procurement_quantity_missing() -> Error {
    Error::BusinessLogicError("采购数量缺失".into())
}

pub(crate) fn amount_invalid() -> Error {
    Error::ValidationError("子单金额汇总超限".into())
}

pub(crate) fn amount_scope_out_of_range() -> Error {
    Error::ValidationError("自动下单金额超出支持范围，请核对采购数量和单价".into())
}

pub(crate) fn api_connection_missing() -> Error {
    Error::BusinessLogicError("API 供给缺少连接".into())
}

pub(crate) fn api_draft_conflict() -> Error {
    Error::ConflictError("原 API 草稿已被其他操作退役，请核对执行关系后重试".into())
}

pub(crate) fn api_draft_disallowed() -> Error {
    Error::ConflictError("原 API 直发草稿已有履约或来源不符，不能随采购变更退役".into())
}

pub(crate) fn api_draft_missing() -> Error {
    Error::ConflictError("原 API 执行缺少自动直发草稿，请核对原执行".into())
}

pub(crate) fn api_missing() -> Error {
    Error::BusinessLogicError("API直发缺少冻结销售行".into())
}

pub(crate) fn api_procurement_missing() -> Error {
    Error::BusinessLogicError("API直发缺少采购销售分配".into())
}

pub(crate) fn apply_cancellation_tree_blocked() -> Error {
    Error::BusinessLogicError("原取消订单当前子单尚未完整核实".into())
}

pub(crate) fn apply_cancellation_tree_scope_blocked() -> Error {
    Error::BusinessLogicError("原取消范围未核实".into())
}

pub(crate) fn approved_goods_procurement_quantity_missing() -> Error {
    Error::BusinessLogicError("采购批准数量缺失".into())
}

pub(crate) fn confirm_cancelled_replacement_supplier_not_found() -> Error {
    Error::ConflictError("原供应商订单取消观察不存在，请核对".into())
}

pub(crate) fn connection_owner_mismatch() -> Error {
    Error::ConflictError("原取消连接归属已变化".into())
}

pub(crate) fn connection_supplier_conflict() -> Error {
    Error::ConflictError("取消连接不属于原供应商".into())
}

pub(crate) const CONTEXT_FEE_INVALID: &str = "配送上下文或费用无效";
pub(crate) fn current_base_version_conflict() -> Error {
    Error::ConflictError("原执行或实收依据已变化，请查询原结果后核验".into())
}

pub(crate) fn current_receipt_request_blocked() -> Error {
    Error::BusinessLogicError("原目标已经拆分或不是当前物流子单，请先核实原关系".into())
}

pub(crate) fn current_receipt_request_supplier_blocked() -> Error {
    Error::BusinessLogicError("原供应商物流子单尚未核实，请先查询原订单后再试".into())
}

pub(crate) fn decode_supplier_blocked() -> Error {
    Error::BusinessLogicError("当前供应商订单还未取得配送选项，请重新查询可用配送方式".into())
}

pub(crate) fn delivery_address_context_missing() -> Error {
    Error::BusinessLogicError("配送地址上下文缺失".into())
}

pub(crate) fn enqueue_purchase_procurement_not_found() -> Error {
    Error::NotFound("采购冻结供给不存在".into())
}

pub(crate) fn ensure_acceptance_lineage_acceptance_missing() -> Error {
    Error::BusinessLogicError("净验收分配缺少原验收行".into())
}

pub(crate) fn execution_action_hashes_get_conflict() -> Error {
    Error::ConflictError("原操作的订单资料已变化，请核对原供应商订单状态，不要重复提交".into())
}

pub(crate) const EXECUTION_BUDGET_BLOCKED: &str = "执行组尚未冻结批准预算";
pub(crate) fn freight_out_of_range() -> Error {
    Error::BusinessLogicError("配送运费超出本执行组已批准运费，请先完成采购费用审批".into())
}

pub(crate) fn freight_product_missing() -> Error {
    Error::BusinessLogicError("原执行组缺少可核实的批准运费和商品预算，已阻断确认".into())
}

pub(crate) fn fresh_base_version_conflict() -> Error {
    Error::ConflictError("执行资料已变化，请重新选择地址".into())
}

pub(crate) const INDEX_REQUEST_CHOICE_INDEX_INVALID: &str = "配送选项已失效，请刷新";
pub(crate) fn initial_items_not_found() -> Error {
    Error::NotFound("冻结供给不存在".into())
}

pub(crate) fn initial_items_procurement_blocked() -> Error {
    Error::BusinessLogicError("采购未冻结供给".into())
}

pub(crate) fn initial_items_procurement_missing() -> Error {
    Error::BusinessLogicError("采购成本缺失".into())
}

pub(crate) fn initial_items_procurement_not_found() -> Error {
    Error::NotFound("采购冻结行不存在".into())
}

pub(crate) fn load_receipt_evidence_supplier_disallowed() -> Error {
    Error::BusinessLogicError("原供应商真实物流子单尚未核实，不能通知收到".into())
}

pub(crate) fn next_confirmation_blocked() -> Error {
    Error::BusinessLogicError("当前没有已经核实且可首次确认的子单，请查询原结果".into())
}

pub(crate) fn next_confirmation_supplier_blocked() -> Error {
    Error::BusinessLogicError("当前供应商订单关系尚未核实".into())
}

pub(crate) const OBJECT_NOT_FOUND_OR_INACCESSIBLE: &str = "对象不存在或无权访问";
pub(crate) fn order_line_procurement_blocked() -> Error {
    Error::BusinessLogicError("采购行未冻结供给".into())
}

pub(crate) fn payable_amount_missing() -> Error {
    Error::BusinessLogicError("当前子单缺少可核实的应付金额，已阻断确认".into())
}

pub(crate) fn persist_cancel_intent_invalid() -> Error {
    Error::ValidationError("取消动作身份缺失".into())
}

pub(crate) fn persist_cancellation_not_found() -> Error {
    Error::NotFound("原取消动作不属于当前执行".into())
}

pub(crate) fn persistence_not_found() -> Error {
    Error::NotFound("原取消动作身份缺失".into())
}

pub(crate) fn procurement_address_failed() -> Error {
    Error::Internal("采购地址分组失败".into())
}

pub(crate) fn procurement_address_invalid() -> Error {
    Error::ValidationError("采购地址序号无效".into())
}

pub(crate) fn procurement_address_mismatch() -> Error {
    Error::BusinessLogicError("采购冻结地址数量合计与采购行不一致".into())
}

pub(crate) fn procurement_address_quantity_invalid() -> Error {
    Error::ValidationError("采购地址数量超限".into())
}

pub(crate) fn procurement_blocked() -> Error {
    Error::BusinessLogicError("原采购供给已停用，尚未发单".into())
}

pub(crate) fn procurement_connection_changed() -> Error {
    Error::BusinessLogicError("原采购供给连接已变化，尚未发单".into())
}

pub(crate) fn procurement_effective_revision_changed() -> Error {
    Error::BusinessLogicError("采购生效版本已变化，请先核对已有供应商订单；系统不会按新版本重复下单".into())
}

pub(crate) fn procurement_fee_missing() -> Error {
    Error::BusinessLogicError("采购批准费用缺少来源明细".into())
}

pub(crate) fn procurement_line_blocked() -> Error {
    Error::BusinessLogicError("采购执行无明细".into())
}

pub(crate) fn procurement_missing() -> Error {
    Error::BusinessLogicError("冻结采购选源缺失".into())
}

pub(crate) fn procurement_not_effective() -> Error {
    Error::BusinessLogicError("采购尚未生效".into())
}

pub(crate) fn procurement_not_found() -> Error {
    Error::NotFound("冻结采购行不存在".into())
}

pub(crate) fn procurement_quantity_disallowed() -> Error {
    Error::ValidationError("采购数量不能为负".into())
}

pub(crate) fn procurement_quantity_exceeded() -> Error {
    Error::BusinessLogicError("原采购的执行数量超过本次核验范围，请分批核对".into())
}

pub(crate) fn procurement_quantity_mismatch() -> Error {
    Error::BusinessLogicError("原采购行与直连下单数量不一致，暂无法分配入库收货，请核对采购及下单明细".into())
}

pub(crate) fn procurement_quantity_missing() -> Error {
    Error::BusinessLogicError("原采购行缺少批准数量".into())
}

pub(crate) fn procurement_receiving_blocked() -> Error {
    Error::BusinessLogicError("采购未冻结有效收货仓资料，请通过正式采购变更补齐交付安排".into())
}

pub(crate) fn procurement_receiving_missing() -> Error {
    Error::BusinessLogicError("原采购缺少明确收货仓库".into())
}

pub(crate) fn procurement_return_blocked() -> Error {
    Error::BusinessLogicError(
        "原采购已有实际退货，请先核对原退货与供应商子单，未用原入库或验收量推定全部收到".into(),
    )
}

pub(crate) fn procurement_source_missing() -> Error {
    Error::BusinessLogicError("发单行缺少正式采购来源".into())
}

pub(crate) fn procurement_supplier_disallowed() -> Error {
    Error::BusinessLogicError("当前采购不属于实物直发或实际入仓，不能通知供应商收货".into())
}

pub(crate) fn procurement_tax_rate_missing() -> Error {
    Error::BusinessLogicError("采购税率缺失".into())
}

pub(crate) fn procurement_unit_invalid() -> Error {
    Error::BusinessLogicError("采购基础单位无效，尚未发单".into())
}

pub(crate) fn product_fee_out_of_range() -> Error {
    Error::BusinessLogicError("商品及配送费用合计超出采购已批准金额，尚未发单".into())
}

pub(crate) fn product_freight_blocked() -> Error {
    Error::BusinessLogicError("当前子单商品、运费或附加费用尚未分别核实，已阻断确认".into())
}

pub(crate) fn purchase_line_supplier_blocked() -> Error {
    Error::BusinessLogicError("采购明细对应的供给与所选供应商不符，请核对采购单和供应商连接".into())
}

pub(crate) fn purchase_order_missing() -> Error {
    Error::BusinessLogicError("采购单价缺失".into())
}

pub(crate) fn purchase_order_shipping_address_blocked() -> Error {
    Error::BusinessLogicError("采购单尚未确认收货地址，请通过采购变更补齐交付安排".into())
}

pub(crate) fn purchase_order_update_conflict() -> Error {
    Error::ConflictError("采购单已更新，原订单操作已停止，请刷新采购单并核对供应商订单".into())
}

pub(crate) fn qualified_quantity_blocked() -> Error {
    Error::BusinessLogicError("实际入库行缺少原入库单".into())
}

pub(crate) fn quantities_procurement_blocked() -> Error {
    Error::BusinessLogicError("原采购行尚未全部合格入库，请继续办理实际收货；未按SKU分摊".into())
}

pub(crate) fn quantities_procurement_missing() -> Error {
    Error::BusinessLogicError("实际入库缺少原采购冻结行".into())
}

pub(crate) fn quantity_blocked() -> Error {
    Error::BusinessLogicError("实际收到数量汇总超限".into())
}

pub(crate) fn quantity_invalid() -> Error {
    Error::ValidationError("直发行数量超限".into())
}

pub(crate) fn quantity_missing() -> Error {
    Error::BusinessLogicError("原执行缺少交付数量关联，请核对原履约记录".into())
}

pub(crate) fn query_request_changed() -> Error {
    Error::ConflictError("执行已变化或没有待查询的原请求，请刷新后核对".into())
}

pub(crate) fn query_result_blocked() -> Error {
    Error::BusinessLogicError("原取消订单暂不可见，继续查询原结果".into())
}

pub(crate) const READ_REQUIRED: &str = "直连订单执行资料必须在授权快照内读取";
pub(crate) const RECEIPT_INVALID: &str = "配送补充资料无效";
pub(crate) fn receiving_disallowed() -> Error {
    Error::ConflictError("原收货通知已登记，不能重复发送".into())
}

pub(crate) fn receiving_maintenance_blocked() -> Error {
    Error::BusinessLogicError("收货仓未维护地区代码，请先完善仓库资料".into())
}

pub(crate) fn receiving_not_found() -> Error {
    Error::NotFound("原收货通知执行不存在".into())
}

pub(crate) fn receiving_procurement_blocked() -> Error {
    Error::BusinessLogicError("实际收货的采购修订或原执行关联已经变化，请核对原单".into())
}

pub(crate) fn receiving_procurement_missing() -> Error {
    Error::BusinessLogicError("实际收货缺少原采购或供应商归属不一致".into())
}

pub(crate) fn record_not_found() -> Error {
    Error::NotFound("原直连订单执行记录不存在，请刷新采购单后核对".into())
}

pub(crate) fn refresh_order_tree_query_result_blocked() -> Error {
    Error::BusinessLogicError("原订单当前暂不可见，继续查询原结果".into())
}

pub(crate) fn refresh_order_tree_supplier_blocked() -> Error {
    Error::BusinessLogicError("供应商当前有效子单尚未全部核实".into())
}

pub(crate) fn request_read_unreadable() -> Error {
    Error::Internal("接口请求快照无法读取".into())
}

pub(crate) fn request_save_unavailable() -> Error {
    Error::Internal("接口请求快照无法保存".into())
}

pub(crate) fn result_blocked() -> Error {
    Error::BusinessLogicError("原订单已有明确取消结果，请查询原结果".into())
}

pub(crate) fn result_supplier_mismatch() -> Error {
    Error::ConflictError("取消结果与原始供应商根单不一致".into())
}

pub(crate) const RETRY_INVALID: &str = "请提供已核验的城市、区县与百度经纬度坐标，核对后重试";
pub(crate) fn revision_mismatch() -> Error {
    Error::BusinessLogicError("执行行与已批准供给版本不一致".into())
}

pub(crate) fn revision_not_found() -> Error {
    Error::BusinessLogicError("已批准供给修订不存在或版本不一致".into())
}

pub(crate) fn save_unavailable() -> Error {
    Error::Internal("实际收到依据无法保存摘要".into())
}

pub(crate) fn scope_blocked() -> Error {
    Error::BusinessLogicError("原取消范围发生再次拆单，请先核实全部新子单；系统不会重复发送取消".into())
}

pub(crate) fn selection_address_invalid() -> Error {
    Error::ValidationError("请按省、市、区县及街道逐级选择地址".into())
}

pub(crate) fn selection_blocked() -> Error {
    Error::BusinessLogicError("未选择配送方案".into())
}

pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("请完整选择省、市、区县及街道".into())
}

pub(crate) const SELECTION_SHIPPING_ADDRESS_INVALID: &str =
    "每次请选择补充收货地址、坐标或确认配送方案，并提供有效版本与操作号";
pub(crate) const SETUP_INVALID: &str = "百度经度格式无效";
pub(crate) fn shipment_acceptance_exceeded() -> Error {
    Error::BusinessLogicError("原发货行净验收超过实际交付数量".into())
}

pub(crate) fn shipment_procurement_missing() -> Error {
    Error::BusinessLogicError("原实际发货缺少可核实的采购销售分配".into())
}

pub(crate) fn shipment_quantity_owner_mismatch() -> Error {
    Error::BusinessLogicError("实际发货与原执行行数量归属不唯一，请核对原交付分配；未按SKU分摊".into())
}

pub(crate) fn shipping_address_blocked() -> Error {
    Error::BusinessLogicError("冻结收货地址尚未建立，请等待系统准备".into())
}

pub(crate) fn sku_procurement_blocked() -> Error {
    Error::BusinessLogicError("公司采购SKU已停用，尚未发单".into())
}

pub(crate) fn sku_procurement_missing() -> Error {
    Error::BusinessLogicError("冻结采购SKU缺失".into())
}

pub(crate) fn source_procurement_missing() -> Error {
    Error::BusinessLogicError("来源采购缺少责任人".into())
}

pub(crate) fn source_procurement_not_found() -> Error {
    Error::NotFound("来源采购不存在".into())
}

pub(crate) const SOURCE_RECEIVING_INVALID: &str = "请补齐来源收货仓联系电话";
pub(crate) const SOURCE_RECEIVING_RESTRICTED: &str = "仅允许补齐来源收货仓缺失的有效联系电话";
pub(crate) fn step_code_unavailable() -> Error {
    Error::Internal("接口独立步骤载荷无法编码".into())
}

pub(crate) fn supplier_address_conflict() -> Error {
    Error::ConflictError("供应商地址已准备或执行已推进，请刷新后核对".into())
}

pub(crate) const SUPPLIER_ADDRESS_DISALLOWED: &str = "供应商地址已准备，不能直接更改坐标";
pub(crate) fn supplier_address_failed() -> Error {
    Error::BusinessLogicError("供应商地址候选关系或内容异常，请联系管理员核实".into())
}

pub(crate) fn supplier_address_invalid() -> Error {
    Error::ValidationError("供应商地址候选关系无效，请重新选择".into())
}

pub(crate) fn supplier_address_selection_invalid() -> Error {
    Error::ValidationError("当前供应商不使用四级地址选择".into())
}

pub(crate) fn supplier_amount_invalid() -> Error {
    Error::BusinessLogicError("供应商子单金额无效".into())
}

pub(crate) fn supplier_blocked() -> Error {
    Error::BusinessLogicError("供应商当前报价或起订量与批准条件不符，尚未发单".into())
}

pub(crate) fn supplier_create_mismatch() -> Error {
    Error::ConflictError("供应商当前根单与原创建单号不一致，已阻断确认".into())
}

pub(crate) fn supplier_disallowed() -> Error {
    Error::BusinessLogicError("原供应商子单关系仍待核实，不能通知全部收到".into())
}

pub(crate) fn supplier_fee_blocked() -> Error {
    Error::BusinessLogicError("供应商子单费用不守恒，已阻断确认".into())
}

pub(crate) fn supplier_fulfillment_already_cancelled() -> Error {
    Error::BusinessLogicError("供应商订单已取消，不再发送履约通知".into())
}

pub(crate) fn supplier_fulfillment_not_found() -> Error {
    Error::NotFound("原供应商履约订单不存在".into())
}

pub(crate) const SUPPLIER_HANDLE_NOT_FOUND: &str = "此订单未登记供应商自动处理记录，请从采购单核对下单方式";
pub(crate) fn supplier_handle_record_not_found() -> Error {
    Error::NotFound("此订单未登记供应商自动处理记录，请从采购单核对下单方式".into())
}

pub(crate) fn supplier_invalid() -> Error {
    Error::ValidationError("当前供应商不使用百度坐标，请按其收货地址要求补齐".into())
}

pub(crate) fn supplier_mismatch() -> Error {
    Error::BusinessLogicError("供应商订单身份不一致".into())
}

pub(crate) fn supplier_missing() -> Error {
    Error::BusinessLogicError("原供应商订单缺少已核实的取消证据，请先处理原单".into())
}

pub(crate) fn supplier_not_found() -> Error {
    Error::NotFound("原供应商订单不存在".into())
}

pub(crate) fn supplier_order_no_blocked() -> Error {
    Error::BusinessLogicError("供应商订单号尚未确认".into())
}

pub(crate) fn supplier_order_no_mismatch() -> Error {
    Error::ConflictError("供应商订单号与原结果不一致".into())
}

pub(crate) fn supplier_procurement_blocked() -> Error {
    Error::BusinessLogicError("供应商当前采购报价未核实，尚未发单".into())
}

pub(crate) fn supplier_procurement_mismatch() -> Error {
    Error::ConflictError("供应商订单与原采购执行身份不一致".into())
}

pub(crate) fn supplier_product_out_of_range() -> Error {
    Error::BusinessLogicError("供应商子单商品金额或运费超出对应批准范围，已阻断确认".into())
}

pub(crate) fn supplier_quantity_blocked() -> Error {
    Error::BusinessLogicError("供应商当前不可供或数量不足，尚未发单".into())
}

pub(crate) fn supplier_query_blocked() -> Error {
    Error::BusinessLogicError("原供应商订单取消尚未查询并应用，请稍后核对".into())
}

pub(crate) fn supplier_result_blocked() -> Error {
    Error::BusinessLogicError("供应商未返回完整可供核验结果".into())
}

pub(crate) fn supplier_shipping_address_blocked() -> Error {
    Error::BusinessLogicError("供应商不接受所选收货地址，请重新选择".into())
}

pub(crate) fn supplier_specification_blocked() -> Error {
    Error::BusinessLogicError("供应商当前未返回原订货规格，尚未发单".into())
}

pub(crate) fn supplier_specification_mismatch() -> Error {
    Error::BusinessLogicError("供应商规格单位与采购已确认映射不一致，尚未发单".into())
}

pub(crate) fn supplier_status_changed() -> Error {
    Error::ConflictError("供应商订单状态已变化，请刷新并确认仍可取消后再操作".into())
}

pub(crate) fn supplier_unsupported() -> Error {
    Error::BusinessLogicError("当前供应商对接方式不支持自动取消原订单，请联系供应商处理".into())
}

pub(crate) fn supplier_update_conflict() -> Error {
    Error::ConflictError("供应商订单的准备资料已更新，请刷新并核对收货和配送资料".into())
}

pub(crate) const TRY_FROM_INVALID: &str = "百度纬度格式无效";
pub(crate) fn validate_leaf_budget_supplier_blocked() -> Error {
    Error::BusinessLogicError("供应商当前有效子单尚未核实".into())
}

pub(crate) fn warehouse_recipient_receiving_not_found() -> Error {
    Error::NotFound("收货仓冻结修订不存在".into())
}

pub(crate) fn warehouse_supplier_owner_mismatch() -> Error {
    Error::BusinessLogicError("原入库仍有拒收、待检或仓库归属未核实，不能通知供应商全部收到".into())
}

// 供应商执行详情对外提示。
pub(crate) const EXECUTION_OUTCOME_PENDING_CHECK: &str =
    "原执行结果待核实，请查询原结果；系统不会重复发送原请求";
pub(crate) const SUPPLIER_FREIGHT_NEEDS_REVIEW: &str = "供应商运费需要核对，请由有权限的采购经办人处理";
pub(crate) const SUPPLIER_BALANCE_NEEDS_REVIEW: &str = "供应商账户余额需要核对，请联系财务处理";
pub(crate) const PAYMENT_AUTHORIZATION_NEEDS_REVIEW: &str = "付款批准或执行授权需要核对，请联系财务处理";
pub(crate) const PRICE_OR_QUOTE_NEEDS_REVIEW: &str = "采购金额或报价需要核对，请由有权限的采购经办人处理";
pub(crate) const RECIPIENT_INFORMATION_NEEDS_REVIEW: &str = "请按供应商要求补齐并核对收货资料";
pub(crate) const DIRECT_CONNECTION_NOT_READY: &str = "供应商直连配置尚未就绪，请联系管理员处理";
pub(crate) const PURCHASING_OWNER_REVIEW_REQUIRED: &str = "当前执行需要经办人核对，请联系采购负责人处理";
