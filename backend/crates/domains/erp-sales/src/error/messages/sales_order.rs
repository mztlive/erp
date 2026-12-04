use crate::Error;

pub(crate) const CHANGE_REQUIRES_EFFECTIVE_ORDER: &str = "只有已生效的销售单才能发起变更";
pub(crate) const CHANGE_REQUIRES_CURRENT_REVISION: &str = "销售单缺少当前版本，无法发起变更";
pub(crate) const VOUCHER_CHANGE_REQUIRES_ORIGINAL_TERMS: &str =
    "卡券销售变更缺少原正式版本冻结的目标商城或应收到期日，禁止创建变更单";
pub(crate) const SUPPLY_REQUIRES_GOODS_OR_SERVICES: &str = "非实物及服务销售单无需供给分配";
pub(crate) const SUPPLY_REQUIRES_EFFECTIVE_ORDER: &str = "销售单最终生效后才能分配供给";
pub(crate) const SUPPLY_ALREADY_COVERED: &str = "当前销售单待分配供给已全部覆盖";

pub(crate) const ADDRESS_QUANTITY_INVALID: &str = "正式销售增量或调整地址数量须先完成新的询价与来源确认";
pub(crate) const ADDRESS_QUANTITY_MUST_BE_POSITIVE: &str = "每个地址的分配数量必须大于 0";
pub(crate) const ADDRESS_QUANTITY_REQUIRED: &str = "各地址分配数量合计必须等于商品数量";
pub(crate) const AMOUNT_INVALID: &str = "成交金额为零时拒绝生效（配赠率无定义）";
pub(crate) const AMOUNT_MISMATCH: &str = "配赠率与配赠金额、成交金额不一致";
pub(crate) const AMOUNT_REQUIRED: &str = "配赠金额必须等于面额小计减成交金额";
pub(crate) const AMOUNT_TAX_AMOUNT_REQUIRED: &str = "表头含税金额必须等于不含税金额与税额之和，请核对后重试";
pub(crate) const AMOUNT_UNIT_PRICE_REQUIRED: &str = "成交金额必须等于单卡含税单价乘卡张数并按约定舍入";
pub(crate) const APPROVAL_TOTAL_QUANTITY_OUT_OF_RANGE: &str = "审批总数量超出允许范围或精度，请核对各行数量";
pub(crate) const APPROVAL_TOTAL_QUANTITY_OVERFLOW: &str = "审批总数量溢出";
pub(crate) const ATTRIBUTION_EFFECTIVE_TIME_MISMATCH: &str = "归属时点必须与首次生效时点一致";
pub(crate) const ATTRIBUTION_ALREADY_FROZEN: &str = "首次生效归属不得重复冻结";
pub(crate) fn available_selection_quantity_scope_out_of_range() -> Error {
    Error::ValidationError("本次配送数量超出范围".into())
}

pub(crate) const BINDING_FROM_SELECTION_INQUIRY_ADDRESS_NOT_FOUND: &str = "询价需求地址不存在";
pub(crate) const CANCEL_APPROVAL_SUBMISSION_REQUIRES_PENDING_APPROVAL: &str =
    "只有审批中的销售单可以撤回审批提交";
pub(crate) fn contract_binding_basis_void_sales_order_already_voided() -> Error {
    Error::BusinessLogicError("已作废销售单不能补录合同".into())
}

pub(crate) const CONTRACT_NUMBER_REQUIRED: &str = "合同编号不能为空";
pub(crate) const CONTRACT_NUMBER_TOO_LONG: &str = "合同编号过长";
pub(crate) const CONTRACT_REVISION_REQUIRED: &str = "合同与合同版本必须同时提供或同时省略";
pub(crate) fn contract_sales_order_required() -> Error {
    Error::ValidationError("无合同销售单必须填写付款与开票条款".into())
}

pub(crate) fn create_time_disallowed() -> Error {
    Error::ValidationError("创建时间下界不能晚于上界".into())
}

