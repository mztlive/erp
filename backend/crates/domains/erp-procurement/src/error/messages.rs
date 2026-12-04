//! 按业务能力管理的错误文案。

pub(crate) mod authorization {
    pub(crate) const PROCUREMENT_PERMISSION_INVALID: &str = "采购权限配置未关联对应来源，请联系管理员";
    pub(crate) const PROCUREMENT_PERMISSION_MISSING: &str = "采购权限配置缺少所需条件维度，请联系管理员";
}

pub(crate) mod ports {
    use crate::Error;

    pub(crate) fn procurement_purchase_order_invalid() -> Error {
        Error::ValidationError("采购端口只接受采购单入口".into())
    }

    pub(crate) fn procurement_scope_failed() -> Error {
        Error::Internal("采购范围端口未接线".into())
    }
}

pub(crate) mod procurement_responsibility {
    use crate::Error;

    pub(crate) fn owner_filter_limit() -> Error {
        Error::ValidationError("采购负责人筛选超过上限，请收窄组织或维护人条件".into())
    }

    pub(crate) const ACTOR_REQUIRED: &str = "操作人不能为空";
    pub(crate) const ACTOR_TOO_LONG: &str = "操作人过长";
    pub(crate) fn owner_changed() -> Error {
        Error::ConflictError("负责人池分配顺序已变化，请重新提交".into())
    }

    pub(crate) fn owner_product_required() -> Error {
        Error::ValidationError("同一单命中同一负责人池的商品必须由同一采购负责".into())
    }

    pub(crate) const OWNER_UNSUPPORTED_DEPLOYMENT: &str =
        "默认负责人池须包含 1 至 100 人，请维护旧规则后重新启动";
    pub(crate) fn procurement_catalog_failed() -> Error {
        Error::Internal("采购责任目录事实未完整返回".into())
    }

    pub(crate) fn procurement_changed() -> Error {
        Error::ConflictError("采购责任规则已变化，请重新提交".into())
    }

    pub(crate) fn procurement_not_found() -> Error {
        Error::NotFound("采购责任规则不存在".into())
    }

    pub(crate) const PROCUREMENT_OWNER_LOGIN_REQUIRED: &str = "采购负责人必须为可登录后台账号";
    pub(crate) fn procurement_owner_required() -> Error {
        Error::ValidationError("所选采购负责人必须为可登录后台账号，请重新选择".into())
    }

    pub(crate) const PROCUREMENT_OWNER_TOO_LONG: &str = "采购负责人过长";
    pub(crate) const PROCUREMENT_PARSE_DISALLOWED: &str = "采购责任解析行键不能重复";
    pub(crate) const PROCUREMENT_PARSE_FAILED: &str = "采购责任解析失败：未配置具体默认调度人";
    pub(crate) const PROCUREMENT_PARSE_INVALID: &str = "采购责任解析发现分类父级环";
    pub(crate) const PROCUREMENT_PARSE_KEY_REQUIRED: &str = "采购责任解析行键不能为空";
    pub(crate) const PROCUREMENT_PARSE_KEY_TOO_LONG: &str = "采购责任解析行键过长";
    pub(crate) const PROCUREMENT_PARSE_MISSING: &str = "采购责任解析缺少商品分类";
    pub(crate) const PROCUREMENT_PARSE_REQUIRED: &str = "采购责任解析行数必须在1-200之间";
    pub(crate) const PROCUREMENT_PARSE_TOO_LONG: &str = "采购责任解析行键过长";
    pub(crate) fn procurement_product_not_found() -> Error {
        Error::ValidationError("采购责任规则关联的商品、分类或品牌不存在或已删除，请重新选择".into())
    }

    pub(crate) const PROCUREMENT_REQUIRED: &str = "采购责任规则不能为空";
    pub(crate) const PROCUREMENT_RESPONSIBILITY_PROCUREMENT_OWNER_REQUIRED: &str = "采购负责人不能为空";
    pub(crate) const PROCUREMENT_RESPONSIBILITY_PROCUREMENT_PARSE_REQUIRED: &str = "采购责任解析行键不能为空";
    pub(crate) const RESOLUTION_LINE_KEY_REQUIRES_CANONICAL_VALUE: &str =
        "采购责任解析行键必须使用规范化稳定值";
    pub(crate) fn procurement_revision_changed() -> Error {
        Error::ConflictError("采购责任规则版本已变化".into())
    }

    pub(crate) const PROCUREMENT_SELECTION_MISMATCH: &str = "采购责任规则类型与选择器字段不一致";
    pub(crate) const PROCUREMENT_TOO_LONG: &str = "采购责任规则过长";
    pub(crate) const PRODUCT_EFFECTIVE_REVISION_MISSING: &str = "所选商品缺少生效版本资料，请先维护商品档案";
    pub(crate) const PRODUCT_EFFECTIVE_REVISION_NOT_FOUND: &str =
        "所选商品的生效版本不存在或已删除，请刷新商品档案";
    pub(crate) const PRODUCT_INVALID: &str = "商品分类父级关系存在环";
    pub(crate) const PRODUCT_NOT_FOUND: &str = "所选商品分类不存在，请核对商品分类设置";
    pub(crate) const SKU_DELETE_NOT_FOUND: &str = "所选 SKU 不存在或已删除，请重新选择";
    pub(crate) const SKU_PRODUCT_NOT_FOUND: &str = "所选 SKU 关联的商品不存在或已删除，请重新选择";
}

pub(crate) mod purchase_email {
    pub(crate) const FINGERPRINT_CONFLICT: &str = "本次发送内容已变化，请重新发起发送";
    pub(crate) const PURCHASE_ORDER_APPROVAL_INVALID: &str = "采购单审批生效后才能发送给供应商";
    pub(crate) const PURCHASE_ORDER_CHANGED: &str = "采购单已变化，请刷新后重新确认";
    pub(crate) const SUPPLIER_INVALID: &str = "请填写有效的单个供应商邮箱，并重新发起发送";
}

