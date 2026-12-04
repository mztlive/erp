use crate::Error;

pub(crate) fn after_is_some_and_id_invalid() -> Error {
    Error::ValidationError("抄送列表翻页位置无效，请返回第一页重新查询".into())
}

pub(crate) fn approval_approval_task_invalid() -> Error {
    Error::ValidationError("中止受阻审批时无需指定具体审批任务，请刷新后重试".into())
}

pub(crate) fn approval_binding_missing() -> Error {
    Error::ValidationError("订单审批绑定缺少内部业务部门".into())
}

pub(crate) fn approval_binding_not_found() -> Error {
    Error::Forbidden("审批绑定升级账号不存在、已停用或身份已变化".into())
}

pub(crate) fn approval_binding_overflow() -> Error {
    Error::Internal("审批绑定版本溢出".into())
}

pub(crate) fn approval_binding_upgrade_authorization_with_executor_approval_missing() -> Error {
    Error::Forbidden("缺少审批类型定义管理资格".into())
}

pub(crate) fn approval_binding_upgrade_authorization_with_executor_forbidden() -> Error {
    Error::Forbidden("没有该类型定义管理权".into())
}

pub(crate) fn approval_close_conflict() -> Error {
    Error::ConflictError("同一审批执行同时计划完成和关闭".into())
}

pub(crate) const APPROVAL_COMMAND_MISMATCH: &str = "审批命令操作人与认证主体不一致";
pub(crate) fn approval_configuration_disallowed() -> Error {
    Error::ValidationError("无审批类型不能配置审批管理资格".into())
}

pub(crate) const APPROVAL_DEFINITION_MISSING: &str = "账号缺少审批定义动作资格";
pub(crate) fn approval_definition_node_missing() -> Error {
    Error::ConflictError("审批定义缺少入口节点".into())
}

pub(crate) const APPROVAL_DEFINITION_TRANSACTION_REQUIRED: &str = "审批定义授权必须使用快照事务";
pub(crate) fn approval_disallowed() -> Error {
    Error::Internal("非资金审批类型不得使用资金政策".into())
}

pub(crate) fn approval_duplicate() -> Error {
    Error::Internal("审批决定计划包含重复通知意图".into())
}

pub(crate) fn approval_failed() -> Error {
    Error::Internal("审批决定计划包含非决定通知事件".into())
}

pub(crate) fn approval_forbidden() -> Error {
    Error::Forbidden("无权执行该审批动作".into())
}

pub(crate) const APPROVAL_HANDLE_CONFLICT: &str = "当前审批环节存在多个待处理任务，请联系管理员核对";
pub(crate) fn approval_instance_mismatch() -> Error {
    Error::ConflictError("审批实例流程种类与单据类型不一致".into())
}

pub(crate) fn approval_instance_missing() -> Error {
    Error::ConflictError("审批实例缺少当前受阻执行".into())
}

pub(crate) const APPROVAL_INSTANCE_NOT_FOUND: &str = "审批实例不存在";
pub(crate) fn approval_invalid() -> Error {
    Error::ValidationError("审批列表翻页信息无效，请返回第一页重新查询".into())
}

pub(crate) fn approval_key_mismatch() -> Error {
    Error::Internal("审批决定通知去重键不匹配".into())
}

pub(crate) fn approval_mismatch() -> Error {
    Error::ConflictError("受阻审批当前执行引用不一致".into())
}

pub(crate) fn approval_missing() -> Error {
    Error::Internal("审批决定计划缺少通知意图".into())
}

pub(crate) fn approval_node_invalid() -> Error {
    Error::ValidationError("当前审批节点的审批人配置无效，请联系审批管理员核对".into())
}

pub(crate) fn approval_node_missing() -> Error {
    Error::ValidationError("自动跳过的审批节点缺少原因".into())
}

pub(crate) fn approval_not_found() -> Error {
    Error::Internal("审批决定通知执行引用不存在".into())
}

pub(crate) fn approval_overflow() -> Error {
    Error::ConflictError("审批执行序号溢出".into())
}

