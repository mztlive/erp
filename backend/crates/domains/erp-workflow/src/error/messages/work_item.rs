use crate::Error;

pub(crate) const ABANDON_REWORK_NORMALIZE_REQUIRED_TEXT: &str = "放弃说明不能为空";
pub(crate) const ACTOR_REQUIRED: &str = "财务责任规则操作人不能为空";
pub(crate) const ACTOR_TOO_LONG: &str = "财务责任规则操作人过长";
pub(crate) fn apply_abandon_rework_task_revision_changed() -> Error {
    Error::ConflictError("任务版本已变化，请刷新后重试".into())
}

pub(crate) fn approval_document_route_unmapped() -> Error {
    Error::ValidationError("APPROVAL_DOCUMENT_ROUTE_UNMAPPED".into())
}

pub(crate) const APPROVAL_GENERIC_WORK_ITEM_MUTATION_FORBIDDEN: &str =
    "APPROVAL_GENERIC_WORK_ITEM_MUTATION_FORBIDDEN";
pub(crate) fn approval_instance_not_found_or_inaccessible() -> Error {
    Error::NotFound("审批实例不存在或无权访问".into())
}

pub(crate) fn approval_mismatch() -> Error {
    Error::ValidationError("本人审批授权模型不匹配".into())
}

pub(crate) fn approval_pagination_missing() -> Error {
    Error::Internal("本人审批分页分支缺失".into())
}

pub(crate) fn approval_query_missing() -> Error {
    Error::Internal("本人审批查询缺少分页分支".into())
}

pub(crate) fn approval_task_disallowed() -> Error {
    Error::Forbidden("单据审批任务不得通过通用责任入口改派".into())
}

pub(crate) fn approval_task_mismatch() -> Error {
    Error::Forbidden("审批任务责任链不匹配".into())
}

pub(crate) const APPROVAL_TASK_NODE_INVALID: &str = "审批任务不属于当前节点执行";
pub(crate) const APPROVAL_TASK_NODE_MISSING: &str = "单据审批任务缺少节点执行引用";
pub(crate) const APPROVAL_TASK_REQUIRED: &str = "单据审批任务必须使用专用构造路径";
pub(crate) const APPROVAL_TASK_TOO_LONG: &str = "审批任务责任人过长";
pub(crate) const ASSIGN_TO_NORMALIZE_REQUIRED_TEXT: &str = "目标责任人不能为空";
pub(crate) fn assignment_kind_forbidden() -> Error {
    Error::Forbidden("目标账号不存在或已失效".into())
}

pub(crate) const CLOSE_ACTOR_REQUIRED: &str = "关闭操作人不能为空";
pub(crate) const CLOSE_ACTOR_TOO_LONG: &str = "关闭操作人过长";
pub(crate) const CLOSE_COMMAND_CLOSE_REASON_REQUIRED: &str = "关闭原因代码不能为空";
pub(crate) const CLOSE_COMMAND_SUBMISSION_NUMBER_MISSING: &str = "缺少本次操作的提交编号，请重新发起操作";
pub(crate) const CLOSE_REASON_REQUIRED: &str = "关闭原因不能为空";
pub(crate) const CLOSE_REASON_TOO_LONG: &str = "关闭原因过长";
pub(crate) const COMPLETE_OPEN_NORMALIZE_REQUIRED_TEXT: &str = "完成执行人不能为空";
pub(crate) const COMPLETE_WHEN_FULLY_INVOICED_REQUIRES_ELIGIBLE_STATE: &str =
    "只有销项开票执行任务可以按可开票额度归零自动完成";
pub(crate) const COMPLETE_WHEN_PAYABLE_SETTLED_REQUIRES_ELIGIBLE_STATE: &str =
    "只有付款执行任务可以按应付结清自动完成";
pub(crate) const COMPLETE_WHEN_PAYMENT_REQUEST_PAID_REQUIRES_ELIGIBLE_STATE: &str =
    "只有付款申请任务可以按申请付清完成";
pub(crate) const COMPLETE_WHEN_REQUIREMENT_SATISFIED_REQUIRES_ELIGIBLE_STATE: &str =
    "只有供给分配任务可以按需求归零自动完成";
pub(crate) const COMPLETE_WHEN_RETURN_SETTLED_REQUIRES_ELIGIBLE_STATE: &str =
    "只有退货财务任务可以按款票差额归零自动完成";