pub(crate) const DATA_CARD_COUNT_INVALID: &str = "卡券行卡张数必须为正整数";
pub(crate) const DELIVERY_ALLOCATION_NORMALIZE_REQUIRED_TEXT: &str = "请填写联系电话";
pub(crate) const DRAFT_FACE_VALUE_TOTAL_AMOUNTS_INVALID: &str = "面额小计必须等于面额乘卡张数";
pub(crate) fn draft_owner_mismatch() -> Error {
    Error::ConflictError("销售草稿归属不一致，请刷新后重试".into())
}

pub(crate) const ENSURE_CAN_FORMALIZE_REQUIRES_PENDING_APPROVAL: &str =
    "只有审批中的销售单可以在审批通过后生效，请核对销售单状态";
pub(crate) fn ensure_extra_cost_source_requires_active_order() -> Error {
    Error::BusinessLogicError("仅已生效且未作废的销售单可追加费用".into())
}

pub(crate) const ENSURE_FINAL_APPROVE_FORMALIZE_REQUIRES_PENDING_APPROVAL: &str =
    "只有审批中的销售单可以在审批通过后生效，请核对销售单状态";
pub(crate) const FIELD_SERVICE_MISMATCH: &str =
    "行类型与字段组不一致：实物及服务行必须提供商品字段组，卡券行必须提供卡券字段组";
pub(crate) const FROM_INQUIRY_INQUIRY_MISSING: &str = "询价转销售缺少对应销售行";
pub(crate) fn from_inquiry_scope_out_of_range() -> Error {
    Error::ValidationError("销售行数超出范围".into())
}

pub(crate) fn handle_failed() -> Error {
    Error::ValidationError("待我处理与异常视图互斥，不可同时启用".into())
}

pub(crate) const HANDOVER_SALES_OWNER_REQUIRED: &str = "目标负责销售不能为空";
pub(crate) const HANDOVER_ORGANIZATION_REQUIRED: &str = "目标业务组织不能为空";
pub(crate) const HANDOVER_ORGANIZATION_TOO_LONG: &str = "目标业务组织过长";
pub(crate) const ID_INVALID: &str = "内容身份不能为空";
pub(crate) const IDS_ITER_ANY_INVALID: &str = "销售建单凭证不能重复";
pub(crate) const IDS_LEN_ITER_INVALID: &str = "销售建单凭证必须为有效资产，最多 20 份";
pub(crate) const INQUIRY_ADDRESS_INVALID: &str = "询价需求不覆盖本次地址数量";
pub(crate) fn inquiry_address_not_found() -> Error {
    Error::ValidationError("询价需求地址不存在".into())
}

pub(crate) fn inquiry_invalid() -> Error {
    Error::ValidationError("询价转销售须明确确认含税成交价".into())
}

pub(crate) const INQUIRY_LINE_MISMATCH: &str = "询价转销售明细与来源选择不一致";
pub(crate) const INQUIRY_LINE_MISSING: &str = "已确认的询价反馈缺少原需求明细，请刷新后重试";
pub(crate) fn inquiry_missing() -> Error {
    Error::BusinessLogicError("已接受询价缺少原需求".into())
}

pub(crate) fn inquiry_not_found() -> Error {
    Error::BusinessLogicError("询价反馈需求行不存在".into())
}

pub(crate) const INQUIRY_PROCUREMENT_INVALID: &str =
    "询价覆盖的采购供给价和取价方式不可修改，请按询价报价保存";
pub(crate) fn inquiry_product_required() -> Error {
    Error::ValidationError("询价转销售必须明确填写商品成交价".into())
}

pub(crate) const INQUIRY_QUANTITY_MISMATCH: &str = "询价转销售数量或配送分配与明确选择不一致";
pub(crate) fn inquiry_reservation_out_of_range() -> Error {
    Error::ValidationError("询价占用数量超出范围".into())
}