pub(crate) const APPROVAL_QUERY_EXCEEDED: &str = "审批查询授权结果超过 20000 条，请增加类型或业务筛选";
pub(crate) const APPROVAL_QUERY_INVALID: &str = "工作台审批查询只允许本人发起范围";
pub(crate) fn approval_read_required() -> Error {
    Error::ValidationError("审批资料读取必须使用快照事务".into())
}

pub(crate) fn approval_reason_missing() -> Error {
    Error::ValidationError("缺少审批受阻原因，无法执行中止操作，请刷新后重试".into())
}

pub(crate) fn approval_record_mismatch() -> Error {
    Error::ConflictError("审批记录与当前环节的受阻原因不一致，请联系审批管理员核对".into())
}

pub(crate) fn approval_record_submission_mismatch() -> Error {
    Error::ConflictError("审批记录与提交时的单据资料不一致，请联系审批管理员核对".into())
}

pub(crate) fn approval_restricted() -> Error {
    Error::ValidationError("受阻审批列表只能筛选受阻的单据，请清空或调整状态筛选".into())
}

pub(crate) fn approval_revision_required() -> Error {
    Error::ValidationError("审批主题版本必须从 1 开始".into())
}

pub(crate) fn approval_role_disallowed() -> Error {
    Error::Internal("无审批类型不得注册责任角色".into())
}

pub(crate) fn approval_save_conflict() -> Error {
    Error::ConflictError("该审批未保存可预览资料".into())
}

pub(crate) fn approval_specification_failed() -> Error {
    Error::Internal("审批适配器规格不完整".into())
}

pub(crate) fn approval_submission_invalid() -> Error {
    Error::ValidationError("本次审批提交信息无效，请核对所选单据后重新提交".into())
}

pub(crate) fn approval_submission_number_invalid() -> Error {
    Error::ValidationError("本次审批的提交编号无效，请刷新后重新发起操作".into())
}

pub(crate) fn approval_task_assignee_conflict() -> Error {
    Error::ConflictError("当前审批任务的处理人已发生变化，请刷新审批页面后重试".into())
}

pub(crate) fn approval_task_close_conflict() -> Error {
    Error::ConflictError("同一审批执行存在不同任务关闭原因".into())
}

pub(crate) fn approval_task_conflict() -> Error {
    Error::ConflictError("受阻执行关联多个历史审批任务".into())
}

pub(crate) fn approval_task_participant_mismatch() -> Error {
    Error::ConflictError("审批任务与冻结参与人不一致".into())
}

pub(crate) fn approval_task_payment_mismatch() -> Error {
    Error::ConflictError("原审批任务的希望付款日不一致".into())
}

pub(crate) fn approval_task_revision_conflict() -> Error {
    Error::ConflictError("调用方声明了审批任务版本，但受阻执行未关联唯一历史任务".into())
}

pub(crate) fn approval_too_long() -> Error {
    Error::ValidationError("审批列表翻页信息过长，请返回第一页重新查询".into())
}

pub(crate) fn approval_unavailable() -> Error {
    Error::ValidationError("无法确认审批账号，请重新登录后再操作".into())
}

pub(crate) fn approval_update_disallowed() -> Error {
    Error::ConflictError("审批中的单据不能更新审批流程".into())
}

pub(crate) fn approval_workflow_draft_duplicate() -> Error {
    Error::ConflictError("该单据类型已存在编辑中的审批流程草稿，请直接编辑现有草稿".into())
}

pub(crate) fn approval_workflow_invalid() -> Error {
    Error::ValidationError("该单据尚未关联审批流程，请刷新后重试".into())
}

pub(crate) fn approval_workflow_node_disallowed() -> Error {
    Error::ValidationError("审批流程没有有效节点，不能启动审批实例".into())
}

pub(crate) const APPROVAL_WORKFLOW_NOT_FOUND: &str = "审批流程定义不存在";
pub(crate) const APPROVAL_WORKFLOW_REVISION_BLOCKED: &str = "审批流程版本已达到上限，请联系审批管理员";
pub(crate) fn approval_workflow_unavailable() -> Error {
    Error::ConflictError("审批流程设置不完整，无法确定下一环节，请联系审批管理员".into())
}

pub(crate) fn approver_approval_blocked() -> Error {
    Error::BusinessLogicError("指定审批人不具备静态审批权限".into())
}

