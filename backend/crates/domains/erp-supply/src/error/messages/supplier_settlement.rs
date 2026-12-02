use crate::Error;

pub(crate) const AMOUNT_SETTLEMENT_MISMATCH: &str =
    "存在已接受差异与确认时的双方金额不一致的结算明细，请重新核对金额";
pub(crate) const ASSIGNEE_INVALID: &str = "目标已是当前差异处理人，无需改派";
pub(crate) const ASSIGNEE_REQUIRED: &str = "处理人不能为空";
pub(crate) const ASSIGNEE_TOO_LONG: &str = "处理人过长";
pub(crate) const BATCH_NORMALIZE_REQUIRED_TEXT: &str = "外部账单证据引用不能为空";
pub(crate) const CLOSE_HANDLE_ALREADY_CLOSED: &str = "已补偿或已关闭差异必须填写处理结果";
pub(crate) const CLOSE_REQUIRED: &str = "已补偿或无需调整关闭必须提供正式证据引用";
pub(crate) fn command_blocked() -> Error {
    Error::BusinessLogicError("差异决定引用了尚未通过补证命令登记的证据".into())
}

pub(crate) fn command_settlement_order_blocked() -> Error {
    Error::BusinessLogicError("差异不属于命令指定的结算单".into())
}

pub(crate) const COMPONENTS_NORMALIZE_REQUIRED_TEXT: &str = "取消证据引用过长";
pub(crate) const DATA_EVIDENCE_REFERENCE_IDS_LEN_INVALID: &str = "补证必须包含 1-20 个证据引用";
pub(crate) const DRAFT_STATUS_RESTRICTED: &str = "驳回复核只能退回草稿或有差异状态";
pub(crate) fn ensure_current_subject_and_resolved_differences_settlement_mismatch() -> Error {
    Error::ConflictError("结算主题摘要与当前差异结论不一致，请刷新后重试".into())
}

pub(crate) const ENSURE_RESOLVED_SUBJECT_SETTLEMENT_MISMATCH: &str = "结算主题摘要与当前差异结论不一致";
pub(crate) const ERP_AMOUNT_FEE_REQUIRED_MUST_EQUAL: &str = "ERP 金额必须逐项等于订单加费用减退款";
pub(crate) const ERP_AMOUNT_REQUIRED: &str = "ERP 计算金额必须等于订单金额加运费加服务费减退款金额";
pub(crate) const EVIDENCE_NORMALIZE_REQUIRED_TEXT: &str = "补证人不能为空";
pub(crate) const FROM_OPTIONAL_NORMALIZE_REQUIRED_TEXT: &str = "取消证据引用不能为空";
pub(crate) const FULFILLMENT_LINE_SETTLEMENT_BLOCKED: &str =
    "所选履约明细在结算周期内没有完成、取消或退款记录，请核对后重试";
pub(crate) const FULFILLMENT_LINE_SUPPLIER_BLOCKED: &str = "所选履约明细不属于当前供应商订单，请核对后重试";
pub(crate) const FULFILLMENT_LINE_SUPPLIER_MISSING: &str = "履约明细缺少供应商订单头";
pub(crate) const HANDLE_RESULT_DISALLOWED: &str = "待处理差异不得填写处理结果";
pub(crate) const HANDLE_RESULT_REQUIRED: &str = "处理结果、处理人与处理时间必须同时提供或同时省略";
pub(crate) const HANDLE_RESULT_TOO_LONG: &str = "处理结果过长";
pub(crate) const HANDLER_DISALLOWED: &str = "经办人与复核人不得相同";
pub(crate) const HANDOVER_OWNER_REQUIRED: &str = "目标对账负责人不能为空";
pub(crate) const HANDOVER_OWNER_TOO_LONG: &str = "目标对账负责人过长";
pub(crate) const LINE_SETTLEMENT_ORDER_INVALID: &str = "待复核的明细中有不属于本结算单的项目，请核对明细归属";
pub(crate) fn maintenance_owner_invalid() -> Error {
    Error::ValidationError("请先维护对账负责人的有效主属组织".into())
}

