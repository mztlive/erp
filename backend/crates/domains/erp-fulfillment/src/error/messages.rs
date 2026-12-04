//! 按业务能力管理的错误文案。

pub(crate) mod address_arrangement {
    pub(crate) const ADD_DESTINATION_INVALID: &str = "收件资料无法规范化";
    pub(crate) const ADDRESS_ARRANGEMENT_NORMALIZE_REQUIRED_TEXT: &str = "请填写联系电话";
    pub(crate) const ADDRESS_INVALID: &str = "一次最多登记2000条地址分配";
    pub(crate) const ADDRESS_NORMALIZE_REQUIRED_TEXT: &str = "请填写详细地址";
    pub(crate) const ADDRESS_QUANTITY_REQUIRED: &str = "地址分配数量必须大于0";
    pub(crate) const ADDRESS_TOO_LONG: &str = "详细地址过长";
    pub(crate) const NORMALIZE_NORMALIZE_REQUIRED_TEXT: &str = "联系电话过长";
    pub(crate) const PRODUCT_DUPLICATE: &str = "商品重复";
    pub(crate) const PRODUCT_RECEIVING_OK_OR: &str = "商品不属于当前收货安排";
    pub(crate) const PRODUCT_SCOPE_CHANGED: &str = "商品范围已变化，请刷新后补充地址";
    pub(crate) const PRODUCT_UNAVAILABLE: &str = "已发商品无法核对";
    pub(crate) const RECEIVING_NORMALIZE_REQUIRED_TEXT: &str = "请填写收货人";
    pub(crate) const RECEIVING_PRODUCT_EXCEEDED: &str = "原收货安排超过当前商品数量，请核对来源";
    pub(crate) const RECEIVING_TOO_LONG: &str = "收货人过长";
    pub(crate) const SHIPMENT_TASK_DISALLOWED: &str =
        "已发货或其他任务已分配的地址数量不能减少，请只调整未发部分";
    pub(crate) const SHIPPING_ADDRESS_QUANTITY_EXCEEDED: &str = "收货地址分配数量超过商品数量";
}

pub(crate) mod command_receipt {
    use crate::Error;

    pub(crate) fn command_invalid() -> Error {
        Error::Internal("业务命令收据格式无效".into())
    }

    pub(crate) fn submission_conflict() -> Error {
        Error::ConflictError("同一操作号已用于不同提交，请重新发起操作".into())
    }
}

pub(crate) mod customer_acceptance_posting {
    pub(crate) const ACCEPTANCE_DISALLOWED: &str = "反向验收单不能再次冲正";
    pub(crate) const ACCEPTANCE_FAILED: &str = "原验收分配没有对应验收行";
    pub(crate) const ACCEPTANCE_FULFILLMENT_MISSING: &str = "验收行缺少履约分配";
    pub(crate) const ACCEPTANCE_UNAVAILABLE: &str = "原验收单没有可冲正的内容，无法冲正";
    pub(crate) const BATCH_ACCEPTANCE_DISALLOWED: &str = "该批次的已验收数量仍关联退货，不能冲正本次验收";
    pub(crate) const CUSTOMER_ACCEPTANCE_CONFLICT: &str = "客户验收草稿不属于当前销售单";
    pub(crate) const CUSTOMER_ACCEPTANCE_DRAFT_NOT_FOUND: &str = "客户验收草稿不存在";
    pub(crate) const CUSTOMER_ACCEPTANCE_INVALID: &str = "请同时提供客户验收任务与当前版本，请刷新后重试";
    pub(crate) const CUSTOMER_ACCEPTANCE_MISSING: &str = "新建客户验收缺少服务端单号";
    pub(crate) const CUSTOMER_ACCEPTANCE_NOT_FOUND: &str = "客户验收单不存在";
    pub(crate) const DRAFT_SUBMISSION_INVALID: &str = "请打开已有草稿并刷新后再提交";
    pub(crate) const LOAD_FULFILLMENT_FACT_INVALID: &str = "电子交付事实不存在";
    pub(crate) const SERVICE_FULFILLMENT_NOT_FOUND: &str = "服务履约事实不存在";
    pub(crate) const SHIPMENT_NOT_FOUND: &str = "发货事实不存在";