pub(crate) mod purchase_order {
    pub(crate) fn purchase_return_quantity_overflow() -> Error {
        Error::BusinessLogicError("采购退货累计数量超出范围".into())
    }

    pub(crate) fn purchase_return_line_ambiguous() -> Error {
        Error::BusinessLogicError("采购退货数量无法唯一归属当前采购拆分明细".into())
    }

    pub(crate) fn posted_purchase_return_source_line_missing() -> Error {
        Error::NotFound("已过账采购退货缺少原采购版本行".into())
    }

    use crate::Error;

    pub(crate) const ACCUMULATE_SUBMISSION_COVERAGE_PROCUREMENT_SUBMISSION_MISSING: &str =
        "采购当前提交行缺少销售稳定行";
    pub(crate) const ADDRESS_CORRUPT: &str = "专项报价地址采用余额损坏";
    pub(crate) fn address_maximum_address_quantity_out_of_range() -> Error {
        Error::ValidationError("地址剩余数量超出范围".into())
    }

    pub(crate) fn address_maximum_address_quantity_scope_out_of_range() -> Error {
        Error::ValidationError("已分配地址数量超出范围".into())
    }

    pub(crate) const ADDRESS_MISMATCH: &str = "交付地址与销售要求不一致，请刷新后重新分配";
    pub(crate) const ADDRESS_QUANTITY_EXCEEDED: &str = "该地址交付数量超过剩余需求，请调整分配数量";
    pub(crate) fn address_quantity_out_of_range() -> Error {
        Error::ValidationError("专项地址剩余数量超出范围".into())
    }

    pub(crate) const ADDRESS_QUANTITY_REQUIRED: &str = "各地址交付数量合计必须等于本次采购数量";
    pub(crate) const ADDRESS_QUANTITY_SCOPE_OUT_OF_RANGE: &str = "专项报价地址数量超出范围";
    pub(crate) const ADDRESS_SCOPE_OUT_OF_RANGE: &str = "专项报价地址采用超出范围";
    pub(crate) const ALLOCATION_STABLE_LINE_PROCUREMENT_CURRENT_REVISION_MISSING: &str =
        "采购当前版本行缺少销售当前版本行";
    pub(crate) const AMOUNT_DISALLOWED: &str = "先款门槛金额不能为负";
    pub(crate) const AMOUNT_FEE_DISALLOWED: &str = "金额为 0 的费用行不能确认发生，请先移除";
    pub(crate) const AMOUNT_SCOPE_OUT_OF_RANGE: &str = "先款门槛金额超出支持范围";
    pub(crate) const AMOUNT_TAX_AMOUNT_REQUIRED: &str = "含税金额必须等于不含税金额加税额";
    pub(crate) const APPLY_CHANGE_REVISION_REQUIRES_EFFECTIVE_ORDER: &str =
        "只有已生效或部分执行的采购单可以应用变更版本";
    pub(crate) const APPLY_CONTENT_REQUIRES_DRAFT: &str = "只有草稿状态的采购变更单可以编辑内容";
    pub(crate) const APPROVAL_SUBMISSION_REVISION_CHANGED: &str = "审批提交版本已变化，不得驳回历史提交";
    pub(crate) const APPROVAL_SUBMISSION_REVISION_OVERFLOW: &str = "审批提交版本溢出";
    pub(crate) const BASE_REVISION_CURRENT_REVISION_CHANGED: &str = "基准版本已不是当前版本，变更不能生效";
    pub(crate) const BASE_REVISION_NOT_FOUND: &str = "基准版本不存在";
    pub(crate) const BUILD_CHANGE_QUANTITY_BOUNDS_PROCUREMENT_PRODUCT_MISSING: &str =
        "采购商品行缺少销售稳定行";
    pub(crate) const CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的采购单可以撤回审批";
    pub(crate) const CHANGE_ORDER_SUBMISSION_CHANGED: &str = "变更单尚未提交审批";
    pub(crate) const CHANGE_ORDER_SUBMISSION_CHANGED_ALREADY_SUBMITTED: &str = "变更单已提交，请勿重复提交";
    pub(crate) fn change_submission_changed() -> Error {
        Error::NotFound("变更提交不存在".into())
    }

    pub(crate) fn change_submission_handle_changed() -> Error {
        Error::ConflictError("变更提交已处理，请勿重复生效".into())
    }

    pub(crate) fn current_revision_procurement_conflict() -> Error {
        Error::ConflictError("销售当前版本已移除采购来源行，请刷新后重试".into())
    }

    pub(crate) const CURRENT_REVISION_PRODUCT_MISSING: &str = "销售当前版本商品行缺少子类型数据";
    pub(crate) const DATA_ALLOCATED_COST_GROSS_TO_DECIMAL_INVALID: &str = "分配成本不能为负";
    pub(crate) const DATA_ALLOCATED_COST_NET_ALLOCATED_COST_GROSS_INVALID: &str =
        "不含税分配成本不能超过含税分配成本";
    pub(crate) const DATA_CONFIRMED_BY_TRIM_INVALID: &str = "确认人不能为空";
    pub(crate) const DATE_CONVERSION_UNAVAILABLE: &str = "当前日期无法转换为北京时间，请检查日期填写";
    pub(crate) const DATE_DISALLOWED: &str = "发生日期不能晚于今天";
    pub(crate) const DATE_INVALID: &str = "预计交付日期无效，请选择有效日期";
    pub(crate) fn draft_submission_disallowed() -> Error {
        Error::BusinessLogicError("草稿提交已冻结，不能保存".into())
    }

    pub(crate) const DRAFT_SUBMISSION_ID_PURCHASE_ORDER_DRAFT_MISSING: &str = "采购单缺少草稿提交";
    pub(crate) fn draft_submission_not_found() -> Error {
        Error::NotFound("草稿提交不存在".into())
    }