pub(crate) const MARK_HAS_DIFFERENCE_SETTLEMENT_STATUS_INVALID: &str = "当前结算状态禁止登记差异结论";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "刷新截止策略不能为空";
pub(crate) const NORMALIZE_OWNERSHIP_ASSIGNEE_REQUIRED: &str = "差异处理人不能为空";
pub(crate) const NORMALIZE_OWNERSHIP_ASSIGNEE_TOO_LONG: &str = "差异处理人过长";
pub(crate) const NORMALIZE_REFERENCES_SOURCE_REQUIRED: &str = "来源证据引用不能为空";
pub(crate) const ORDER_NO_REQUIRED: &str = "外部账单号不能为空";
pub(crate) const ORDER_NO_REVISION_REQUIRED: &str = "外部账单号与版本必须同时提供或同时省略";
pub(crate) const ORDER_NO_TOO_LONG: &str = "外部账单号过长";
pub(crate) const ORGANIZATION_DISALLOWED: &str = "业务组织不能使用公司根";
pub(crate) const ORGANIZATION_REQUIRED: &str = "业务组织不能为空";
pub(crate) const ORGANIZATION_TOO_LONG: &str = "业务组织过长";
pub(crate) const OWNER_INVALID: &str = "目标已是当前对账负责人，无需交接";
pub(crate) const OWNER_ORGANIZATION_MISSING: &str = "对账负责人缺少有效业务组织";
pub(crate) const OWNER_REQUIRED: &str = "对账负责人不能为空";
pub(crate) const OWNER_TOO_LONG: &str = "对账负责人过长";
pub(crate) const PARSE_REASON_REQUIRED: &str = "驳回原因代码不能为空";
pub(crate) const PARSE_REASON_RESTRICTED: &str = "驳回原因代码只能包含大写字母、数字、下划线、连字符或点";
pub(crate) fn parsed_reject_reason_reason_required() -> Error {
    Error::ValidationError("驳回必须携带原因代码".into())
}

pub(crate) const PAYABLE_ACCOUNT_REQUIRED: &str = "确认时必须提供应付账户";
pub(crate) fn prepare_difference_evidence_settlement_status_blocked() -> Error {
    Error::BusinessLogicError("当前结算状态禁止追加差异补证".into())
}

pub(crate) fn prepare_void_with_requires_draft() -> Error {
    Error::BusinessLogicError("只有经办人可以作废尚未提交复核的结算草稿".into())
}

pub(crate) const REASON_BUNDLE_INVALID: &str = "差异结论与原因代码组合不受支持";
pub(crate) const REASON_DISALLOWED: &str = "差异结论的原因与证据引用合计不能超过512字节";
pub(crate) const REASON_DISALLOWED_EXCEEDED: &str = "驳回原因代码长度不能超过64";
pub(crate) const REASON_REQUIRED: &str = "原因代码必须为1-64个字符";
pub(crate) const REASON_RESTRICTED: &str = "原因代码只能包含大写字母、数字、下划线、连字符或点";
pub(crate) const REASSIGN_DIFFERENCE_HANDLER_ASSIGNEE_REQUIRED: &str = "目标差异处理人不能为空";
pub(crate) const REASSIGN_DIFFERENCE_HANDLER_ASSIGNEE_TOO_LONG: &str = "目标差异处理人过长";
pub(crate) const RECORD_REVIEW_NORMALIZE_REQUIRED_TEXT: &str = "复核人不能为空";
pub(crate) const REFUND_MISSING: &str = "退款分配缺少正式退款头";
pub(crate) const REVIEW_NORMALIZE_REQUIRED_TEXT: &str = "复核人过长";
pub(crate) const REVISION_REQUIRED: &str = "刷新截止策略版本不能为空";
pub(crate) const REVISION_TOO_LONG: &str = "刷新截止策略版本过长";
pub(crate) const SAFE_COMMAND_ID_ERROR: &str = "操作标识包含不支持的字符";
pub(crate) const SELECTION_SETTLEMENT_INVALID: &str = "选择接受的差异不属于本次结算明细，请重新核对";
pub(crate) fn settlement_changed() -> Error {
    Error::ConflictError("结算主题或刷新截止策略已变化，请刷新后重试".into())
}

pub(crate) const SETTLEMENT_END_DISALLOWED: &str = "结算期间结束不得早于开始";
pub(crate) fn settlement_end_start_disallowed() -> Error {
    Error::ValidationError("结算期间结束不得早于开始".into())
}

pub(crate) fn settlement_handler_disallowed() -> Error {
    Error::Forbidden(REVIEWER_MUST_DIFFER_FROM_PREPARER.into())
}

pub(crate) const SETTLEMENT_INVALID: &str = "结算差异已有正式结论";
pub(crate) const SETTLEMENT_LINE_DUPLICATE: &str = "待复核的结算明细有重复项目，请核对后去除重复项";
pub(crate) const SETTLEMENT_LINE_MUST_BE_POSITIVE: &str = "结算明细数量必须大于零";
pub(crate) fn settlement_line_not_found() -> Error {
    Error::NotFound("结算差异所属明细不存在".into())
}