pub(crate) const INQUIRY_SCOPE_MISMATCH: &str = "询价需求配送范围不匹配";
pub(crate) const INQUIRY_SOURCE_ADDRESS_DUPLICATE_MISSING: &str = "询价来源地址重复、身份缺失或数量无效";
pub(crate) const INQUIRY_SOURCE_ADDRESS_REQUIRED_MUST_EQUAL: &str = "询价来源地址数量合计必须等于商品数量";
pub(crate) const INQUIRY_SOURCE_CHANGED: &str = "询价来源商品或交期已变化，请先重新询价";
pub(crate) const INQUIRY_SOURCE_DISALLOWED: &str = "询价来源销售单不得直接新增无来源商品，请先重新询价";
pub(crate) const INQUIRY_SOURCE_DUPLICATE: &str = "同一询价来源地址不得重复填写";
pub(crate) const INQUIRY_SOURCE_INVALID: &str = "询价来源身份、轮次或商品行数无效";
pub(crate) const INQUIRY_SOURCE_MISSING: &str = "正式询价来源行缺失";
pub(crate) const INQUIRY_SOURCE_OUT_OF_RANGE: &str = "询价来源数量超出范围";
pub(crate) const INQUIRY_SOURCE_PRODUCT_MISSING: &str = "询价来源行缺少商品数量";
pub(crate) const INQUIRY_SOURCE_QUANTITY_DUPLICATE_MISSING: &str = "询价来源行重复、身份缺失或数量无效";
pub(crate) const INQUIRY_SOURCE_REQUIRED: &str = "询价来源商品必须保留收货地址";
pub(crate) const INQUIRY_SOURCE_SALES_ORDER_DISALLOWED: &str = "询价来源销售单不能更换客户，请重新询价";
pub(crate) const INQUIRY_SOURCE_SHIPPING_ADDRESS_CHANGED: &str =
    "询价来源收货地址已变化或身份不明确，请先重新询价";
pub(crate) fn inquiry_unit_price_disallowed() -> Error {
    Error::ValidationError("询价供给单价未填写，不能转单".into())
}

pub(crate) const INVOICING_REQUIRED: &str = "开票类型不能为空";
pub(crate) const INVOICING_TOO_LONG: &str = "开票类型过长";
pub(crate) const LINE_DISALLOWED: &str = "稳定明细身份不能重复";
pub(crate) const LINE_NO_DISALLOWED: &str = "行号不能重复";
pub(crate) fn line_sales_order_owner_mismatch() -> Error {
    Error::ValidationError("归属明细须为销售单当前生效版本中数量大于 0 的明细".into())
}

pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "税点不能为空";
pub(crate) const ORDER_NO_REQUIRED: &str = "销售单号不能为空";
pub(crate) const ORDER_NO_TOO_LONG: &str = "销售单号过长";
pub(crate) const HANDOVER_SALES_OWNER_TOO_LONG: &str = "目标负责销售信息过长";
pub(crate) fn organization_required() -> Error {
    Error::ValidationError("包含下级时必须提供组织筛选".into())
}

pub(crate) const ORGANIZATION_TOO_LONG: &str = "业务组织身份过长";
pub(crate) const OWNER_INVALID: &str = "目标已是当前负责人，无需交接";
pub(crate) const PAYMENT_NAME_REQUIRED: &str = "付款条件名称不能为空";
pub(crate) const PAYMENT_NAME_TOO_LONG: &str = "付款条件名称过长";
pub(crate) const PAYMENT_REQUIRED: &str = "付款条件代码不能为空";
pub(crate) const PAYMENT_TOO_LONG: &str = "付款条件代码过长";
pub(crate) const PDF_CONTRACT_REQUIRED: &str = "无合同创建销售单必须上传 PDF 或图片凭证";
pub(crate) const PDF_FILE_REQUIRED: &str = "销售建单凭证必须为有效 PDF、JPG、PNG 或 WebP 文件";
pub(crate) fn procurement_create_invalid() -> Error {
    Error::ValidationError("仅按份采购方案支持创建销售单".into())
}

pub(crate) const PROCUREMENT_DISALLOWED: &str = "采购供给价不能为负数";
pub(crate) const PROCUREMENT_INVALID: &str = "请填写采购供给价";
pub(crate) const PROCUREMENT_REVISION_OVERFLOW: &str = "采购串行化版本溢出";
pub(crate) fn procurement_service_unsupported() -> Error {
    Error::ValidationError("按份采购方案仅支持实物与服务销售单".into())
}

pub(crate) fn product_inquiry_missing() -> Error {
    Error::ValidationError("销售商品行缺少明确询价来源".into())
}