    pub(crate) const ENSURE_ALLOCATION_FEE_DISALLOWED: &str = "物流费用行不得携带销售分配";
    pub(crate) const ENSURE_CAN_FORMALIZE_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购单可以在审批通过后生效，请核对采购单状态";
    pub(crate) const ENSURE_CAN_TAKE_EFFECT_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购变更单可以在审批通过后生效，请核对变更单状态";
    pub(crate) const ENSURE_CANCELLED_DRAFT_SOURCE_PURCHASE_ORDER_REVISION_CHANGED: &str =
        "采购单取消版本或内容已变化";
    pub(crate) const ENSURE_DRAFT_FOR_SUBMISSION_CHANGE_ORDER_SUBMISSION_CHANGED: &str =
        "变更单已提交，请勿重复提交";
    pub(crate) const ENSURE_DRAFT_REQUIRES_DRAFT: &str = "只有草稿状态的提交可以编辑";
    pub(crate) const ENSURE_EXPECTED_VERSION_PURCHASE_ORDER_REVISION_CHANGED: &str = "采购单版本已变化";
    pub(crate) fn ensure_final_approve_formalize_requires_pending_approval() -> Error {
        Error::ConflictError("只有审批中的采购单可以在审批通过后生效，请核对采购单状态".into())
    }

    pub(crate) const ENSURE_NEW_DRAFT_IDENTITIES_PROCUREMENT_DRAFT_REQUIRED: &str =
        "采购取消草稿必须使用独立的完整头行身份";
    pub(crate) const ENSURE_OFFERING_SOURCE_FEE_DISALLOWED: &str = "物流费用行不得携带供给选源事实";
    pub(crate) const ENSURE_PENDING_CHANGE_SUBMISSION_HANDLE_CHANGED: &str = "变更提交已处理，请勿重复生效";
    pub(crate) fn ensure_save_target_purchase_order_not_found() -> Error {
        Error::NotFound("采购单不存在或不可编辑".into())
    }

    pub(crate) fn ensure_save_target_requires_draft() -> Error {
        Error::BusinessLogicError("只有草稿状态的采购单可以编辑".into())
    }

    pub(crate) const ENSURE_VALID_PROCUREMENT_REVISION_MISSING: &str = "采购正式选源身份或版本缺失";
    pub(crate) const ENSURE_VOID_TARGET_REQUIRES_DRAFT: &str = "只有草稿状态且没有下游事实的采购单可以作废";
    pub(crate) const FEE_AMOUNT_DISALLOWED: &str = "物流费用行金额不能为负";
    pub(crate) const FEE_AMOUNT_INVALID: &str = "物流费用行含税金额、不含税金额与税额不平衡，请核对后重试";
    pub(crate) const FEE_AMOUNT_REQUIRED: &str = "物流费用行含税金额不能为空";
    pub(crate) const FEE_DISALLOWED: &str = "已确认发生的费用行不能修改";
    pub(crate) const FEE_DISALLOWED_EXCEEDED: &str = "费用说明不能超过 200 字";
    pub(crate) const FEE_DUPLICATE: &str = "同一费用行在改单中重复出现，请刷新后重试";
    pub(crate) fn fee_effective_revision_not_found() -> Error {
        Error::NotFound("费用行不存在或已不在当前生效版本".into())
    }

    pub(crate) fn fee_invalid() -> Error {
        Error::ValidationError("费用行须为 1–50 行".into())
    }

    pub(crate) const FEE_LINE_DISALLOWED: &str = "物流费用明细不能关联销售确认明细行";
    pub(crate) const FEE_LINE_INVALID: &str = "物流费用明细无需填写商品名称，请清除后再提交";
    pub(crate) fn fee_overflow() -> Error {
        Error::ValidationError("费用行数溢出".into())
    }

    pub(crate) const FEE_QUANTITY_REQUIRED: &str = "物流费用行数量必须为空";
    pub(crate) const FEE_RECORD_INVALID: &str = "原费用行须保留记录；不再需要的费用请把金额改为 0";
    pub(crate) const FEE_REQUIRED: &str = "费用行身份不能为空";
    pub(crate) const FEE_REVISION_DISALLOWED: &str = "物流费用版本行不得携带销售分配";
    pub(crate) const FEE_TAX_RATE_REQUIRED: &str = "物流费用行进项税率不能为空";
    pub(crate) const FEE_TOO_LONG: &str = "费用行身份过长";
    pub(crate) const FEE_UNIT_PRICE_DISALLOWED: &str = "物流费用行不得填写含税单价";
    pub(crate) const FEE_UNIT_REQUIRED: &str = "物流费用行单位必须为空";
    pub(crate) const FULFILLMENT_DATE_INVALID: &str = "履约期限日期非法";
    pub(crate) const FULFILLMENT_DISALLOWED: &str = "同一销售行不能重复使用同一履约方案";
    pub(crate) const FULFILLMENT_REQUIRED: &str = "履约方案不能为空";
    pub(crate) const INHERIT_SOURCES_PROCUREMENT_DISALLOWED: &str = "采购原行身份歧义，不能继承正式选源";
    pub(crate) const INQUIRY_FEE_SOURCE_REQUIRED: &str = "询价费用来源不能为空";
    pub(crate) const INQUIRY_FEE_SOURCE_TOO_LONG: &str = "询价费用来源过长";
    pub(crate) const INQUIRY_INVALID: &str = "询价反馈轮次无效";
    pub(crate) const INVENTORY_CUSTOMER_ADDRESS_INVALID: &str = "现有库存的客户地址在仓库发货时安排";
    pub(crate) const INVENTORY_WAREHOUSE_DISALLOWED: &str =
        "现有库存由所选库存余额确定仓库，不能另行指定目标仓";
    pub(crate) const LINE_AMOUNT_MISMATCH: &str =
        "明细行含税金额、不含税金额与税额按单价、数量和税率核算不一致，请核对后重试";
    pub(crate) const LINE_NO_START_REQUIRED: &str = "行号必须从 1 开始";
    pub(crate) const LOAD_CHANGEABLE_ORDER_UPDATE_REVISION_CONFLICT: &str =
        "当前资料已有更新版本，请刷新核对后再试";
    pub(crate) fn load_order_by_id_purchase_order_not_found() -> Error {
        Error::NotFound("采购单不存在".into())
    }