pub(crate) const SETTLEMENT_MISMATCH: &str = "结算主题或刷新截止策略不一致";
pub(crate) fn settlement_not_found() -> Error {
    Error::NotFound("结算差异不存在".into())
}

pub(crate) fn settlement_object_invalid() -> Error {
    Error::ValidationError("结算对象动作不受支持".into())
}

pub(crate) fn settlement_order_create_mismatch() -> Error {
    Error::ConflictError("本次结算单创建内容与之前提交的不一致，请先查看原创建结果".into())
}

pub(crate) fn settlement_order_line_blocked() -> Error {
    Error::BusinessLogicError("结算单没有冻结明细".into())
}

pub(crate) const SETTLEMENT_ORDER_LINE_INVALID: &str = "结算单没有冻结明细";
pub(crate) fn settlement_order_not_found_or_inaccessible() -> Error {
    Error::NotFound("结算单不存在或无权访问".into())
}

pub(crate) fn settlement_order_organization_missing() -> Error {
    Error::ValidationError("结算单缺少有效内部组织，禁止写入公司根".into())
}

pub(crate) const SETTLEMENT_ORDER_RECORD_INVALID: &str = "仅待复核结算单可以记录正式决定";
pub(crate) const SETTLEMENT_ORDER_REQUIRED: &str = "结算单号不能为空";
pub(crate) fn settlement_order_source_changed() -> Error {
    Error::ConflictError("结算单来源数据已变化，请刷新详情并重新核对结算明细".into())
}

pub(crate) fn settlement_order_source_conflict() -> Error {
    Error::ConflictError("结算单或来源数据已更新，请刷新后重新核对结算明细".into())
}

pub(crate) fn settlement_order_status_changed() -> Error {
    Error::ConflictError("结算单责任或状态已变化，请刷新后重试".into())
}

pub(crate) const SETTLEMENT_ORDER_TOO_LONG: &str = "结算单号过长";
pub(crate) const SETTLEMENT_ORDER_VOID_RESTRICTED: &str = "已确认结算单只能作废";
pub(crate) fn settlement_reason_disallowed() -> Error {
    Error::ValidationError("确认结算不得携带驳回原因代码".into())
}

pub(crate) const SETTLEMENT_REASON_INVALID: &str = "结算驳回原因代码不受支持";
pub(crate) const SETTLEMENT_REQUIRED: &str = "结算期间策略不能为空";
pub(crate) fn settlement_revision_changed() -> Error {
    Error::ConflictError("结算差异版本已变化，请刷新后重试".into())
}

pub(crate) const SETTLEMENT_REVISION_MISMATCH: &str = "结算差异版本不一致";
pub(crate) const SETTLEMENT_REVISION_REQUIRED: &str = "结算期间策略版本不能为空";
pub(crate) const SETTLEMENT_REVISION_TOO_LONG: &str = "结算期间策略版本过长";
pub(crate) fn settlement_settlement_order_conflict() -> Error {
    Error::ConflictError("结算差异已不属于当前结算单".into())
}

pub(crate) fn settlement_source_missing() -> Error {
    Error::BusinessLogicError("当前结算期间规则缺少完整对账来源，请先补充对账数据后再试".into())
}

pub(crate) fn settlement_status_blocked() -> Error {
    Error::BusinessLogicError("当前结算状态禁止处理差异".into())
}