pub(crate) fn approver_approval_missing() -> Error {
    Error::ValidationError("指定审批人缺少审批读取或决定权限".into())
}

pub(crate) fn approver_binding_mismatch() -> Error {
    Error::ConflictError("审批人绑定与本次审批流程不一致，请重新提交".into())
}

pub(crate) const APPROVER_INVALID: &str = "兜底审批人账号无效";
pub(crate) fn approver_missing() -> Error {
    Error::ValidationError("审批人缺失策略不受支持，请检查流程配置".into())
}

pub(crate) fn approver_not_found() -> Error {
    Error::ValidationError("兜底审批人账号不存在、已停用或任职失效".into())
}

pub(crate) fn approver_required() -> Error {
    Error::ValidationError("审批人显示名不能为空".into())
}

pub(crate) fn approver_restore_binding_disallowed() -> Error {
    Error::Internal("原审批人恢复不得修改实例审批人绑定".into())
}

pub(crate) fn approver_restore_disallowed() -> Error {
    Error::ValidationError("原审批人可恢复时不得走受阻取消".into())
}

pub(crate) fn approver_restore_duplicate() -> Error {
    Error::Internal("原审批人恢复包含重复通知意图".into())
}

pub(crate) fn approver_restore_failed() -> Error {
    Error::Internal("原审批人恢复包含非进入节点或恢复通知".into())
}

pub(crate) fn approver_restore_mismatch() -> Error {
    Error::Internal("原审批人恢复通知去重键不匹配".into())
}

pub(crate) fn approver_restore_node_required() -> Error {
    Error::Internal("原审批人恢复必须产生进入节点和恢复两条通知意图".into())
}

pub(crate) fn approver_restore_required() -> Error {
    Error::Internal("原审批人恢复必须且只能创建一个新执行".into())
}

pub(crate) fn approver_source_invalid() -> Error {
    Error::ValidationError("审批人来源不受支持，请检查流程配置".into())
}

pub(crate) fn assemble_start_input_approval_definition_node_missing() -> Error {
    Error::ConflictError("审批定义缺少有效入口节点".into())
}

pub(crate) fn assignee_invalid() -> Error {
    Error::ValidationError("所选处理人无效，请重新选择".into())
}

pub(crate) const ASSIGNEE_REQUIRED: &str = "处理人引用不能为空";
pub(crate) fn binding_approval_definition_not_bound() -> Error {
    Error::ValidationError("尚未绑定审批定义".into())
}

pub(crate) fn binding_context_missing() -> Error {
    Error::Internal("绑定升级动作缺少结构化上下文".into())
}

pub(crate) fn binding_failed() -> Error {
    Error::Internal("升级后绑定丢失".into())
}

pub(crate) fn binding_generate_failed() -> Error {
    Error::Internal("绑定升级预生成 ID 不完整".into())
}

pub(crate) fn binding_mismatch() -> Error {
    Error::Internal("绑定升级动作与注册绑定不一致".into())
}

pub(crate) fn cancel_blocked_reason_required() -> Error {
    Error::ValidationError("受阻取消原因不能为空".into())
}

pub(crate) fn cancel_input_invalid() -> Error {
    Error::ValidationError("无法确认取消账号，请重新登录后再操作".into())
}

pub(crate) fn close_approval_task_not_found() -> Error {
    Error::ConflictError("原关闭审批任务不存在".into())
}

pub(crate) const CLOSE_APPROVAL_TASK_VERSION_CONFLICT: &str = "原关闭审批任务";
pub(crate) fn close_rejected_tasks_requires_eligible_state() -> Error {
    Error::ConflictError("仅已驳回实例可以关闭残留审批任务".into())
}

pub(crate) fn close_task_not_found() -> Error {
    Error::ConflictError("调用方声明了关闭任务版本，但历史任务不存在".into())
}

pub(crate) fn command_disallowed() -> Error {
    Error::Internal("新决定命令不得进入幂等回放分支".into())
}

pub(crate) const COMMAND_INPUT_MISMATCH: &str = "启动命令身份与输入不一致";
pub(crate) fn command_invalid() -> Error {
    Error::ValidationError("启动命令摘要变体无效".into())
}