    pub(crate) const MAXIMUM_CREATE_QUANTITY_SUPPLIER_QUANTITY_DISALLOWED: &str = "供应商可供数量不能为负";
    pub(crate) const NORMALIZE_SUBMISSION_NO_SUBMISSION_REQUIRED: &str = "提交序号不能为空";
    pub(crate) const NORMALIZE_SUBMISSION_NO_SUBMISSION_TOO_LONG: &str = "提交序号过长";
    pub(crate) const NORMALIZED_FEE_REQUIRED: &str = "费用说明不能为空";
    pub(crate) const ORGANIZATION_REQUIRED: &str = "业务组织不能为空";
    pub(crate) const ORGANIZATION_TOO_LONG: &str = "业务组织身份过长";
    pub(crate) const PARSE_QUANTITY_MUST_BE_POSITIVE: &str = "本次数量必须大于 0";
    pub(crate) const PAYABLE_DUE_DATE_OK_OR: &str = "后付条件缺少预计交付日";
    pub(crate) const PAYMENT_INVALID: &str = "计划付款日无效";
    pub(crate) const PAYMENT_MISMATCH: &str = "付款条件与先款门禁不一致，请重新选择";
    pub(crate) const PAYMENT_REQUIRED: &str = "付款条件不能为空";
    pub(crate) const PAYMENT_SCOPE_OUT_OF_RANGE: &str = "计划付款日超出支持范围";
    pub(crate) const PAYMENT_TOO_LONG: &str = "付款条件过长";
    pub(crate) fn prepare_purchase_effective_change_base_revision_not_found() -> Error {
        Error::NotFound("基准版本不存在".into())
    }

    pub(crate) const PREPAY_MINIMUM_AMOUNT_PREPAY_MINIMUM_RATIO_INVALID: &str = "先款条件缺少冻结门槛";
    pub(crate) const PROCUREMENT_ADDRESS_INVALID: &str = "请确认本次采购承担的地址及交付数量";
    pub(crate) const PROCUREMENT_ADDRESS_OUT_OF_RANGE: &str = "专项采购地址数量超出范围";
    pub(crate) const PROCUREMENT_ADDRESS_SCOPE_INVALID: &str = "采购收件地址不属于专项报价范围或身份不唯一";

    pub(crate) const PROCUREMENT_APPROVAL_DISALLOWED: &str = "采购财务审核不得作为审批动作";
    pub(crate) const PROCUREMENT_APPROVAL_SUBMISSION_CHANGED: &str = "采购变更审批提交身份不匹配";
    pub(crate) fn procurement_base_revision_changed() -> Error {
        Error::ConflictError("采购变更基准版本不存在".into())
    }

    pub(crate) const PROCUREMENT_BASE_REVISION_LINE_CHANGED_MISMATCH: &str = "采购变更基准版本或明细不一致";
    pub(crate) fn procurement_base_revision_line_changed_missing() -> Error {
        Error::BusinessLogicError("采购变更基准版本缺少明细".into())
    }

    pub(crate) const PROCUREMENT_BINDING_NOT_BOUND: &str = "采购正式分配未绑定来源销售版本行";
    pub(crate) const PROCUREMENT_CHANGE_ORDER_CHANGED: &str = "采购变更单不存在";
    pub(crate) const PROCUREMENT_CHANGE_ORDER_REVISION_CHANGED: &str = "采购变更单版本已变化";
    pub(crate) const PROCUREMENT_CHANGE_SUBMISSION_CHANGED: &str = "历史采购变更提交不得改为编辑副本";
    pub(crate) const PROCUREMENT_CHANGE_SUBMISSION_CHANGED_OVERFLOW: &str = "采购变更提交序号溢出";
    pub(crate) const PROCUREMENT_CHANGED: &str = "存在进行中的采购变更，不能重复发起";
    pub(crate) const PROCUREMENT_COMMAND_CORRUPT: &str = "采购命令回执损坏";
    pub(crate) const PROCUREMENT_COMMAND_REQUIRED: &str = "采购命令身份不能为空";
    pub(crate) const PROCUREMENT_CURRENT_REVISION_MISSING: &str = "采购当前版本商品行缺少唯一销售分配";
    pub(crate) fn procurement_disallowed() -> Error {
        Error::ValidationError("该供给未提供集采起订量，不能按集采采购".into())
    }

    pub(crate) fn procurement_draft_changed() -> Error {
        Error::ConflictError("采购草稿行已变化，请刷新后重试".into())
    }

    pub(crate) fn procurement_draft_duplicate() -> Error {
        Error::ValidationError("采购草稿包含重复行补丁".into())
    }

    pub(crate) fn procurement_draft_invalid() -> Error {
        Error::ValidationError("采购草稿行类型不可修改".into())
    }

    pub(crate) const PROCUREMENT_DRAFT_MISSING: &str = "采购草稿类状态缺少当前提交指针";
    pub(crate) const PROCUREMENT_DRAFT_NOT_FOUND: &str = "采购草稿提交不存在";
    pub(crate) fn procurement_draft_required() -> Error {
        Error::ValidationError("完整采购行与草稿行补丁必须且只能提供一种".into())
    }

    pub(crate) const PROCUREMENT_FEE_DISALLOWED: &str = "采购改单不能新增费用行；新的费用请另建费用采购单";
    pub(crate) const PROCUREMENT_INQUIRY_DISALLOWED: &str = "采购改单不能更换询价费用来源";
    pub(crate) const PROCUREMENT_INVALID: &str = "采购专项报价身份或商业条件非法";
    pub(crate) const PROCUREMENT_OWNER_INVALID: &str = "维持原采购须由采购负责人登记原因";
    pub(crate) const PROCUREMENT_PAYMENT_REQUIRED: &str = "采购付款主体及正式销售来源身份不能为空";
    pub(crate) fn procurement_product_changed() -> Error {
        Error::BusinessLogicError("采购变更商品行在销售当前版本中没有对应稳定行".into())
    }