pub(crate) fn product_inquiry_required() -> Error {
    Error::ValidationError("销售商品行必须与询价来源选择逐一对应".into())
}

pub(crate) const PRODUCT_MISSING: &str = "已接受反馈缺少商品行";
pub(crate) const PRODUCT_NOT_FOUND: &str = "选中的供给价格不存在或该商品不供应";
pub(crate) const PRODUCT_SHIPPING_ADDRESS_INVALID: &str = "每条商品最多分配 100 个收货地址";
pub(crate) const QUANTITY_INQUIRY_EXCEEDED: &str = "本次数量超过询价可供量，请重新询价";
pub(crate) const QUANTITY_SCOPE_OUT_OF_RANGE: &str = "分配数量超出范围";
pub(crate) fn query_mismatch() -> Error {
    Error::ValidationError("销售授权查询模型不匹配".into())
}

pub(crate) const RECEIVABLE_SALES_ORDER_DISALLOWED: &str = "应收到期日不得早于销售单提交日";
pub(crate) const RECEIVABLE_SUBMISSION_DISALLOWED: &str = "应收到期日不得早于提交当天，请修改到期日";
pub(crate) const RECEIVING_NORMALIZE_REQUIRED_TEXT: &str = "请填写收货人";
pub(crate) const RECEIVING_TOO_LONG: &str = "收货人过长";
pub(crate) const REJECT_APPROVAL_SUBMISSION_REQUIRES_PENDING_APPROVAL: &str =
    "只有审批中的销售单可以驳回审批提交";
pub(crate) const REQUIRED_VOUCHER_EXPIRY_REQUIRES_ELIGIBLE_STATE: &str =
    "只有卡券销售单可以办理卡券交付，请核对订单类型";
pub(crate) fn result_quantity_blocked() -> Error {
    Error::BusinessLogicError("当前已接受结果没有可转数量，请核对已开单数量或重新询价".into())
}

pub(crate) const REVISION_FIELD_INVALID: &str = "正式销售版本业务字段不可更新";
pub(crate) const REVISION_MUST_BE_POSITIVE: &str = "内容版本必须为正整数";
pub(crate) const REVISION_OVERFLOW: &str = "销售版本号溢出";
pub(crate) fn revision_product_missing() -> Error {
    Error::BusinessLogicError("销售版本商品缺少稳定需求行".into())
}

pub(crate) const REVISION_QUANTITY_REQUIRED: &str = "正式版本身份数量必须与明细行数量一致";
pub(crate) const REVISION_SETTLEMENT_REQUIRED: &str = "正式销售版本必须冻结我方结算主体身份";
pub(crate) const SALES_CHANGE_SUBMISSION_CHANGED: &str =
    "销售变更编辑目的必须关联销售变更单，首次提交不得关联";
pub(crate) fn sales_inquiry_source_disallowed() -> Error {
    Error::BusinessLogicError("该销售询价来源已消耗或释放，不能直接编辑".into())
}

pub(crate) const SALES_ORDER_AMOUNT_MUST_BE_POSITIVE: &str = "销售单含税金额必须大于 0";
pub(crate) fn sales_order_approval_submission_changed() -> Error {
    Error::ConflictError("销售单审批提交版本已变化".into())
}

pub(crate) fn sales_order_approval_submission_missing() -> Error {
    Error::ConflictError("销售单缺少当前审批提交".into())
}

pub(crate) const SALES_ORDER_CONTRACT_DISALLOWED: &str = "销售单已有关联合同，不允许替换";
pub(crate) const SALES_ORDER_CONTRACT_OWNER_MISMATCH: &str = "销售单合同归属已变化，请刷新后重试";
pub(crate) const SALES_ORDER_CUSTOMER_REQUIRED: &str = "销售单客户必须与合同对方主体对应的客户一致";
pub(crate) fn sales_order_customer_source_required() -> Error {
    Error::ValidationError("销售单客户必须与来源销售方案一致".into())
}