    pub(crate) const ACCEPTANCE_REQUEST_LINE_MISSING: &str = "登记请求缺少验收行";
}

pub(crate) mod delivery {
    use crate::Error;

    pub(crate) fn prepare_delivery_update_requires_draft() -> Error {
        Error::ConflictError("只有草稿状态的发货单可以修改包裹".into())
    }
}

pub(crate) mod delivery_posting {
    use crate::Error;

    pub(crate) fn prepare_delivery_posting_requires_draft() -> Error {
        Error::ConflictError("只有草稿状态的发货单可以过账".into())
    }

    pub(crate) fn shipment_revision_changed() -> Error {
        Error::ConflictError("发货单版本已变化，请刷新后重试".into())
    }

    pub(crate) fn shipment_unavailable() -> Error {
        Error::ValidationError("发货单没有行，无法过账".into())
    }
}

pub(crate) mod document_number {
    use crate::Error;

    pub(crate) fn shanghai_today_failed() -> Error {
        Error::Internal("无法形成 Asia/Shanghai 时区".into())
    }
}

pub(crate) mod electronic_delivery {
    use crate::Error;

    pub(crate) fn record_not_found() -> Error {
        Error::NotFound(ELECTRONIC_DELIVERY_NOT_FOUND.into())
    }

    pub(crate) const DELIVERY_FINGERPRINT_TOO_LONG: &str = "交付对象校验信息过长，请刷新后重试";

    pub(crate) const ELECTRONIC_DELIVERY_NOT_FOUND: &str = "电子交付记录不存在";

    pub(crate) const DELIVERY_FINGERPRINT_REQUIRED: &str = "缺少交付对象校验信息，请刷新后重试";
}

pub(crate) mod fulfillment {
    pub(crate) fn acceptance_page_offset_limit() -> erp_query_error::Error {
        erp_query_error::Error::ValidationError("验收分页偏移超过上限".into())
    }

    pub(crate) fn acceptance_total_limit() -> erp_query_error::Error {
        erp_query_error::Error::ValidationError("验收总数超过上限".into())
    }