    pub(crate) fn procurement_product_changed_missing() -> Error {
        Error::BusinessLogicError("采购变更商品行缺少销售稳定行".into())
    }

    pub(crate) const PROCUREMENT_PRODUCT_DISALLOWED: &str = "采购改单不能新增商品；需要其他商品请另行采购";
    pub(crate) const PROCUREMENT_PRODUCT_INVALID: &str = "原采购商品须保留记录；不再采购的商品请把数量改为 0";
    pub(crate) const PROCUREMENT_PRODUCT_MISSING: &str = "采购商品行缺少数量";
    pub(crate) fn procurement_product_quantity_changed_missing() -> Error {
        Error::BusinessLogicError("采购变更商品行缺少数量".into())
    }

    pub(crate) const PROCUREMENT_QUANTITY_DISALLOWED: &str = "采购目标数量与覆盖数量不能为负";
    pub(crate) const PROCUREMENT_QUANTITY_INVALID: &str = "本次采购数量格式无效或超出允许范围，请检查数量";
    pub(crate) const PROCUREMENT_QUANTITY_OUT_OF_RANGE: &str =
        "已安排采购的数量合计超出允许范围或精度，请核对采购数量";
    pub(crate) const PROCUREMENT_QUANTITY_SCOPE_OUT_OF_RANGE: &str = "采购数量超出允许范围";
    pub(crate) const PROCUREMENT_QUANTITY_SCOPE_OUT_OF_RANGE_PRECISION: &str =
        "采购数量超出允许范围或精度，请核对采购数量";
    pub(crate) const PROCUREMENT_QUANTITY_UNAVAILABLE: &str =
        "无法核对采购数量与销售需求，请核对已安排采购的数量";
    pub(crate) fn procurement_query_exceeded() -> Error {
        Error::ValidationError("供给关联采购超过查询上限，请收窄采购范围".into())
    }

    pub(crate) fn procurement_query_mismatch() -> Error {
        Error::ValidationError("采购授权查询模型不匹配".into())
    }

    pub(crate) fn procurement_query_required() -> Error {
        Error::ValidationError("采购供给影响查询上限必须在1至10000之间".into())
    }

    pub(crate) const PROCUREMENT_REASON_DISALLOWED: &str = "维持原采购的原因不能超过 500 字";
    pub(crate) const PROCUREMENT_REASON_NORMALIZE_REQUIRED_TEXT_REF: &str = "请填写维持原采购的原因";
    pub(crate) const PROCUREMENT_REASON_REQUIRED: &str = "采购变化原因不能为空";
    pub(crate) const PROCUREMENT_REASON_TOO_LONG: &str = "采购变化原因过长";
    pub(crate) const PROCUREMENT_REVISION_CHANGED: &str = "采购供给选源或版本已变化，请重新核对";
    pub(crate) const PROCUREMENT_REVISION_INVALID: &str = "采购已按新销售版本修改，请提交审批";
    pub(crate) const PROCUREMENT_REVISION_MISSING: &str = "采购正式分配缺少当前采购版本行";
    pub(crate) const PROCUREMENT_REVISION_OVERFLOW: &str = "采购版本号溢出";
    pub(crate) const PROCUREMENT_SAVE_CHANGED: &str = "采购变更保存必须使用独立的完整草稿提交";
    pub(crate) const PROCUREMENT_SCOPE_INVALID: &str = "采购专项报价配送范围数量不足";
    pub(crate) const PROCUREMENT_SOURCE_CHANGED: &str = "采购变更来源采购单不一致";
    pub(crate) const PROCUREMENT_SOURCE_CHANGED_MISSING: &str = "采购来源变更说明缺少必要信息，请核对后重试";
    pub(crate) const PROCUREMENT_SOURCE_HANDLE_CHANGED: &str = "采购来源变更已处理，请刷新后查看";
    pub(crate) const PROCUREMENT_SOURCE_INVALID: &str = "采购取消来源不是当前冻结提交";
    pub(crate) const PROCUREMENT_SOURCE_MISSING: &str = "采购来源缺少销售稳定行";
    pub(crate) fn procurement_source_not_found() -> Error {
        Error::NotFound("所选采购来源不存在，请刷新后重新选择".into())
    }

    pub(crate) const PROCUREMENT_SOURCE_TOO_LONG: &str = "采购来源信息过长";
    pub(crate) const PROCUREMENT_STATUS_MISSING: &str = "采购正式状态缺少当前版本指针";
    pub(crate) fn procurement_submission_blocked() -> Error {
        Error::BusinessLogicError("采购提交不属于当前采购单".into())
    }

    pub(crate) fn procurement_submission_changed() -> Error {
        Error::ConflictError("采购变更当前冻结提交不存在".into())
    }