pub(crate) const SALES_ORDER_DRAFT_DISALLOWED: &str = "当前销售单不是草稿，不能保存工作副本";
pub(crate) fn sales_order_effective_revision_contract_missing_disallowed() -> Error {
    Error::ConflictError("销售单缺少当前生效版本，不能补录合同".into())
}

pub(crate) fn sales_order_effective_revision_missing() -> Error {
    Error::BusinessLogicError("销售单缺少当前生效版本".into())
}

pub(crate) fn sales_order_effective_revision_missing_or_wrong_owner() -> Error {
    Error::ConflictError("销售单当前生效版本缺失或归属不一致".into())
}

pub(crate) fn sales_order_fee_blocked() -> Error {
    Error::BusinessLogicError("卡券销售单不登记附加费用".into())
}

pub(crate) const SALES_ORDER_INQUIRY_INVALID: &str = "正式销售单的询价消耗事实不完整";
pub(crate) const SALES_ORDER_INVALID: &str =
    "销售单首次生效前，请核对人员和业务组织归属是否完整且与销售单一致";
pub(crate) const SALES_ORDER_LINE_REQUIRED: &str = "销售单明细不能为空";
pub(crate) const SALES_ORDER_MISSING: &str = "销售单缺少首次生效时的业务归属，请联系支持人员核对";
pub(crate) const SALES_ORDER_NORMALIZE_REQUIRED_TEXT: &str = "编辑人过长";
pub(crate) const SALES_OWNER_REQUIRED: &str = "负责销售不能为空";
pub(crate) const SALES_OWNER_TOO_LONG: &str = "负责销售信息过长";
pub(crate) const SALES_ORDER_OWNER_MISMATCH: &str = "仅审核中的销售单可准备首次生效归属";
pub(crate) fn sales_order_query_limit_exceeded() -> Error {
    Error::ValidationError("销售单查询超过上限，请收窄期间或客户条件".into())
}

pub(crate) const SALES_ORDER_REVISION_MUST_BE_POSITIVE: &str = "版本号必须为正整数";
pub(crate) const SALES_ORDER_REVISION_REQUIRED: &str = "卡券销售单每个版本必须恰好包含一条卡券明细";
pub(crate) fn sales_order_save_missing() -> Error {
    Error::ConflictError("销售单缺少已保存条款，请先保存草稿再补录合同".into())
}

pub(crate) fn sales_order_submission_conflict() -> Error {
    Error::ConflictError("销售单没有可形式化的提交".into())
}

pub(crate) const SALES_ORDER_VALIDATION_TOO_LONG: &str = "单据校验标识过长";
pub(crate) fn sales_proposal_product_invalid() -> Error {
    Error::ValidationError("销售方案商品数量无效".into())
}

pub(crate) fn sales_proposal_product_line_invalid() -> Error {
    Error::ValidationError("销售方案没有可开单的商品明细".into())
}

pub(crate) fn sales_proposal_product_source_invalid() -> Error {
    Error::ValidationError("销售方案商品来源不完整".into())
}

pub(crate) fn save_draft_conflict() -> Error {
    Error::ConflictError("请先保存销售草稿，再补录合同".into())
}

pub(crate) const SCOPE_OUT_OF_RANGE: &str = "卡张数超出允许的范围或精度，请核对数量";
pub(crate) const SERVICE_SALES_ORDER_RESTRICTED: &str = "实物及服务销售单只能包含实物及服务行";
pub(crate) const SETTLEMENT_NAME_REQUIRED: &str = "结算主体名称不能为空";
pub(crate) const SETTLEMENT_NAME_TOO_LONG: &str = "结算主体名称过长";
pub(crate) const SHIPPING_ADDRESS_NORMALIZE_REQUIRED_TEXT: &str = "请填写详细收货地址";
pub(crate) const SHIPPING_ADDRESS_TOO_LONG: &str = "收货地址过长";
pub(crate) const SNAPSHOT_NORMALIZE_REQUIRED_TEXT: &str = "税点过长";
pub(crate) const SOURCE_NOT_FOUND: &str = "来源需求行不存在";
pub(crate) const SUBMISSION_ALREADY_SUBMITTED: &str =
    "已提交的销售内容不能直接修改，请返回销售单查看可用操作";