pub(crate) const COMMAND_MISSING: &str = "启动命令缺少 V3 scope";
pub(crate) const COMMAND_PUBLISH_FAILED: &str = "定义锁命令种类不属于发布或退役";
pub(crate) fn create_close_disallowed() -> Error {
    Error::Internal("受阻取消计划不得创建、完成或关闭审批任务".into())
}

pub(crate) fn decision_event_execution_approval_missing() -> Error {
    Error::Internal("审批决定通知缺少执行引用".into())
}

pub(crate) fn delete_node_invalid() -> Error {
    Error::ValidationError("删除抄送关联节点时须同时更新抄送规则".into())
}

pub(crate) fn from_runtime_approval_mismatch() -> Error {
    Error::ConflictError("审批链条与本次审批不一致，请刷新后重试".into())
}

pub(crate) fn handle_approval_instance_disallowed() -> Error {
    Error::ConflictError("受阻取消不得处理运行中审批实例".into())
}

pub(crate) fn intent_event_kind_crate_errors_failed() -> Error {
    Error::Internal("受阻取消通知意图不匹配".into())
}

pub(crate) fn key_required() -> Error {
    Error::ValidationError("搜索关键词不能为空，首尾请勿留空格".into())
}

pub(crate) fn load_cancel_blocked_terminal_facts_approval_missing() -> Error {
    Error::ConflictError("审批取消缺少结构化操作事实".into())
}

pub(crate) fn load_open_decision_tasks_node_approver_missing() -> Error {
    Error::ConflictError("实例缺少节点审批人绑定".into())
}

pub(crate) const MINE_TASK_PAGE_APPROVAL_INVALID: &str = "我的待审批列表的翻页位置无效，请返回第一页重新查询";
pub(crate) fn node_approver_binding_missing() -> Error {
    Error::ConflictError("实例缺少当前节点审批人绑定".into())
}

pub(crate) const NODE_APPROVER_DISALLOWED: &str = "同一节点审批人不能重复";
pub(crate) fn node_approver_missing() -> Error {
    Error::ConflictError("入口节点缺少审批人绑定".into())
}

pub(crate) const NODE_CONFIGURATION_INVALID_FIELD: &str = "每个节点最多配置 50 名审批人";
pub(crate) fn normalized_upgrade_reason_reason_required() -> Error {
    Error::ValidationError("升级原因不能为空".into())
}

pub(crate) const OWNER_APPROVAL_DISALLOWED: &str = "负责人审批节点不得同时指定人员";
pub(crate) fn pagination_owner_mismatch() -> Error {
    Error::ConflictError("驳回清理执行归属或分页序号不一致".into())
}

pub(crate) fn payment_approval_mismatch() -> Error {
    Error::ConflictError("付款申请审批日期来源与冻结运行身份不一致".into())
}

pub(crate) fn payment_approval_missing() -> Error {
    Error::ConflictError("付款申请审批缺少可追溯的希望付款日".into())
}

pub(crate) fn payment_approval_task_missing() -> Error {
    Error::ConflictError("原付款申请审批任务缺少希望付款日".into())
}

pub(crate) fn permission_invalid() -> Error {
    Error::ValidationError("抄送交付凭证权限错配".into())
}

pub(crate) fn persist_cancel_notifications_failed() -> Error {
    Error::Internal("受阻取消必须且只能产生一条通知意图".into())
}

pub(crate) fn persist_events_failed() -> Error {
    Error::Internal("抄送定义不存在".into())
}

pub(crate) fn persist_started_copy_approval_instance_missing() -> Error {
    Error::Internal("抄送缺少审批实例".into())
}

pub(crate) const PREPARE_APPROVER_INVALID: &str = "审批人引用无效";
pub(crate) fn prepare_blocked_cancel_approval_not_found() -> Error {
    Error::ConflictError("找不到该审批使用的流程，请联系审批管理员核对".into())
}

pub(crate) fn prepare_blocked_cancel_command_disallowed() -> Error {
    Error::Internal("新受阻取消命令不得进入幂等回放分支".into())
}

pub(crate) fn prepare_blocked_cancel_failed() -> Error {
    Error::Internal("受阻取消必须产生唯一执行终态".into())
}