pub(crate) const COMPLETE_WHEN_SOURCE_UPDATED_REQUIRES_ELIGIBLE_STATE: &str =
    "只有采购依据更新任务可以按采购处理完成自动完成";
pub(crate) const CONSTRAINED_REVISION_REQUIRED: &str = "关联单据的版本信息不能为空，请刷新后重试";
pub(crate) fn create_rework_handle_task_mismatch() -> Error {
    Error::ConflictError("驳回待处理任务身份不一致".into())
}

pub(crate) fn create_rework_requires_eligible_state() -> Error {
    Error::ConflictError("仅已驳回审批可以生成待处理任务".into())
}

pub(crate) const CUSTOMER_TASK_REQUIRED: &str = "客户直退任务必须绑定原采购单和售后处理单";
pub(crate) fn data_scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：数据范围已变化，请从第一页刷新".into())
}

pub(crate) fn date_disallowed() -> Error {
    Error::ValidationError("截止快捷条件不能与日期区间同时使用".into())
}

pub(crate) const DUE_INVALID: &str = "无法形成业务日边界";
pub(crate) const ENSURE_CURRENT_OWNER_REQUIRES_ELIGIBLE_STATE: &str = "只有当前责任人可以处理任务";
pub(crate) const ENSURE_DOCUMENT_APPROVAL_REQUIRES_ELIGIBLE_STATE: &str =
    "只有单据审批任务可以由审批运行时完成或关闭";
pub(crate) const ENSURE_OPEN_REQUIRES_ELIGIBLE_STATE: &str =
    "只有待办中的任务才能调整处理人或状态，请刷新后重试";
pub(crate) const ENSURE_SCOPE_CONTRACT_REQUIRES_ELIGIBLE_STATE: &str =
    "只有已注册采购责任任务可以冻结责任行范围";
pub(crate) fn field_invalid() -> Error {
    Error::ValidationError("同一字段的筛选条件没有交集".into())
}

pub(crate) fn filters_invalid() -> Error {
    Error::ValidationError("工作台筛选条件过长".into())
}

pub(crate) fn finance_owner_qualified_task_not_registered() -> Error {
    Error::Internal("财务任务业务身份未注册".into())
}

pub(crate) const FINANCE_RESPONSIBILITY_NORMALIZE_REQUIRED_TEXT: &str = "财务责任规则ID过长";
pub(crate) const FINANCE_RESPONSIBILITY_NORMALIZE_REQUIRED_TEXT_REF: &str = "财务责任往来方过长";

pub(crate) const FULFILLMENT_KEY_INVALID: &str = "履约责任键无效";
pub(crate) const FULFILLMENT_TASK_FAILED: &str = "履约异常补发任务必须绑定原销售单和售后处理单";
pub(crate) const FULFILLMENT_TASK_KEY_MISSING: &str = "履约任务缺少责任键";
pub(crate) const FULFILLMENT_TASK_OBJECT_MISMATCH: &str = "履约任务对象、责任角色、原因或责任键不一致";
pub(crate) fn fulfillment_task_object_role_mismatch() -> Error {
    Error::BusinessLogicError("履约任务的对象、责任角色、原因码或责任键不一致，请联系管理员修复后重试".into())
}

pub(crate) const HANDLE_APPROVAL_INSTANCE_REQUIRED: &str = "驳回待处理必须冻结原审批实例、单据和提交人责任";
pub(crate) fn handle_query_restricted() -> Error {
    Error::ValidationError("处理历史只能查询已完成或已关闭任务".into())
}

pub(crate) fn handle_receipt_mismatch() -> Error {
    Error::Internal("驳回处理回执与任务不一致".into())
}

pub(crate) const HANDLE_REQUIRED: &str = "驳回处理完成人不能为空";
pub(crate) const HANDLE_TASK_DISALLOWED: &str = "当前仍有处理中的供给分配任务，暂不能发起释放操作";
pub(crate) fn handle_task_mismatch() -> Error {
    Error::ConflictError("驳回待处理任务实例关联不一致".into())
}

pub(crate) fn ids_iter_any_invalid() -> Error {
    Error::ValidationError("筛选项长度不能超过128个字符，请重新选择".into())
}

pub(crate) fn import_confirmation_scope_unmapped() -> Error {
    Error::ValidationError("IMPORT_CONFIRMATION_SCOPE_UNMAPPED".into())
}