    pub(crate) const ACCEPTANCE_DISALLOWED: &str = "反向验收不能引用自身";
    pub(crate) const ACCEPTANCE_FULFILLMENT_MISSING: &str = "验收行缺少履约分配";
    pub(crate) const ACCEPTANCE_MISSING: &str = "过账分配缺少验收行";
    pub(crate) const ACCEPTANCE_QUANTITY_MISMATCH: &str = "过账分配与验收行数量不一致";
    pub(crate) const ACCEPTANCE_QUANTITY_MUST_BE_POSITIVE: &str = "验收通过数量必须大于 0";
    pub(crate) const ACCEPTANCE_QUANTITY_OUT_OF_RANGE: &str = "净验收数量超出允许范围或精度，请核对验收明细";
    pub(crate) const ACCEPTANCE_QUANTITY_OVERFLOW: &str = "净验收数量汇总溢出";
    pub(crate) const ACCEPTANCE_QUANTITY_REQUIRED: &str = "验收行分配合计必须等于通过数量";
    pub(crate) const ACCEPTANCE_QUANTITY_SCOPE_OUT_OF_RANGE_PRECISION: &str =
        "剩余可验收数量超出允许范围或精度，请核对履约及验收明细";
    pub(crate) const ACCEPTANCE_QUANTITY_SERVICE_FULFILLMENT_INVALID: &str = "服务履约事实未成功确认";
    pub(crate) const ACCEPTANCE_REQUIRED: &str = "验收行数必须在1-200之间";
    pub(crate) const ACCEPTANCE_UNAVAILABLE: &str = "原验收单没有可冲正的分配，无法冲正";
    pub(crate) const ADDRESS_DISALLOWED: &str = "同一物流包裹不能重复登记或发往不同地址";
    pub(crate) const ADDRESS_PRODUCT_DISALLOWED: &str =
        "待补地址的商品本次不能发货，请补齐地址或将本次数量设为0";
    pub(crate) const ADDRESS_QUANTITY_OUT_OF_RANGE: &str = "地址数量超出范围";
    pub(crate) const ADDRESS_SHIPMENT_DUPLICATE: &str = "地址发货数量超额、为负或商品重复";
    pub(crate) const BUILD_PROCUREMENT_INVALID: &str = "采购入库单至少需要一行";
    pub(crate) const CUSTOMER_ACCEPTANCE_CHANGED: &str = "客户验收草稿已变化，请刷新后重试";
    pub(crate) const CUSTOMER_ACCEPTANCE_INVALID: &str = "客户验收单至少需要一行";
    pub(crate) const CUSTOMER_ACCEPTANCE_MISMATCH: &str = "客户验收行与验收单关联不一致";
    pub(crate) const CUSTOMER_ACCEPTANCE_REQUIRED: &str = "客户验收单号不能为空";
    pub(crate) const CUSTOMER_ACCEPTANCE_TOO_LONG: &str = "客户验收单号过长";
    pub(crate) const CUSTOMER_ACCEPTANCE_UNAVAILABLE: &str = "客户验收单没有行，无法过账";
    pub(crate) const DATA_ALLOCATION_ACTION_REVERSES_ALLOCATION_ID_INVALID: &str = "反向分配必须引用原分配";
    pub(crate) const DATA_EVIDENCE_ATTACHMENT_ID_INVALID: &str = "确认电子交付必须提供交付凭证";
    pub(crate) const ENSURE_CONFIRMABLE_REQUIRES_DRAFT: &str = "只有草稿状态的服务履约记录可以确认";
    pub(crate) const ENSURE_DRAFT_REQUIRES_DRAFT: &str = "只有草稿状态的客户验收单可以过账";
    pub(crate) const ENSURE_DRAFT_VERSION_REQUIRES_DRAFT: &str = "只有草稿状态的客户验收单可以登记";
    pub(crate) const ENSURE_EDITABLE_CUSTOMER_ACCEPTANCE_INVALID: &str = "已过账或已冲正的客户验收单不可编辑";
    pub(crate) const ENSURE_REVERSIBLE_REQUIRES_ELIGIBLE_STATE: &str = "只有已过账的客户验收单可以冲正";
    pub(crate) const FEE_DISALLOWED: &str = "物流费用行不能入库";
    pub(crate) const FROM_FACTS_ACCEPTANCE_QUANTITY_OVERFLOW: &str = "剩余可验收数量汇总溢出";
    pub(crate) const FULFILLMENT_ACCEPTANCE_DISALLOWED: &str = "履约事实的净验收数量不得为负";
    pub(crate) const FULFILLMENT_ACCEPTANCE_EXCEEDED: &str = "履约事实的净验收数量超过其净成功履约数量";
    pub(crate) const FULFILLMENT_ACCEPTANCE_FAILED: &str =
        "履约事实的可验收数量不足（部分数量已登记异常/退货或已验收）";
    pub(crate) const FULFILLMENT_ACCEPTANCE_INVALID: &str = "履约事实不属于本验收明细";
    pub(crate) const FULFILLMENT_ENSURE_CONFIRMABLE_REQUIRES_DRAFT: &str =
        "只有草稿状态的电子交付记录可以确认";
    pub(crate) const FULFILLMENT_ENSURE_DRAFT_VERSION_REQUIRES_DRAFT: &str =
        "只有草稿状态的采购入库单可以过账";
    pub(crate) const FULFILLMENT_QUANTITY_MUST_BE_POSITIVE: &str = "分配数量必须为正数";
    pub(crate) const FULFILLMENT_RECEIPT_REQUIRED: &str = "签收单凭证必须长期保留";
    pub(crate) const FULFILLMENT_RECORD_REQUIRED: &str = "履约记录号不能为空";
    pub(crate) const FULFILLMENT_RECORD_TOO_LONG: &str = "履约记录号过长";
    pub(crate) const FULFILLMENT_REQUIRED: &str = "履约事实引用不能为空";
    pub(crate) const FULFILLMENT_SUPPLIER_PROCUREMENT_REQUIRED: &str = "供应商直发必须引用采购到销售分配";
    pub(crate) const HANDLER_REQUIRED: &str = "仓储经办人不能为空";
    pub(crate) const HANDLER_TOO_LONG: &str = "仓储经办人过长";
    pub(crate) const IMAGE_FILE_REQUIRED: &str = "现场图片凭证必须按敏感文件保存";
    pub(crate) const IMAGE_INVALID: &str = "现场图片凭证已销毁";
    pub(crate) const IMAGE_REQUIRED: &str = "现场图片凭证必须长期保留";
    pub(crate) const IMAGE_UNSUPPORTED: &str = "现场凭证仅支持 JPG、PNG 或 WebP 图片";
    pub(crate) const LINE_BINDING_MISSING: &str = "电子交付缺少销售明细，无法构造绑定上下文";
    pub(crate) const LINE_INVALID: &str = "包裹明细关联最多允许5000条";
    pub(crate) const LINE_NO_OVERFLOW: &str = "入库行号溢出";
    pub(crate) const LINE_NO_START_REQUIRED: &str = "行号必须从 1 开始";
    pub(crate) const LINE_NOT_FOUND: &str = "包裹明细不存在";
    pub(crate) const LINE_REQUIRED: &str = "仓发必须消耗本销售明细的有效预占";
    pub(crate) const LINE_SALES_ORDER_INVALID: &str = "包裹关联的销售明细不属于本销售单";
    pub(crate) const LINE_SHIPMENT_INVALID: &str = "包裹关联的销售明细不属于本次发货";
    pub(crate) const LINE_SHIPMENT_OK_OR: &str = "包裹明细不属于本次发货";
    pub(crate) const LINE_TOO_LONG: &str = "销售明细标识过长";
    pub(crate) const NEW_INVALID: &str = "应用分配不得携带反向引用";
    pub(crate) const NEW_LINE_SHIPMENT_INVALID: &str = "发货行数超限";
    pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "完成说明不能为空";
    pub(crate) const NEW_RESHIP_PROCUREMENT_DISALLOWED: &str = "仓发补发行不得携带采购到销售分配";
    pub(crate) const NEW_RESHIP_SUPPLIER_INVENTORY_DISALLOWED: &str = "供应商直发补发行不得携带库存预占";
    pub(crate) const NORMALIZED_LINE_REQUIRED: &str = "销售明细不能为空";
    pub(crate) const OBJECT_MISSING: &str = "缺少交付对象信息，请核对后重新提交";
    pub(crate) const OBJECT_TOO_LONG: &str = "交付对象信息过长，请精简后重新提交";
    pub(crate) const ORDER_NO_PRODUCT_INVALID: &str = "请填写包裹物流公司、单号及商品数量";
    pub(crate) const ORDER_NO_REQUIRED: &str = "物流单号不能为空";
    pub(crate) const ORDER_NO_TOO_LONG: &str = "物流单号过长";
    pub(crate) const PACKAGE_ID_TRIM_INVALID: &str = "包裹标识为空、超长或重复";
    pub(crate) const PDF_RECEIPT_INVALID: &str = "请上传签收单凭证（图片或 PDF）";
    pub(crate) const PDF_RECEIPT_UNSUPPORTED: &str = "签收单凭证仅支持 PDF、JPG、PNG 或 WebP";
    pub(crate) const PROCUREMENT_DISALLOWED: &str = "仓发行不得携带采购到销售分配";
    pub(crate) const PROCUREMENT_EFFECTIVE_REVISION_INVALID: &str = "采购销售分配不属于当前生效版本";
    pub(crate) const PROCUREMENT_INVALID: &str = "已过账或已冲正的采购入库单不可编辑";
    pub(crate) const PROCUREMENT_LINE_MISMATCH: &str = "采购销售分配与销售明细不一致";
    pub(crate) const PROCUREMENT_MISMATCH: &str = "采购入库行与入库单关联不一致";
    pub(crate) const PROCUREMENT_ORDER_NO_REQUIRED: &str = "采购入库单号不能为空";
    pub(crate) const PROCUREMENT_ORDER_NO_TOO_LONG: &str = "采购入库单号过长";
    pub(crate) const PROCUREMENT_REVISION_CHANGED: &str = "采购入库单版本已变化，请刷新后重试";
    pub(crate) const PROCUREMENT_REVISION_MISMATCH: &str = "采购入库行与采购版本明细关联不一致";
    pub(crate) const PROCUREMENT_UNAVAILABLE: &str = "采购入库单没有行，无法过账";
    pub(crate) const PRODUCT_LINE_EXCEEDED: &str = "包裹物流或商品明细超过限制";
    pub(crate) const PRODUCT_LINE_INVALID: &str = "包裹商品关联明细最多5000项，请减少拆包";
    pub(crate) const PRODUCT_QUANTITY_DUPLICATE: &str = "包裹商品重复或数量不为正";
    pub(crate) const PRODUCT_QUANTITY_REQUIRED: &str = "包裹商品数量合计必须等于该地址本次发货数量";
    pub(crate) const PRODUCT_SHIPPING_ADDRESS_OK_OR: &str = "包裹商品不属于该收货地址本次发货";
    pub(crate) const PURCHASE_LINE_QUANTITY_MUST_BE_POSITIVE: &str = "采购明细数量必须为正数";
    pub(crate) const PURCHASE_ORDER_FULFILLMENT_UNAVAILABLE: &str = "采购单不在可履约状态，无法过账";
    pub(crate) const PURCHASE_ORDER_MISSING: &str = "该采购单的先款条件缺少冻结门槛，请先通过采购变更补齐";
    pub(crate) const PURCHASE_ORDER_PAYMENT_AMOUNT_INVALID: &str =
        "该采购单为先款后货，有效付款未达金额门槛，请先完成付款";
    pub(crate) const PURCHASE_ORDER_PAYMENT_INVALID: &str =
        "该采购单为先款后货，有效付款未达比例门槛，请先完成付款";
    pub(crate) const QUANTITY_ADDRESS_EXCEEDED: &str = "包裹数量超过该地址本次发货数量";
    pub(crate) const QUANTITY_DISALLOWED: &str = "入库行数量不得为负";
    pub(crate) const QUANTITY_DISALLOWED_EXCEEDED: &str = "合格与不合格数量合计不得超过到货数量";
    pub(crate) const QUANTITY_MUST_BE_POSITIVE: &str = "交付数量必须为正数";
    pub(crate) const QUANTITY_PROCUREMENT_OWNER_MISMATCH: &str = "部分直发数量或采购销售归属无效";
    pub(crate) const QUANTITY_PROCUREMENT_REQUIRED: &str = "交付数量必须与采购销售分配数量一致";
    pub(crate) const QUANTITY_SCOPE_OUT_OF_RANGE: &str = "包裹数量超出范围";
    pub(crate) const RECEIPT_FILE_MISMATCH: &str = "签收单凭证扩展名与文件类型不一致";
    pub(crate) const RECEIPT_FILE_REQUIRED: &str = "签收单凭证必须按敏感文件保存";
    pub(crate) const RECEIPT_REQUIRED: &str = "签收单凭证不能为空且大小不能超过 5 兆字节";
    pub(crate) const RECEIPT_UNAVAILABLE: &str = "签收单凭证不可用，请重新上传";
    pub(crate) const RECEIVING_PROCUREMENT_EXCEEDED: &str =
        "累计有效收货超过当前有效采购数量，超收必须走明确审批和采购变更";
    pub(crate) const RECORD_DISALLOWED: &str = "冲正记录不能再次冲正";
    pub(crate) const RECORD_INVALID: &str = "已确认或已冲正的电子交付记录不可覆盖";
    pub(crate) const RECORD_REQUIRED: &str = "记录人不能为空";
    pub(crate) const RECORD_TIME_DISALLOWED: &str = "记录时间不得早于实际交付时间";
    pub(crate) const RECORD_TIME_SERVICE_DISALLOWED: &str = "记录时间不得早于实际服务时间";
    pub(crate) const RECORD_TOO_LONG: &str = "记录人过长";
    pub(crate) const RESULT_QUANTITY_MISMATCH: &str = "质量结果与合格、不合格数量不一致";
    pub(crate) const SERVICE_END_DISALLOWED: &str = "服务结束时间不得早于开始时间";
    pub(crate) const SERVICE_FULFILLMENT_CHANGED: &str = "服务履约记录版本已变化，请刷新后重试";
    pub(crate) const SERVICE_FULFILLMENT_INVALID: &str = "已确认或已冲正的服务履约记录不可覆盖";
    pub(crate) const SERVICE_FULFILLMENT_MISSING: &str = "服务履约缺少销售明细，无法构造绑定上下文";
    pub(crate) const SERVICE_FULFILLMENT_NORMALIZE_REQUIRED_TEXT: &str = "完成说明过长";
    pub(crate) const SERVICE_FULFILLMENT_REQUIRED: &str = "线下服务履约必须上传图片凭证";
    pub(crate) const SERVICE_FULFILLMENT_RESTRICTED: &str = "线下服务履约结果只能是成功或失败";
    pub(crate) const SERVICE_INVALID: &str = "请填写实际服务地点";
    pub(crate) const SERVICE_MISSING: &str = "缺少服务地点信息，请稍后重试";
    pub(crate) const SERVICE_QUANTITY_MUST_BE_POSITIVE: &str = "服务数量必须为正数";
    pub(crate) const SERVICE_QUANTITY_REQUIRED: &str = "服务完成数量必须与采购销售分配数量一致";
    pub(crate) const SERVICE_REQUIRED: &str = "服务地点不能为空";
    pub(crate) const SERVICE_TOO_LONG: &str = "服务地点信息过长，请精简后重试";
    pub(crate) const SHIPMENT_ADDRESS_INVALID: &str = "本次发货分配须列出所有地址商品，未发数量请填写零";
    pub(crate) const SHIPMENT_CHANGED: &str = "发货行已变更";
    pub(crate) const SHIPMENT_INVALID: &str = "一次发货最多登记1000个包裹";
    pub(crate) const SHIPMENT_LINE_NO_OVERFLOW: &str = "发货行号溢出";
    pub(crate) const SHIPMENT_LINE_OK_OR: &str = "发货明细不属于该收货地址";
    pub(crate) const SHIPMENT_MISMATCH: &str = "发货行与发货单关联不一致";
    pub(crate) const SHIPMENT_OK_OR: &str = "发货行数超限";
    pub(crate) const SHIPMENT_QUANTITY_EXCEEDED: &str = "本次发货数量超过任务剩余数量";
    pub(crate) const SHIPMENT_QUANTITY_INVALID: &str = "部分发货数量超限";
    pub(crate) const SHIPMENT_QUANTITY_MUST_BE_POSITIVE: &str = "发货数量必须为正数";
    pub(crate) const SHIPMENT_QUANTITY_OUT_OF_RANGE: &str = "发货数量超出范围";
    pub(crate) const SHIPMENT_QUANTITY_REQUIRED: &str = "本次发货数量必须大于0";
    pub(crate) const SHIPMENT_QUANTITY_SCOPE_OUT_OF_RANGE: &str = "发货数量超出范围";
    pub(crate) const SHIPMENT_RECEIPT_INVALID: &str = "已发货、已签收或已冲正的发货单不可编辑";
    pub(crate) const SHIPMENT_REQUIRED: &str = "发货单号不能为空";
    pub(crate) const SHIPMENT_SALES_ORDER_INVALID: &str = "发货事实不属于本销售单或状态无效";
    pub(crate) const SHIPMENT_SALES_ORDER_MISSING: &str = "发货单缺少销售单，无法构造绑定上下文";
    pub(crate) const SHIPMENT_SHIPPING_ADDRESS_INVALID: &str = "一次发货最多200个收货地址";
    pub(crate) const SHIPMENT_SUPPLIER_RESTRICTED: &str = "只能拆分尚未发货的供应商直发草稿";
    pub(crate) const SHIPMENT_TOO_LONG: &str = "发货单号过长";
    pub(crate) const SHIPMENT_UPDATE_DISALLOWED: &str = "已冲正发货不能自动更新包裹";
    pub(crate) const SHIPPING_ADDRESS_ADDRESS_DUPLICATE: &str = "收货地址重复或单地址商品明细超过500项";
    pub(crate) const SHIPPING_ADDRESS_MISSING: &str = "收货地址身份缺失或重复";
    pub(crate) const SHIPPING_ADDRESS_TASK_INVALID: &str = "包裹收货地址不属于本次任务";
    pub(crate) const SHIPPING_ADDRESS_TASK_REQUIRED: &str = "收货地址分配必须完整覆盖任务的真实商品数量";
    pub(crate) const SOURCE_CHANGED: &str = "来源交付安排已变化，请刷新后重新核对";
    pub(crate) const STATUS_INVALID: &str = "电子交付事实状态无效";
    pub(crate) const SUPPLIER_DISALLOWED: &str = "供应商直发不得携带入库仓";
    pub(crate) const SUPPLIER_INVENTORY_DISALLOWED: &str = "供应商直发行不得携带库存预占";
    pub(crate) const SUPPLIER_PROCUREMENT_DISALLOWED: &str = "仓发不得携带供应商直发的采购来源";
    pub(crate) const SUPPLIER_PROCUREMENT_MISSING: &str = "供应商直发缺少采购来源";
    pub(crate) const SUPPLIER_PROCUREMENT_REQUIRED: &str = "供应商直发必填采购来源";
    pub(crate) const UPDATE_REVISION_INVALID: &str = "当前资料已有更新版本，请刷新核对后再试";
    pub(crate) const VALIDATION_INVALID: &str = "敏感信息校验标识无效，请刷新后重试";
    pub(crate) const WAREHOUSE_ID_INVALID: &str = "仓发必填入库仓";
}