    pub(crate) const PROCUREMENT_SUBMISSION_DISALLOWED: &str = "采购提交已冻结，不能直接作废采购单";
    pub(crate) const PROCUREMENT_SUBMISSION_INVALID: &str = "采购提交明细不属于当前提交";
    pub(crate) const PROCUREMENT_SUBMISSION_LINE_CHANGED_MISMATCH: &str = "采购变更当前冻结提交或明细不一致";
    pub(crate) const PROCUREMENT_SUBMISSION_MISMATCH: &str = "采购提交表头金额与冻结明细汇总不一致";
    pub(crate) const PROCUREMENT_SUBMISSION_MISSING: &str = "采购当前提交行缺少分配数量";
    pub(crate) const PROCUREMENT_SUBMISSION_OVERFLOW: &str = "采购提交序号溢出";
    pub(crate) const PROCUREMENT_TERMS_INVALID: &str = "采购供给条款已失效或当前数量不可供，请重新核对";
    pub(crate) const PROCUREMENT_TERMS_OWNER_MISMATCH: &str = "采购供给选源与当前条款或可供归属不一致";
    pub(crate) const PROCUREMENT_UNAVAILABLE: &str =
        "暂时无法核对本次采购操作，请重新提交；如仍失败，请联系支持人员";
    pub(crate) const PROCUREMENT_WAREHOUSE_DISALLOWED: &str = "非入仓采购不能指定目标仓库";
    pub(crate) const PROCUREMENT_WAREHOUSE_REQUIRED: &str = "入仓采购必须指定目标仓库";
    pub(crate) const PRODUCT_DUPLICATE: &str = "同一商品在改单中重复出现，请刷新后重试";
    pub(crate) const PRODUCT_FREIGHT_INVALID: &str = "该商品不是运费另计，无需标记";
    pub(crate) const PRODUCT_QUANTITY_REQUIRED: &str = "商品行数量不能为空";
    pub(crate) const PRODUCT_SERVICE_CURRENT_REVISION_REQUIRED: &str =
        "商品/服务行必须引用销售稳定行与当前版本行";
    pub(crate) const PRODUCT_SERVICE_DISALLOWED: &str = "卡券商品不能进入商品/服务采购建单路径";
    pub(crate) const PRODUCT_SERVICE_FEE_DISALLOWED: &str = "商品/服务行不得携带费用内容";
    pub(crate) const PRODUCT_SERVICE_INVALID: &str = "交付安排仅适用于商品/服务行，最多100个地址";
    pub(crate) const PRODUCT_SERVICE_LINE_INVALID: &str = "请填写商品或服务明细的名称";
    pub(crate) const PRODUCT_SERVICE_LINE_REQUIRED: &str = "商品或服务明细必须关联对应的销售确认明细行";
    pub(crate) const PRODUCT_SERVICE_MUST_BE_POSITIVE: &str = "商品/服务行分配数量必须为正";
    pub(crate) const PRODUCT_SERVICE_QUANTITY_DISALLOWED: &str = "商品/服务行分配数量不能为负";
    pub(crate) const PRODUCT_SERVICE_QUANTITY_MUST_BE_POSITIVE: &str = "商品/服务行数量必须为正";
    pub(crate) const PRODUCT_SERVICE_QUANTITY_REQUIRED: &str = "商品/服务行必须填写分配数量";
    pub(crate) const PRODUCT_SERVICE_REQUIRED: &str = "商品/服务版本行必须填写分配数量";
    pub(crate) const PRODUCT_SERVICE_REVISION_DISALLOWED: &str = "商品/服务版本行分配数量不能为负";
    pub(crate) const PRODUCT_SERVICE_REVISION_REQUIRED: &str =
        "商品/服务版本行必须引用销售稳定行与当前版本行";
    pub(crate) const PRODUCT_SERVICE_TAX_RATE_REQUIRED: &str = "商品/服务行进项税率不能为空";
    pub(crate) const PRODUCT_SERVICE_UNIT_PRICE_DISALLOWED: &str = "商品/服务行含税单价不能为负";
    pub(crate) const PRODUCT_SERVICE_UNIT_PRICE_REQUIRED: &str = "商品/服务行含税单价不能为空";
    pub(crate) const PRODUCT_SUPPLIER_INVALID: &str = "该商品已标记供应商不收运费";
    pub(crate) const PRODUCT_UNIT_PRICE_REQUIRED: &str = "商品行含税单价不能为空";
    pub(crate) const PURCHASE_LINE_DUPLICATE: &str = "本次采购明细包含重复销售行";
    pub(crate) const PURCHASE_ORDER_APPROVAL_SUBMISSION_REQUIRED: &str =
        "采购单必须走统一审批提交，禁止写入待财务审核";
    pub(crate) const PURCHASE_ORDER_CANCEL_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购变更单可以撤回审批";
    pub(crate) const PURCHASE_ORDER_DRAFT_MISSING: &str = "采购单缺少当前草稿提交";
    pub(crate) fn purchase_order_draft_submission_missing() -> Error {
        Error::BusinessLogicError("采购单缺少草稿提交".into())
    }

    pub(crate) const PURCHASE_ORDER_EFFECTIVE_REVISION_DISALLOWED: &str = "采购单没有生效版本，不能发起变更";
    pub(crate) const PURCHASE_ORDER_ENSURE_DRAFT_REQUIRES_DRAFT: &str = "只有草稿状态的采购单可以编辑";
    pub(crate) const PURCHASE_ORDER_FULFILLMENT_INVALID: &str = "当前采购单不属于入仓履约";
    pub(crate) const PURCHASE_ORDER_INVALID: &str = "采购单未指定责任人，请先补齐后再继续履约";
    pub(crate) fn purchase_order_not_found() -> Error {
        Error::NotFound("原采购单不存在".into())
    }

    pub(crate) fn purchase_order_not_found_or_inaccessible() -> Error {
        Error::NotFound("采购单不存在或无权操作".into())
    }

    pub(crate) const PURCHASE_ORDER_PROCUREMENT_CURRENT_REVISION_MISSING: &str =
        "采购当前版本行缺少销售稳定行";
    pub(crate) const PURCHASE_ORDER_PURCHASE_ORDER_REQUIRED: &str = "采购单责任人不能为空";
    pub(crate) const PURCHASE_ORDER_PURCHASE_ORDER_TOO_LONG: &str = "采购单责任人过长";
    pub(crate) const PURCHASE_ORDER_REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购变更单可以驳回";
    pub(crate) const PURCHASE_ORDER_REQUIRED: &str = "采购单号不能为空";
    pub(crate) const PURCHASE_ORDER_RESTORE_INVALID: &str = "采购单不是可恢复草稿的审批提交";
    pub(crate) const PURCHASE_ORDER_RESTRICTED: &str = "采购单号只能分配一次";
    pub(crate) fn purchase_order_revision_changed() -> Error {
        Error::ConflictError("采购单取消版本已变化".into())
    }