pub(crate) fn input_date_invalid() -> Error {
    Error::ValidationError("请输入正确的日期格式（例如 2026-01-01）".into())
}

pub(crate) fn inquiry_command_changed() -> Error {
    Error::Forbidden("询价责任变更必须使用询价专用命令".into())
}

pub(crate) const INQUIRY_INVALID: &str = "询价存在未分派的需求行";
pub(crate) const INQUIRY_NOT_FOUND: &str = "询价责任行不存在或重复分派";
pub(crate) const INQUIRY_PROCUREMENT_EMPTY: &str = "询价采购责任人或责任行为空、重复";
pub(crate) const INQUIRY_REQUIRED: &str = "询价必须完整分派有效需求行";
pub(crate) const INQUIRY_TASK_REQUIRED: &str = "询价责任任务必须绑定销售询价";
pub(crate) fn invoicing_customer_not_found() -> Error {
    Error::ValidationError("开票责任规则引用的客户不存在或已停用，请重新选择".into())
}

pub(crate) const INVOICING_REQUIRED: &str = "批准的开票申请身份不能为空";
pub(crate) fn load_supplier_portal_review_supplier_task_changed() -> Error {
    Error::ConflictError("供应商申请确认任务已变化，请刷新后重试".into())
}

pub(crate) const NEW_DOCUMENT_APPROVAL_APPROVAL_TASK_REQUIRED: &str = "审批任务责任人不能为空";
pub(crate) const NEW_NORMALIZE_REQUIRED_TEXT: &str = "财务责任规则ID不能为空";
pub(crate) const NORMALIZE_RESPONSIBILITY_KEY_NORMALIZE_REQUIRED_TEXT: &str = "责任维度不能为空";
pub(crate) const NORMALIZE_RESPONSIBILITY_SCOPE_SCOPE_REQUIRED: &str = "责任范围行数必须在1-200之间";
pub(crate) fn normalize_work_item_types_task_invalid() -> Error {
    Error::ValidationError("该任务类型已停用，请刷新页面后重试".into())
}

pub(crate) fn object_forbidden() -> Error {
    Error::Forbidden("业务对象不可访问".into())
}

pub(crate) const OBJECT_REQUIRED: &str = "业务对象类型不能为空";
pub(crate) const OBJECT_REVISION_REQUIRED: &str = "对象版本不能为空";
pub(crate) const OBJECT_REVISION_TOO_LONG: &str = "对象版本过长";
pub(crate) const OBJECT_TOO_LONG: &str = "业务对象类型过长";
pub(crate) fn pagination_scope_out_of_range() -> Error {
    Error::ValidationError("分页偏移超出支持范围".into())
}

pub(crate) fn parse_invalid() -> Error {
    Error::ValidationError("工作台筛选条件格式不正确".into())
}

pub(crate) fn parse_priorities_invalid() -> Error {
    Error::ValidationError("优先级必须是1至4".into())
}

pub(crate) const PAYABLE_PAYMENT_DISALLOWED: &str = "同一应付不能重复进入合并付款";
pub(crate) const PAYMENT_AMOUNT_REQUIRED: &str = "批准的付款申请身份与未付金额必须有效";
pub(crate) const PAYMENT_DATE_OUT_OF_RANGE: &str = "计划付款日期超出支持范围，请修改后重试";
pub(crate) const PAYMENT_DUE_AT_INVALID: &str = "上海固定时差必须合法";
pub(crate) fn payment_supplier_not_found() -> Error {
    Error::ValidationError("付款责任规则引用的供应商不存在或已停用，请重新选择".into())
}

pub(crate) const PAYMENT_SUPPLIER_RESTRICTED: &str = "合并付款只能包含同一供应商的付款任务";
pub(crate) const PAYMENT_TASK_DISALLOWED: &str = "合并付款不能重复同一付款任务";
pub(crate) const PAYMENT_TASK_INVALID: &str = "一次合并付款最多包含 50 条任务";
pub(crate) const PAYMENT_TASK_MISSING: &str = "合并付款任务缺少供应商";
pub(crate) const PAYMENT_TASK_PAYABLE_MISSING: &str = "合并付款任务缺少应付子账";
pub(crate) const PAYMENT_TASK_REQUIRED: &str = "付款安排任务必须冻结采购单身份和责任键";
pub(crate) fn position_forbidden() -> Error {
    Error::Forbidden("目标账号违反业务岗位分离约束".into())
}