pub(crate) mod purchase_receipt {
    use crate::Error;

    pub(crate) fn procurement_warehouse_disallowed() -> Error {
        Error::ValidationError("采购入库单的目标仓库已冻结，不能在任务生成后变更".into())
    }
}

pub(crate) mod purchase_receipt_posting {
    use crate::Error;

    pub(crate) fn procurement_warehouse_disallowed() -> Error {
        Error::ValidationError("采购入库单的目标仓库已冻结，不能在过账时变更".into())
    }
}

pub(crate) mod receipt_confirmation {
    use crate::Error;

    pub(crate) fn receiving_scope_exceeded() -> Error {
        Error::BusinessLogicError("原实际收货证据超过本次核验范围，请分批核对原单".into())
    }
}

pub(crate) mod service_fulfillment_confirm {
    pub(crate) const SERVICE_FULFILLMENT_NOT_FOUND: &str = "服务履约记录不存在";

    pub(crate) const SERVICE_LOCATION_FINGERPRINT_TOO_LONG: &str = "服务地点校验信息过长，请刷新后重试";

    pub(crate) const SERVICE_LOCATION_FINGERPRINT_REQUIRED: &str = "缺少服务地点校验信息，请刷新后重试";
}

pub(crate) mod shared {
    use crate::Error;

    pub(crate) fn procurement_not_found() -> Error {
        Error::NotFound(PURCHASE_RECEIPT_NOT_FOUND.into())
    }

    pub(crate) fn shipment_not_found() -> Error {
        Error::NotFound(SHIPMENT_NOT_FOUND.into())
    }

    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) const SHIPMENT_NOT_FOUND: &str = "发货单不存在";

    pub(crate) const PURCHASE_RECEIPT_NOT_FOUND: &str = "采购入库单不存在";
}