pub(crate) const SETTLEMENT_STATUS_DISALLOWED: &str = "当前结算状态不允许提交复核";
pub(crate) const SETTLEMENT_STATUS_INVALID: &str = "当前结算状态禁止作废草稿";
pub(crate) const SETTLEMENT_TAX_AMOUNT_MUST_EQUAL: &str = "结算成本差额不满足含税等于不含税加税额";
pub(crate) const SETTLEMENT_TIME_UNSUPPORTED: &str = "当前结算期间规则仅支持北京时间";
pub(crate) const SETTLEMENT_TOO_LONG: &str = "结算期间策略时区过长";
pub(crate) const SOURCE_END_DISALLOWED: &str = "来源证据期间结束不得早于开始";
pub(crate) const SOURCE_INVALID: &str = "来源证据行至少包含一个正式证据引用";
pub(crate) const SOURCE_QUANTITY_INVALID: &str = "来源证据引用数量超限";
pub(crate) const SOURCE_QUANTITY_MUST_BE_POSITIVE: &str = "来源证据行数量必须大于零";
pub(crate) const SOURCE_RECORD_REQUIRED: &str = "来源证据记录人不能为空";
pub(crate) const SOURCE_RECORD_TOO_LONG: &str = "来源证据记录人过长";
pub(crate) const SOURCE_REQUIRED: &str = "来源对账摘要必须是64位十六进制值";
pub(crate) const SOURCE_REVISION_MUST_BE_POSITIVE: &str = "来源版本必须大于零";
pub(crate) const SOURCE_SETTLEMENT_INVALID: &str = "所选对账来源中没有可结算的明细行，请核对后重试";
pub(crate) const SOURCE_SUBMISSION_CONFLICT: &str = "同一对账来源提交编号已用于其他操作，请刷新后重试";
pub(crate) const SOURCE_SUBMISSION_REQUIRED: &str = "来源对账提交编号不能为空";
pub(crate) const SOURCE_SUBMISSION_TOO_LONG: &str = "来源对账提交编号过长";
pub(crate) const SOURCE_SUPPLIER_BLOCKED: &str = "来源证据包含其他供应商的订单";
pub(crate) const SOURCE_SUPPLIER_DUPLICATE: &str = "来源证据不得重复同一供应商履约明细";
pub(crate) const SOURCE_SUPPLIER_LINE_DUPLICATE: &str = "来源证据不得重复同一供应商订单明细";
pub(crate) const SOURCE_TOO_LONG: &str = "来源证据引用过长";
pub(crate) fn staff_selection_disallowed() -> Error {
    Error::ValidationError("人员筛选请选择具体人员，不能填写当前账号简称".into())
}

pub(crate) fn start_end_disallowed() -> Error {
    Error::ValidationError("期间开始不得晚于期间结束".into())
}

pub(crate) fn submission_number_conflict() -> Error {
    Error::ConflictError("同一补证提交编号已用于其他操作，请刷新后重试".into())
}

pub(crate) const SUBMISSION_NUMBER_REQUIRED: &str = "补证提交编号不能为空";
pub(crate) const SUBMISSION_NUMBER_TOO_LONG: &str = "补证提交编号过长";
pub(crate) const SUBMISSION_SETTLEMENT_INVALID: &str = "存在未解决差异，禁止提交或确认结算";
pub(crate) const SUBMISSION_SUPPLIER_REQUIRED: &str = "提交复核与确认必须使用供应商结算强类型领域命令";
pub(crate) const SUPPLIER_FULFILLMENT_LINE_NOT_FOUND: &str = "供应商履约明细不存在";
pub(crate) const SUPPLIER_FULFILLMENT_NOT_FOUND: &str = "当前供应商没有可核验的供应商履约订单";
pub(crate) const SUPPLIER_INVALID: &str = "供应商账单身份未完整冻结";
pub(crate) const SUPPLIER_NOT_FOUND: &str = "供应商订单不存在";
pub(crate) const SUPPLIER_SETTLEMENT_NORMALIZE_REQUIRED_TEXT: &str = "刷新截止策略过长";
pub(crate) const EXTERNAL_BILL_EVIDENCE_REFERENCE_TOO_LONG: &str = "外部账单证据引用过长";
pub(crate) const EVIDENCE_SUBMITTER_TOO_LONG: &str = "补证人过长";
pub(crate) fn supplier_settlement_not_found() -> Error {
    Error::NotFound("供应商结算差异不存在".into())
}

pub(crate) const SUPPLIER_SETTLEMENT_ORDER_DISALLOWED: &str =
    "供应商结算单当前状态不允许更新来源明细，请先核对单据状态";
pub(crate) fn supplier_settlement_order_invalid() -> Error {
    Error::ValidationError("请通过新建供应商结算单办理草稿登记".into())
}

pub(crate) const SUPPLIER_SETTLEMENT_ORDER_MISMATCH: &str = "供应商结算单版本不一致";
pub(crate) fn supplier_settlement_order_not_found() -> Error {
    Error::NotFound("供应商结算单不存在".into())
}