pub(crate) const PREPARE_START_WITH_IDENTITY_APPROVAL_MISMATCH: &str =
    "本次审批与所选单据不一致，请刷新后重新选择单据";
pub(crate) fn procurement_approval_disallowed() -> Error {
    Error::Internal("非采购审批类型不得使用采购政策".into())
}

pub(crate) fn procurement_owner_invalid() -> Error {
    Error::ValidationError("单据原采购负责人仅适用于销售售后单的审批流程".into())
}

pub(crate) const PROCUREMENT_OWNER_MISSING: &str = "仅原采购负责人节点可配置缺失策略或兜底审批人";
pub(crate) fn procurement_owner_required() -> Error {
    Error::ValidationError("仅原采购负责人节点必须配置审批人缺失策略".into())
}

pub(crate) fn publish_approval_workflow_already_published() -> Error {
    Error::BusinessLogicError("当前没有可停用的已发布审批流程".into())
}

pub(crate) fn publish_approval_workflow_conflict() -> Error {
    Error::ConflictError("该单据已使用最新发布的审批流程，无需升级".into())
}

pub(crate) fn publish_approval_workflow_restricted() -> Error {
    Error::BusinessLogicError("只能停用当前已发布的审批流程，请刷新后重试".into())
}

pub(crate) fn query_invalid() -> Error {
    Error::ValidationError("抄送查询条件无效".into())
}

pub(crate) fn read_not_found() -> Error {
    Error::NotFound("抄送资料不存在或当前不可读取".into())
}

pub(crate) fn read_transaction_required() -> Error {
    Error::ValidationError("抄送资料读取必须使用快照事务".into())
}

pub(crate) fn reason_required() -> Error {
    Error::ValidationError("决定原因不能为空".into())
}

pub(crate) fn reason_restore_unsupported() -> Error {
    Error::ConflictError("当前受阻原因不支持此恢复操作，请查看可选处理办法".into())
}

pub(crate) const RECORD_APPROVAL_UNAVAILABLE: &str =
    "无法记录本次审批操作，请刷新核对审批状态；如仍失败，请联系审批管理员";
pub(crate) fn record_mismatch() -> Error {
    Error::ConflictError("单据信息与当前业务记录不一致，请刷新后重试".into())
}

pub(crate) fn restore_approver_restricted() -> Error {
    Error::ValidationError("不可恢复原审批人的阻塞只能走受阻取消".into())
}

pub(crate) fn restore_result_mismatch() -> Error {
    Error::ConflictError("恢复收据结果引用与实例不一致".into())
}

pub(crate) fn restore_update_failed() -> Error {
    Error::Internal("恢复计划包含非当前旧执行更新".into())
}

pub(crate) fn return_approval_disallowed() -> Error {
    Error::Internal("非退货审批类型不得使用退货政策".into())
}

pub(crate) fn revalidate_binding_graph_approver_not_found() -> Error {
    Error::ValidationError("指定审批人账号不存在、已停用或任职失效".into())
}

pub(crate) fn revalidate_next_decision_eligibility_approval_definition_node_missing() -> Error {
    Error::ConflictError("审批定义缺少目标节点".into())
}

pub(crate) fn revision_invalid() -> Error {
    Error::Internal("决定后执行版本非法".into())
}

pub(crate) fn revision_mismatch() -> Error {
    Error::Internal("抄送版本不匹配".into())
}

pub(crate) fn revision_required() -> Error {
    Error::ValidationError("业务版本必须为有效数字，请刷新页面后重试".into())
}

pub(crate) fn revision_start_required() -> Error {
    Error::ValidationError("业务单据版本必须从 1 开始".into())
}

pub(crate) fn runtime_from_store_approval_instance_missing() -> Error {
    Error::ConflictError("审批实例缺少当前执行".into())
}

pub(crate) const RUNTIME_SNAPSHOT_MISMATCH_APPROVAL_RECORD_MISMATCH: &str =
    "审批记录与提交时的单据资料不一致，请联系审批管理员核对";
pub(crate) fn sales_approval_route_approval_not_found() -> Error {
    Error::ConflictError("本次审批路线不存在，请刷新后重试".into())
}

pub(crate) fn sales_order_node_disallowed() -> Error {
    Error::ValidationError("销售单不得包含未知节点用途".into())
}