pub(crate) fn submission_approval_owner_mismatch() -> Error {
    Error::ConflictError("销售提交归属或审批状态不一致，请刷新后重试".into())
}

pub(crate) const SUBMISSION_FIELD_DISALLOWED: &str = "非卡券提交不得携带卡券字段";
pub(crate) const SUBMISSION_FULFILLMENT_REQUIRED: &str = "卡券提交必须冻结卡券类目、履约期限和应收到期日";
pub(crate) const SUBMISSION_OVERFLOW: &str = "销售提交序号溢出";
pub(crate) const SUBMISSION_RECEIVABLE_REQUIRED: &str = "卡券销售提交前必须填写应收到期日";
pub(crate) const SUBMISSION_SELECTION_REQUIRED: &str = "卡券销售提交前必须选择卡券类目";
pub(crate) const TASK_REQUIRED: &str = "供给分配任务责任行不能为空";
pub(crate) const UNIT_PRICE_DISALLOWED: &str = "含税成交单价不能为负数";
pub(crate) const UNIT_PRICE_MUST_BE_POSITIVE: &str = "含税成交单价必须大于 0";
pub(crate) const UNIT_REQUIRED: &str = "基础单位不能为空";
pub(crate) const UNIT_TOO_LONG: &str = "基础单位过长";
pub(crate) const UPDATE_REVISION_CONFLICT: &str = "当前资料已有更新版本，请刷新核对后再试";
pub(crate) const VALIDATE_ALL_NORMALIZE_REQUIRED_TEXT: &str = "联系电话过长";
pub(crate) const VALIDATE_ALLOCATIONS_PRODUCT_SHIPPING_ADDRESS_INVALID: &str =
    "每条商品最多分配 100 个收货地址";
pub(crate) const VALIDATION_REQUIRED: &str = "单据校验标识不能为空";
pub(crate) const VALIDATION_TOO_LONG: &str = "单据校验标识过长";
pub(crate) const VOID_SALES_ORDER_ALREADY_EFFECTIVE: &str = "已生效或已作废的销售单不允许直接编辑";
pub(crate) const VOID_SALES_ORDER_ALREADY_VOIDED: &str = "已作废的销售单不允许交接";
pub(crate) const VOID_SALES_ORDER_CONTRACT_ALREADY_VOIDED_DISALLOWED: &str = "已作废销售单不能补合同";
pub(crate) fn working_copy_line_owner_mismatch() -> Error {
    Error::ValidationError("工作副本明细归属不一致或稳定明细重复".into())
}

pub(crate) const WORKING_COPY_NORMALIZE_REQUIRED_TEXT: &str = "编辑人不能为空";

pub(crate) const SALES_ORDER_NON_GOODS_LINE: &str = "实物及服务销售单包含非实物服务行";

pub(crate) const SALES_SUBMISSION_NON_GOODS_LINE: &str = "实物及服务销售提交包含非实物服务行";

pub fn sales_authorization_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("销售模型不支持该事实维度".into())
}

pub fn sales_order_source_relation_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("销售单没有来源关系".into())
}

pub(crate) fn sales_evidence_inheritance_ambiguous() -> Error {
    Error::ConflictError("无法确定应沿用哪次销售单的凭证，请联系销售经办人核对历史凭证".into())
}

pub(crate) fn sales_revision_approval_submission_mismatch() -> Error {
    Error::ConflictError("销售版本与原审批提交不一致".into())
}

pub(crate) fn sales_revision_approval_submission_missing() -> Error {
    Error::ConflictError("销售版本原审批提交不存在".into())
}

pub(crate) fn sales_revision_change_submission_mismatch() -> Error {
    Error::ConflictError("销售版本与原变更审批提交不一致".into())
}

pub(crate) fn sales_change_original_revision_missing() -> Error {
    Error::ConflictError("销售变更原版本不存在".into())
}

pub(crate) fn sales_change_base_revision_mismatch() -> Error {
    Error::ConflictError("销售变更基准版本与销售单不匹配".into())
}

pub(crate) fn source_sales_order_missing_conflict() -> Error {
    Error::ConflictError("来源销售单不存在".into())
}