pub(crate) const SUPPLIER_SETTLEMENT_REVISION_REQUIRED: &str = "外部账单版本不能为空";
pub(crate) const SUPPLIER_SETTLEMENT_REVISION_TOO_LONG: &str = "外部账单版本过长";
pub(crate) const SUPPLIER_SETTLEMENT_SETTLEMENT_REQUIRED: &str = "结算期间策略时区不能为空";
pub(crate) const SUPPLIER_SETTLEMENT_SETTLEMENT_TOO_LONG: &str = "结算期间策略过长";
pub(crate) const SUPPLIER_SETTLEMENT_SOURCE_INVALID: &str = "来源证据行至少包含一种正式事实";
pub(crate) const SUPPLIER_SETTLEMENT_SOURCE_REQUIRED: &str = "来源证据行数必须在 1-1000 之间";
pub(crate) fn supplier_source_missing() -> Error {
    Error::BusinessLogicError("当前供应商与期间缺少完整对账来源，请先补充对账数据后再试".into())
}

pub(crate) const SUPPLIER_SOURCE_NOT_FOUND: &str = "当前供应商与期间没有完整对账来源，请先补充对账数据";
pub(crate) const TIME_REQUIRED: &str = "取消发生时间与取消证据引用必须同时提供或同时省略";
pub(crate) const TIME_SETTLEMENT_INVALID: &str = "取消补证发生时间不在结算期间";
pub(crate) const UPDATE_HANDLE_RESULT_REQUIRED: &str = "处理结果不能为空";
pub(crate) const UPDATE_SUBJECT_HASH_SETTLEMENT_STATUS_INVALID: &str = "当前结算状态禁止改变复核主题";
pub(crate) const VALIDATION_REQUIRED: &str = "补证校验摘要必须是64位十六进制值";
pub(crate) const VALUE_LEN_CHARS_INVALID: &str = "证据引用必须非空、长度不超过128且不得包含分隔符";
pub(crate) const VALUES_LEN_INVALID: &str = "证据引用最多20项";
pub(crate) const VOID_SETTLEMENT_ORDER_ALREADY_VOIDED: &str = "已作废结算单不可再变更状态";

// 结算单操作及复核阻断。
pub(crate) const REVIEWER_NOT_ELIGIBLE: &str = "当前账号不具备该任务的财务角色或组织数据范围";
pub(crate) const REVIEWER_MUST_DIFFER_FROM_PREPARER: &str = "结算经办人不得复核自己的结算单";
pub(crate) const REVIEW_TASK_ASSIGNED_ELSEWHERE: &str = "该复核任务当前由其他账号负责";
pub(crate) const STATEMENT_NOT_EDITABLE: &str = "当前结算状态不允许刷新、补证或处理差异";
pub(crate) const APPEND_EVIDENCE_FORBIDDEN: &str = "当前账号无权追加证据";
pub(crate) const CURRENT_DIFFERENCE_HANDLER_REQUIRED: &str = "该动作仅允许当前差异处理人执行";
pub(crate) const STATEMENT_ACTION_FORBIDDEN: &str = "当前账号无权执行该动作";
pub(crate) const SUBMIT_REVIEW_FORBIDDEN: &str = "当前账号无权提交财务复核";
pub(crate) const PENDING_DIFFERENCES_BLOCK_REVIEW: &str = "存在未处理差异，禁止提交财务复核";

pub(crate) const ORDER_AMOUNT_NEGATIVE: &str = "订单金额不得为负";
pub(crate) const FREIGHT_AMOUNT_NEGATIVE: &str = "运费金额不得为负";
pub(crate) const SERVICE_FEE_NEGATIVE: &str = "服务费金额不得为负";
pub(crate) const REFUND_AMOUNT_NEGATIVE: &str = "退款金额不得为负";
pub(crate) const ERP_GROSS_NEGATIVE: &str = "ERP 计算金额不得为负";
pub(crate) const ERP_NET_NEGATIVE: &str = "ERP 计算不含税金额不得为负";
pub(crate) const ERP_TAX_NEGATIVE: &str = "ERP 计算税额不得为负";
pub(crate) const SUPPLIER_GROSS_NEGATIVE: &str = "供应商账单金额不得为负";
pub(crate) const SUPPLIER_NET_NEGATIVE: &str = "供应商账单不含税金额不得为负";
pub(crate) const SUPPLIER_TAX_NEGATIVE: &str = "供应商账单税额不得为负";
pub(crate) const ERP_AMOUNT_COMPONENTS_INVALID: &str = "ERP 计算金额必须等于不含税金额加税额";
pub(crate) const SUPPLIER_AMOUNT_COMPONENTS_INVALID: &str = "供应商账单金额必须等于不含税金额加税额";

pub(crate) const ERP_SETTLEMENT_AMOUNT_NEGATIVE: &str = "ERP 结算金额不得为负";

pub(crate) const SUPPLIER_SETTLEMENT_AMOUNT_NEGATIVE: &str = "供应商结算金额不得为负";