    pub(crate) fn purchase_order_source_not_found() -> Error {
        Error::NotFound("采购单取消来源提交不存在".into())
    }

    pub(crate) const PURCHASE_ORDER_SUBMISSION_INVALID: &str = "采购单已经挂接当前提交";
    pub(crate) const PURCHASE_ORDER_SUBMISSION_MISSING: &str = "采购单缺少待生效提交";
    pub(crate) const PURCHASE_ORDER_TAX_RATE_REQUIRED: &str =
        "专项采购单价及税率必须等于原始报价，禁止任意覆盖";
    pub(crate) const PURCHASE_ORDER_TOO_LONG: &str = "采购单号过长";
    pub(crate) const PURCHASE_ORDER_VOID_ALREADY_VOIDED: &str = "采购单已作废，当前请求没有匹配的作废收据";
    pub(crate) const PURCHASE_ORDER_VOID_NOT_FOUND: &str = "采购单不存在或不可作废";
    pub(crate) const PURCHASE_ORDER_WAREHOUSE_INVALID: &str = "采购单未指定目标仓库，请先补齐后再生效";
    pub(crate) const PURCHASE_SUBMISSION_NORMALIZE_REQUIRED_TEXT: &str = "审核人标识过长";
    pub(crate) const QUANTITY_DISALLOWED: &str = "分配数量不能为负";
    pub(crate) const QUANTITY_MUST_BE_POSITIVE: &str = "本次分配数量必须大于 0";
    pub(crate) const QUANTITY_SCOPE_INVALID: &str = "本次分配数量格式无效或超出允许范围，请检查数量";
    pub(crate) const QUANTITY_SCOPE_OUT_OF_RANGE: &str = "交付数量合计超出范围";
    pub(crate) fn quantity_update_conflict() -> Error {
        Error::ConflictError("可分配供给数量已更新，请刷新后重试".into())
    }

    pub(crate) const RATIO_DISALLOWED: &str = "先款门槛比例不能为负";
    pub(crate) const REASON_EXCEEDED: &str = "原因不超过 200 字";
    pub(crate) const REASON_REQUIRED: &str = "驳回原因代码不能为空";
    pub(crate) const REASON_TOO_LONG: &str = "驳回原因代码过长";
    pub(crate) const RECEIVING_ADDRESS_INVALID: &str = "交付安排须填写有效收货人、电话、地址和正数数量";
    pub(crate) const RECORD_FAILED: &str = "原操作记录异常，请刷新后核对当前单据状态";
    pub(crate) const RECORD_REVIEW_NORMALIZE_REQUIRED_TEXT: &str = "审核人不能为空";
    pub(crate) const RECORD_REVIEW_REQUIRES_ELIGIBLE_STATE: &str = "只有待审核的提交才能记录审核结论";
    pub(crate) const REFUND_AMOUNT_REQUIRED: &str = "退款与留抵金额合计必须等于本次待处理金额";
    pub(crate) const REJECT_APPROVAL_REQUIRES_PENDING_APPROVAL: &str = "只有审批中的采购单可以驳回";
    pub(crate) fn resolve_all_procurement_draft_required() -> Error {
        Error::ValidationError("采购草稿行补丁必须覆盖全部当前草稿行".into())
    }

    pub(crate) const REVISION_ID_FOR_CHANGE_REQUIRES_EFFECTIVE_ORDER: &str =
        "只有已生效或部分执行的采购单可以发起变更";
    pub(crate) const REVISION_START_REQUIRED: &str = "版本号必须从 1 开始";
    pub(crate) const ROLLUP_BY_STABLE_KEY_QUANTITY_SCOPE_OUT_OF_RANGE: &str = "累计数量超出范围";
    pub(crate) const SALES_ORDER_ADDRESS_INVALID: &str = "销售单未指定交付地址，请先补齐销售交付要求";
    pub(crate) const SALES_ORDER_AMOUNT_CHANGED: &str = "关联销售单或调整金额已变化，请重新核对处置方案";
    pub(crate) fn sales_order_current_revision_missing() -> Error {
        Error::BusinessLogicError("销售单缺少当前版本，无法计算采购剩余量".into())
    }

    pub(crate) const SALES_ORDER_CURRENT_REVISION_NOT_FOUND: &str =
        "销售单当前版本不存在，无法计算采购剩余量";
    pub(crate) const SALES_ORDER_CURRENT_REVISION_PROCUREMENT_NOT_FOUND_UNAVAILABLE: &str =
        "销售单当前版本不存在，无法预判采购影响";
    pub(crate) const SALES_ORDER_LINE_ID_INVALID: &str = "销售行不能为空";
    pub(crate) const SALES_ORDER_PRODUCT_MISSING: &str = "销售单中商品缺少类型信息，请核对商品档案";
    pub(crate) const SCOPE_PROCUREMENT_INVALID: &str = "专项报价剩余配送范围不足本次入仓采购需求";
    pub(crate) const SELECTION_PROCUREMENT_NORMALIZE_REQUIRED_TEXT: &str = "请选择采购来源";
    pub(crate) const SETTLEMENT_MISSING: &str = "周期结算缺少预计交付日";
    pub(crate) const SETTLEMENT_NAME_TOO_LONG: &str = "我方结算主体名称过长";
    pub(crate) const SHIPPING_ADDRESS_QUANTITY_INVALID: &str = "同一收货地址请合并填写数量";
    pub(crate) const SKU_FEE_DISALLOWED: &str = "物流费用行不得引用 SKU";
    pub(crate) fn sku_procurement_changed() -> Error {
        Error::BusinessLogicError("采购变更商品行SKU与销售当前版本不一致，不能刷新采购来源".into())
    }

    pub(crate) fn sku_procurement_mismatch() -> Error {
        Error::BusinessLogicError("采购选中供给与来源SKU不一致".into())
    }