pub(crate) const PROCUREMENT_PAYMENT_INVALID: &str = "仅采购付款安排任务支持此操作";
pub(crate) const PROCUREMENT_TASK_REQUIRED: &str = "采购责任任务必须冻结责任键和责任行范围";
pub(crate) const PROCUREMENT_UPDATE_REQUIRED: &str = "采购依据更新任务必须冻结采购单身份和责任键";
pub(crate) fn purchase_order_work_item_changed() -> Error {
    Error::ConflictError("采购单待办履约任务已变化，请刷新后重试".into())
}

pub(crate) const PURCHASE_RETURN_TASK_BINDING_REQUIRED: &str = "采购退货安排任务必须绑定原采购单和售后处理单";
pub(crate) fn purchase_return_task_missing() -> Error {
    Error::ValidationError("采购退货出库任务缺少采购退货单".into())
}

pub(crate) const PURCHASE_RETURN_TASK_REQUIRED: &str = "采购退货出库任务必须绑定原采购单和采购退货单";
pub(crate) const READ_UNREADABLE: &str = "无法读取统计时点";
pub(crate) const REASON_REQUIRED: &str = "转交原因不能为空";
pub(crate) fn receipt_resource_mismatch() -> Error {
    Error::Internal("幂等回执资源与命令不一致".into())
}

pub(crate) fn receipt_task_mismatch() -> Error {
    Error::Internal("幂等回执任务版本与事实不一致".into())
}

pub(crate) fn replacement_task_missing() -> Error {
    Error::ValidationError("售后退换货任务缺少售后处理单".into())
}

pub(crate) const RESOLVE_NORMALIZE_REQUIRED_TEXT_REF: &str = "财务责任往来方不能为空";
pub(crate) const RETURN_ACCEPTANCE_REQUIRED: &str = "退货入仓验收任务必须绑定原销售单和售后处理单";
pub(crate) fn return_task_invalid() -> Error {
    Error::ValidationError("不是退货财务任务".into())
}

pub(crate) fn revision_changed() -> Error {
    Error::ConflictError("财务责任规则版本已变化".into())
}

pub(crate) const REVISION_REQUIRED: &str = "关联单据的版本信息不能为空，请刷新后重试";
pub(crate) const SALES_RETURN_TASK_REQUIRED: &str = "销售退货财务任务必须绑定原销售单";
pub(crate) const SCHEDULE_PAYMENT_FOLLOW_UP_DATE_DISALLOWED: &str = "跟进日期不能早于今天";
pub(crate) fn scope_changed() -> Error {
    Error::ConflictError("DATA_SCOPE_CHANGED：队列范围已变化，请从第一页刷新".into())
}

pub(crate) const SCOPE_REQUIRED: &str = "责任范围行不能为空";
pub(crate) const SCOPE_TOO_LONG: &str = "责任范围行过长";
pub(crate) const SET_LINKS_TASK_DISALLOWED: &str = "终态任务不能修改关联链路";
pub(crate) fn single_finance_responsibility_view_failed() -> Error {
    Error::Internal("财务责任规则视图未形成".into())
}

pub(crate) fn start_date_disallowed() -> Error {
    Error::ValidationError("开始日期不能晚于结束日期".into())
}

pub(crate) const STATUS_NORMALIZE_REQUIRED_TEXT: &str = "完成执行人过长";
pub(crate) fn submission_handle_forbidden() -> Error {
    Error::Forbidden("仅原提交人可以放弃驳回待处理任务".into())
}

pub(crate) const SUBMISSION_NUMBER_INVALID: &str = "本次操作的提交编号无效，请重新发起操作";
pub(crate) const SUBMISSION_NUMBER_MISSING: &str = "缺少本次操作的提交编号，请重新发起操作";
pub(crate) const SUCCESSOR_FOR_RELEASED_REQUIREMENT_REQUIRES_ELIGIBLE_STATE: &str =
    "只有供给分配任务可以创建释放后继任务";
pub(crate) fn supplier_forbidden() -> Error {
    Error::Forbidden("供应商申请确认人不是当前启用的内部账号".into())
}

pub(crate) fn supplier_read_forbidden() -> Error {
    Error::Forbidden("当前账号不具备供应商申请读取范围".into())
}