pub(crate) fn sales_policy_approval_disallowed() -> Error {
    Error::Internal("非销售审批类型不得使用销售政策".into())
}

pub(crate) fn selection_invalid() -> Error {
    Error::ValidationError("请选择通过或驳回".into())
}

pub(crate) fn selection_record_invalid() -> Error {
    Error::ValidationError("请选择 1 至 100 条抄送记录".into())
}

pub(crate) fn staff_restore_conflict() -> Error {
    Error::ConflictError("人员恢复要求原审批任务已经关闭".into())
}

pub(crate) fn submission_approval_disallowed() -> Error {
    Error::ValidationError("提交人不得审批自己的单据".into())
}

pub(crate) fn submission_approval_missing() -> Error {
    Error::ConflictError("缺少提交审批时的单据资料，请联系审批管理员核对".into())
}

pub(crate) fn submission_missing() -> Error {
    Error::Internal("抄送缺少提交快照".into())
}

pub(crate) const SUBMISSION_NUMBER_INVALID: &str = "本次流程设置的提交编号无效，请刷新后重新操作";
pub(crate) fn submission_record_mismatch() -> Error {
    Error::ConflictError("本次取消操作与原提交记录不一致，请刷新审批状态后重试".into())
}

pub(crate) fn submission_update_already_submitted() -> Error {
    Error::ConflictError("已提交的单据不能更新审批流程".into())
}

pub(crate) fn task_conflict() -> Error {
    Error::ConflictError("驳回清理任务不属于本实例执行".into())
}

pub(crate) fn task_submission_missing() -> Error {
    Error::ConflictError("缺少该任务对应的提交资料，请联系审批管理员核对".into())
}

pub(crate) const TASK_VERSION_CONFLICT: &str = "任务";
pub(crate) fn time_conversion_unavailable() -> Error {
    Error::Internal("工作流动作时间无法转换为绑定时间".into())
}

pub(crate) fn type_permission_approval_invalid() -> Error {
    Error::ValidationError("未知审批管理动作".into())
}

pub(crate) fn update_reason_invalid() -> Error {
    Error::ValidationError("请填写更新原因".into())
}

pub(crate) fn validate_view_status_approval_restricted() -> Error {
    Error::ValidationError("我的待审批列表只能筛选审批中的单据，请清空或调整状态筛选".into())
}

pub(crate) fn withdraw_approval_instance_conflict() -> Error {
    Error::ConflictError("没有可撤回的审批实例".into())
}

pub(crate) fn withdraw_disallowed() -> Error {
    Error::ValidationError("业务单据普通撤回不得使用受阻取消端口".into())
}

pub(crate) fn withdraw_invalid() -> Error {
    Error::Internal("业务单据撤回计划身份非法".into())
}

pub(crate) fn withdraw_mismatch() -> Error {
    Error::ConflictError("业务单据撤回收据与终态事实不一致".into())
}

pub(crate) fn withdraw_reason_required() -> Error {
    Error::ValidationError("撤回原因不能为空".into())
}

pub(crate) fn withdraw_unavailable() -> Error {
    Error::ValidationError("无法确认撤回账号，请重新登录后再操作".into())
}

pub(crate) fn invalid_engine_command(detail: &str) -> &'static str {
    match detail {
        "取消原因不能为空" => "请填写取消原因",
        "驳回原因不能为空" => "请填写驳回原因",
        "原审批人资格尚未恢复" => "原审批人仍不具备审批资格，请先恢复其资格",
        "当前或签审批人资格已失效" => "当前审批人已不具备审批资格，请联系审批管理员",
        "启动时全部审批人必须有效，不得创建受阻实例" => {
            "部分审批人不可用，请检查流程中的审批人设置后再提交"
        },
        "节点审批人数必须为 1 至 50" => "每个审批节点须配置 1 至 50 名审批人",
        "或签资格不能重复或嵌套" => "或签节点不可重复选择审批人，也不可再包含或签组",
        "审批定义没有节点，无法启动" | "审批定义缺少入口节点" => {
            "审批流程没有可用的起始节点，请联系审批管理员检查流程配置"
        },
        "节点审批人绑定缺失或重复" | "入口节点缺少审批人绑定" => {
            "审批节点未正确设置审批人，请检查流程配置后再提交"
        },
        "终态实例不得取消" => "该审批已结束，不能取消，请刷新后查看结果",
        "终态实例不得提交决定" => "该审批已结束，不能再审批，请刷新后查看结果",
        "执行不是实例当前令牌" | "只有活动执行可以接受决定" => {
            "该审批已不在此处理环节，请刷新后核对当前待办"
        },
        _ => "当前审批资料或流程设置不符合此操作要求，请刷新核对；如仍失败，请联系审批管理员",
    }
}