    pub(crate) const SKU_PROCUREMENT_MISSING: &str = "采购来源缺少SKU";
    pub(crate) const SKU_PROCUREMENT_SOURCE_CHANGED_DISALLOWED: &str =
        "采购来源行或SKU版本已变化，不能继承正式选源";
    pub(crate) const SKU_PROCUREMENT_SOURCE_MISSING: &str = "采购来源缺少SKU版本";
    pub(crate) const SKU_PRODUCT_REQUIRED: &str = "商品/服务行必须引用 SKU";
    pub(crate) const SKU_SALES_ORDER_NOT_FOUND: &str = "销售单中商品 SKU 所属商品不存在，请核对商品档案";
    pub(crate) const SKU_SALES_ORDER_PRODUCT_NOT_FOUND: &str = "销售单中的商品 SKU 不存在，请刷新后核对";
    pub(crate) const SOURCE_REVISION_MISSING: &str = "来源正式销售版本缺少我方结算主体名称";
    pub(crate) const START_APPROVAL_REQUIRES_DRAFT: &str = "只有草稿状态的采购变更单可以提交审批";
    pub(crate) const SUBMISSION_DISALLOWED: &str = "已通过的提交不得标记失效";
    pub(crate) const SUBMISSION_ID_FOR_FORMALIZATION_REQUIRES_PENDING_APPROVAL: &str =
        "只有审批中的采购单可以正式化";
    pub(crate) const SUBMISSION_INVALID: &str = "提交已审核或已失效，请勿重复生效";
    pub(crate) const SUBMISSION_REQUIRED: &str = "提交人不能为空";
    pub(crate) const SUBMISSION_REQUIRED_DISALLOWED: &str = "生效提交必须是当前冻结提交，不得使用历史提交";
    pub(crate) const SUBMISSION_TOO_LONG: &str = "提交人标识过长";
    pub(crate) const SUBMISSION_VALIDATION_INVALID: &str = "提交校验标识格式无效，请刷新页面后重试";
    pub(crate) const SUBMIT_REQUIRES_DRAFT: &str = "只有草稿状态的提交可以提交复核";
    pub(crate) fn supplier_configuration_not_configured() -> Error {
        Error::BusinessLogicError("供应商尚未配置商务结算资料，请补齐后再创建采购单".into())
    }

    pub(crate) const SUPPLIER_FREIGHT_NORMALIZE_REQUIRED_TEXT: &str = "请填写供应商不收运费的原因";
    pub(crate) const SUPPLIER_NAME_REQUIRED: &str = "供应商名称不能为空";
    pub(crate) const SUPPLIER_NAME_TOO_LONG: &str = "供应商名称过长";
    pub(crate) fn supplier_not_found() -> Error {
        Error::NotFound("供应商不存在".into())
    }

    pub(crate) fn supplier_quantity_disallowed() -> Error {
        Error::BusinessLogicError("供应商可供数量不能为负".into())
    }

    pub(crate) const SUPPLIER_SUBMISSION_INVALID: &str = "请填写供应商确认凭证后提交";
    pub(crate) const TAX_RATE_DISALLOWED: &str = "进项税率不能为负";
    pub(crate) const TERMS_PROCUREMENT_DISALLOWED: &str = "该供给未提供集采条款，不能按集采采购";
    pub(crate) const TERMS_REQUIRED: &str = "专项报价必须按冻结专项条款重验，不得采用通用供给价格";
    pub(crate) fn update_revision_conflict() -> Error {
        Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
    }

    pub(crate) const VALIDATE_ADDRESSES_PROCUREMENT_ADDRESS_INVALID: &str = "采购专项报价每行最多100地址";
    pub(crate) const VALIDATE_ADDRESSES_PROCUREMENT_QUANTITY_INVALID: &str = "采购专项报价配送身份或数量非法";
    pub(crate) const VALIDATE_CHANGE_EXPENSES_FEE_DISALLOWED: &str =
        "费用类别不能修改；需要其他类别请移除本行后另建费用采购单";
    pub(crate) const VALIDATE_ITEM_SERVICE_LINE_PRODUCT_SERVICE_INVALID: &str =
        "请填写商品或服务明细的计量单位";
    pub(crate) const VALIDATE_ITEM_SERVICE_LINE_PRODUCT_SERVICE_REQUIRED: &str = "商品/服务行数量不能为空";
    pub(crate) const VALIDATION_CHANGED: &str = "变更目标校验信息不能为空";
    pub(crate) const VALIDATION_CHANGED_TOO_LONG: &str = "变更目标校验信息过长";
    pub(crate) const VOID_PURCHASE_ORDER_ALREADY_VOIDED: &str = "已完成或已作废采购单不能变更责任人";
    pub(crate) const VOID_REQUIRES_PENDING_APPROVAL: &str =
        "只有草稿状态的采购变更单可以作废，审批中请先撤回";
    pub(crate) const WAREHOUSE_FULFILLMENT_DISALLOWED: &str =
        "仓库履约采购只登记入库目标仓，不得携带客户地址";
    pub(crate) const WAREHOUSE_FULFILLMENT_RECEIVING_DISALLOWED: &str = "非仓库履约不能指定目标收货仓";
    pub(crate) const WAREHOUSE_FULFILLMENT_REQUIRED: &str = "仓库履约必须先选择目标收货仓";
    pub(crate) const WAREHOUSE_INVALID: &str = "目标仓库未设置所在地区，请先维护仓库资料";

    pub(crate) const PURCHASE_CHANGE_COUNT_OUT_OF_RANGE: &str = "采购变更总数超限";

    pub(crate) fn change_submission_header_amount_unbalanced(submission_no: &str) -> String {
        format!("变更提交表头含税金额、不含税金额与税额不平衡（{submission_no}）")
    }

    pub(crate) const PURCHASE_HEADER_AMOUNT_UNBALANCED: &str =
        "采购单表头含税金额、不含税金额与税额不平衡，请核对后重试";

    pub(crate) fn submission_header_amount_unbalanced(submission_no: &str) -> String {
        format!("提交单表头含税金额、不含税金额与税额不平衡（{submission_no}）")
    }
}