pub(crate) fn supplier_task_changed() -> Error {
    Error::ConflictError("供应商申请或确认任务版本已变化，请刷新后重试".into())
}

pub(crate) const SUPPLIER_TASK_KEY_REQUIRED: &str = "供应商申请确认任务必须冻结申请身份和责任键";
pub(crate) const SUPPLIER_TASK_REQUIRED: &str = "供应商申请确认任务必须使用专用决定入口";
pub(crate) const SUPPLIER_TASK_RESTRICTED: &str = "供应商申请确认任务只能随申请撤回关闭";
pub(crate) const TASK_ACTOR_MISMATCH: &str = "或签决定任务与操作人不一致";
pub(crate) const TASK_APPROVAL_MISMATCH: &str = "任务关联链路与审批冻结对象或版本不一致";
pub(crate) fn task_close_failed() -> Error {
    Error::BusinessLogicError("只有异常协调台登记的异常任务才允许关闭".into())
}

pub(crate) fn task_command_missing() -> Error {
    Error::Internal("任务命令缺少目标身份".into())
}

pub(crate) fn task_disallowed() -> Error {
    Error::ValidationError("替代任务不能引用自身".into())
}

pub(crate) fn task_forbidden() -> Error {
    Error::Forbidden("任务已指派给其他人".into())
}

pub(crate) const TASK_HANDLE_INVALID: &str = "任务不是有效的驳回待处理责任";
pub(crate) fn task_invalid() -> Error {
    Error::ValidationError("任务类型不属于所选任务族".into())
}

pub(crate) const TASK_KEY_MISSING: &str = "历史供给分配任务缺少责任键";
pub(crate) const TASK_KEY_REQUIRED: &str = "执行任务必须冻结责任键";
pub(crate) const TASK_MISMATCH: &str = "任务授权模型不匹配";
pub(crate) const TASK_MISSING: &str = "历史供给分配任务缺少具体责任人";
pub(crate) fn task_not_found() -> Error {
    Error::NotFound("任务不存在".into())
}

pub(crate) fn task_not_registered() -> Error {
    Error::Forbidden("任务类型未注册责任策略".into())
}

pub(crate) fn task_object_forbidden() -> Error {
    Error::Forbidden("当前账号不具备任务业务对象读取资格".into())
}

pub(crate) const TASK_OBJECT_INVALID: &str = "任务关联对象最多1000个";
pub(crate) fn task_position_missing() -> Error {
    Error::Forbidden("任务岗位分离所需的权威责任人事实缺失".into())
}

pub(crate) fn task_position_not_registered() -> Error {
    Error::Forbidden("任务类型未注册可证明的岗位分离策略".into())
}

pub(crate) const TASK_QUERY_UNSUPPORTED: &str = "任务查询不支持该事实维度";
pub(crate) fn task_read_required() -> Error {
    Error::ValidationError("任务授权读取必须使用快照事务".into())
}

pub(crate) const TASK_REQUIRED: &str = "替代任务ID不能为空";
pub(crate) fn task_revision_changed() -> Error {
    Error::ConflictError("任务版本已变化".into())
}

pub(crate) fn task_revision_mismatch() -> Error {
    Error::Forbidden("任务业务版本或冻结责任不匹配".into())
}

pub(crate) fn task_revision_must_be_positive() -> Error {
    Error::ValidationError("任务版本必须为正整数字符串".into())
}

pub(crate) fn task_scope_missing() -> Error {
    Error::Internal("订单关联任务缺少权威范围来源".into())
}

pub(crate) const TASK_SOURCE_INVALID: &str = "任务列表不接入来源单据授权";
pub(crate) fn task_submission_missing() -> Error {
    Error::ConflictError("驳回任务缺少原提交的单据信息，请联系管理员核对".into())
}

pub(crate) const TASK_SUPPLIER_INVALID: &str = "任务不是供应商申请确认任务";
pub(crate) fn task_time_unsupported() -> Error {
    Error::ValidationError("当前任务队列仅支持北京时间，请调整时区后重新查询".into())
}

pub(crate) fn task_work_item_required() -> Error {
    Error::ConflictError("替代任务必须是同类型的待办任务，请重新选择".into())
}

pub(crate) fn time_unsupported() -> Error {
    Error::ValidationError("时间类型不支持".into())
}