pub(crate) fn engine_model_message(error: &bpm::model::ModelError) -> &'static str {
    use bpm::model::ModelError;

    match error {
        ModelError::InvalidField(_) => "审批资料不完整或格式不正确，请核对后再操作",
        ModelError::InvalidStatus("已最终通过的审批实例不得撤回") => "审批已通过，不能再撤回",
        ModelError::InvalidStatus("已最终驳回的审批实例不得撤回") => "审批已驳回，不能再撤回",
        ModelError::InvalidStatus("已取消的审批实例不得重复撤回") => "审批已取消，不能重复撤回",
        ModelError::InvalidStatus(_) => "当前审批状态不允许此操作，请刷新后核对",
        ModelError::InvalidTransition(_) => "当前审批流程无法进入下一环节，请联系审批管理员检查流程设置",
        ModelError::ExecutionAlreadyEnded => "该审批环节已经结束，请刷新后查看审批结果",
        ModelError::Overflow(_) => "审批轮次或版本已达到上限，请联系审批管理员",
        ModelError::CommandReceiptConflict => "本次提交编号与原审批操作不一致，请先核对审批状态",
        ModelError::InvalidTimestamp => "本次审批操作时间无效，请联系管理员",
    }
}

impl Error {
    pub(crate) fn approval_binding_route_missing() -> Self {
        Self::ConflictError("找不到这张单据提交时所用的审批流程，请联系管理员核对流程设置".into())
    }

    pub(crate) fn approval_execution_mismatch() -> Self {
        Self::ConflictError("审批记录与当前审批环节不一致，请刷新后查看；如仍有问题，请联系管理员".into())
    }

    pub(crate) fn approval_instance_binding_mismatch() -> Self {
        Self::ConflictError(
            "审批记录与这张单据提交时的流程或版本不一致，请刷新后核对；如仍有问题，请联系管理员".into(),
        )
    }

    pub(crate) fn approval_instance_record_missing() -> Self {
        Self::ConflictError("找不到这张单据本次提交的审批记录，请联系管理员核对".into())
    }

    pub(crate) fn approval_steps_invalid() -> Self {
        Self::ValidationError("审批流程的环节数量或顺序有误，请联系管理员核对流程设置".into())
    }

    pub(crate) fn approval_subject_id_invalid(kind: &str) -> Self {
        Self::ValidationError(format!("未选中有效的{}，请从单据列表重新打开", kind))
    }

    pub(crate) fn approval_task_binding_mismatch() -> Self {
        Self::ConflictError("审批待办与当前单据、提交版本或审批人不一致，请从待办列表重新打开".into())
    }

    pub(crate) fn approval_task_count_invalid() -> Self {
        Self::ConflictError("当前审批环节的待办数量异常，请联系管理员核对审批待办".into())
    }
}

pub(crate) fn sales_approval_material_ambiguous() -> Error {
    Error::ConflictError("本次销售提交关联了多份审批材料，请联系管理员核对后再处理".into())
}

pub(crate) fn approval_instance_model_incomplete() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批管理必须绑定完整实例模型".into())
}

pub(crate) fn approval_source_document_unavailable() -> erp_identity::Error {
    erp_identity::Error::ValidationError("暂时无法查看关联的审批单据，请联系管理员核对审批管理设置".into())
}

pub(crate) fn approval_source_model_incomplete() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批来源必须是完整对象模型".into())
}

pub(crate) fn approval_source_reference_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批管理来源引用未登记".into())
}

pub(crate) fn approval_source_relation_unregistered() -> erp_identity::Error {
    erp_identity::Error::ValidationError("审批管理来源关系未登记".into())
}