pub(crate) const TRY_FROM_INVALID: &str = "默认财务责任规则不得指定往来方";
pub(crate) const TRY_FROM_NORMALIZE_REQUIRED_TEXT: &str = "责任人不能为空";
pub(crate) const TRY_NEW_PAYMENT_TASK_REQUIRED: &str = "付款执行任务不能为空";
pub(crate) fn update_finance_rule_not_found() -> Error {
    Error::NotFound("财务责任规则不存在".into())
}

pub(crate) const USER_REQUIRED: &str = "目标用户不能为空";
pub(crate) fn validate_dates_date_disallowed() -> Error {
    Error::ValidationError("未设置日期不能与日期区间同时使用".into())
}

pub(crate) fn validate_supplier_portal_review_task_forbidden() -> Error {
    Error::Forbidden("当前任务已指派给其他人".into())
}

pub(crate) const VALIDATION_NORMALIZE_REQUIRED_TEXT: &str = "责任人过长";
pub(crate) fn value_due_as_deref_invalid() -> Error {
    Error::ValidationError("截止条件不支持".into())
}

pub(crate) fn value_option_query_as_ref_invalid() -> Error {
    Error::ValidationError("选项检索词不能超过128字".into())
}

pub(crate) fn values_len_iter_invalid() -> Error {
    Error::ValidationError("筛选值不能为空，每项至多256字且最多100项".into())
}

pub(crate) fn verify_abandon_replay_handle_receipt_mismatch() -> Error {
    Error::Internal("驳回处理回执类型不一致".into())
}

pub(crate) const WINDOW_AT_INVALID: &str = "无法形成 Asia/Shanghai 时区";
pub(crate) fn work_item_handler_unmapped() -> Error {
    Error::ValidationError("WORK_ITEM_HANDLER_UNMAPPED".into())
}

pub(crate) const WORK_ITEM_NORMALIZE_REQUIRED_TEXT: &str = "放弃说明过长";
pub(crate) const TARGET_ASSIGNEE_TOO_LONG: &str = "目标责任人过长";
pub(crate) const RESPONSIBILITY_DIMENSION_TOO_LONG: &str = "责任维度过长";
pub(crate) const WORK_ITEM_OBJECT_REQUIRED: &str = "关联对象ID不能为空";
pub(crate) const RELATED_OBJECT_TYPE_REQUIRED: &str = "关联对象类型不能为空";
pub(crate) const WORK_ITEM_OBJECT_REVISION_TOO_LONG: &str = "工作项对象版本过长";
pub(crate) const WORK_ITEM_OBJECT_TOO_LONG: &str = "关联对象ID过长";
pub(crate) const RELATED_OBJECT_TYPE_TOO_LONG: &str = "关联对象类型过长";
pub(crate) fn work_item_permission_forbidden() -> Error {
    Error::Forbidden("没有待办列表权限".into())
}

pub(crate) const WORK_ITEM_READ_MISSING: &str = "工作项读取缺少固定管理动作过滤";
pub(crate) fn work_item_task_restricted() -> Error {
    Error::ValidationError("待办任务列表只能查询处理中的任务，请调整筛选条件".into())
}

pub(crate) fn work_item_type_retired() -> Error {
    Error::ValidationError("WORK_ITEM_TYPE_RETIRED".into())
}

pub(crate) const WORK_ITEM_UNSUPPORTED_DEPLOYMENT: &str = "工作项授权阶段已失效";
pub(crate) const WRITE_OFF_INVALID: &str = "至少提供一条核销分配";

pub(crate) const WORK_ITEM_AUTHORIZATION_BATCH_LIMIT: &str = "任务授权批次超过 1000 项";

pub(crate) fn purchase_creation_task_fact_unsupported() -> erp_identity::Error {
    erp_identity::Error::ValidationError("采购创建任务不提供该事实维度".into())
}

pub(crate) fn purchase_creation_task_source_relation_missing() -> erp_identity::Error {
    erp_identity::Error::ValidationError("采购创建任务没有来源授权关系".into())
}

pub(crate) fn queue_model_mismatch() -> Error {
    persistence_core::Error::UnsupportedDeployment("履约队列任务授权模型不匹配").into()
}

pub(crate) fn queue_projection_invalid() -> Error {
    persistence_core::Error::UnsupportedDeployment("履约队列投影阶段无效").into()
}

pub(crate) fn ambiguous_portal_subject() -> crate::Error {
    crate::Error::Internal("供应商申请身份重复，无法证明任务来源".into())
}
