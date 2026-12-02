use crate::Error;

pub(crate) fn approval_binding_disallowed() -> Error {
    Error::ConflictError("无有效审批绑定的库存调整单不得提交".into())
}

pub(crate) fn approval_close_failed() -> Error {
    Error::ConflictError("当前异常中断的审批环节仍有未关闭的任务，请刷新后核对或联系管理员".into())
}

pub(crate) fn approval_definition_node_unavailable() -> Error {
    Error::ConflictError("审批定义没有节点，无法启动库存调整审批".into())
}

pub(crate) fn approval_instance_missing() -> Error {
    Error::ConflictError("审批实例缺少当前执行".into())
}

pub(crate) fn approval_instance_not_found() -> Error {
    Error::NotFound("审批实例不存在".into())
}

pub(crate) fn approval_inventory_not_found() -> Error {
    Error::ConflictError("找不到该受阻审批送审时的库存调整资料，请联系管理员核对".into())
}

pub(crate) fn approval_record_conflict() -> Error {
    Error::ConflictError("审批记录与提交时的单据资料不符，请联系管理员核对".into())
}

pub(crate) fn approval_record_withdraw_conflict() -> Error {
    Error::ConflictError("当前审批记录与要撤回的库存调整单不符，请重新核对单据".into())
}

pub(crate) fn approval_submission_inventory_invalid() -> Error {
    Error::ValidationError("本次审批提交与当前库存调整单或其版本不符，请刷新后核对单据".into())
}

pub(crate) fn approval_submission_not_found() -> Error {
    Error::ConflictError("找不到本次审批提交时的单据资料，请联系管理员核对".into())
}

pub(crate) fn approver_not_found() -> Error {
    Error::ValidationError("指定审批人账号不存在、已停用或任职失效".into())
}

pub(crate) fn cancel_stock_adjustment_approval_apply_inventory_transaction_missing() -> Error {
    Error::Internal("库存调整受阻取消缺少运行时事务会话".into())
}

pub(crate) fn ensure_cancel_instance_binding_inventory_approval_conflict() -> Error {
    Error::ConflictError("库存调整审批记录与送审时的审批流程版本不符，请联系管理员核对".into())
}

pub(crate) fn find_stock_adjustment_start_result_inventory_changed() -> Error {
    Error::ConflictError("库存调整单已有后续变更，请查看最新单据详情".into())
}

pub(crate) fn find_stock_adjustment_start_result_inventory_submission_conflict() -> Error {
    Error::ConflictError("库存调整的原提交结果与审批记录不符，请联系管理员核对".into())
}

pub(crate) fn inventory_approval_changed() -> Error {
    Error::ConflictError("库存调整单内容或审批状态已变化，请刷新后核对".into())
}

pub(crate) fn inventory_approval_conflict() -> Error {
    Error::ConflictError("库存调整审批主题版本已达上限".into())
}

pub(crate) fn inventory_approval_context_changed() -> Error {
    Error::ConflictError("库存调整审批执行上下文已变化".into())
}

pub(crate) fn inventory_approval_failed() -> Error {
    Error::Internal("库存调整单审批适配器登记不完整".into())
}

pub(crate) fn inventory_approval_instance_changed() -> Error {
    Error::ConflictError("库存调整审批实例上下文已变化".into())
}

pub(crate) fn inventory_approval_instance_mismatch() -> Error {
    Error::ConflictError("库存调整审批实例与当前执行不一致".into())
}

pub(crate) fn inventory_approval_instance_not_found() -> Error {
    Error::ConflictError("库存调整审批实例不存在".into())
}

pub(crate) fn inventory_approval_invalid() -> Error {
    Error::ConflictError("库存调整审批主题版本无效".into())
}

pub(crate) fn inventory_approval_mismatch() -> Error {
    Error::ConflictError("库存调整审批记录的提交人与发起人不一致，请联系管理员核对".into())
}

pub(crate) fn inventory_approval_missing() -> Error {
    Error::ConflictError("库存调整受阻取消缺少审批执行".into())
}

pub(crate) fn inventory_approval_not_found() -> Error {
    Error::ConflictError("库存调整审批执行不存在".into())
}

pub(crate) fn inventory_approval_record_conflict() -> Error {
    Error::ConflictError("库存调整审批记录与送审时的单据资料不符，请联系管理员核对".into())
}

pub(crate) fn inventory_approval_revision_changed() -> Error {
    Error::ConflictError("库存调整审批主题版本已变化".into())
}

pub(crate) const INVENTORY_APPROVAL_REVISION_CONFLICT: &str = "库存调整审批主题版本已达上限";
pub(crate) fn inventory_approval_status_changed() -> Error {
    Error::ConflictError("库存调整单的审批状态已变化，未能提交审批，请刷新后核对".into())
}

pub(crate) fn inventory_approval_step_conflict() -> Error {
    Error::ConflictError("库存调整审批的首个步骤与当前流程设置不符，请联系管理员核对".into())
}

pub(crate) fn inventory_approval_submission_conflict() -> Error {
    Error::ConflictError("库存调整审批未使用提交时的审批流程版本，请联系管理员核对".into())
}

pub(crate) fn inventory_approval_task_changed() -> Error {
    Error::ConflictError("库存调整审批任务上下文已变化".into())
}

pub(crate) fn inventory_approval_task_missing() -> Error {
    Error::ConflictError("库存调整最终动作缺少审批任务".into())
}

pub(crate) fn inventory_approval_task_not_found() -> Error {
    Error::ConflictError("库存调整审批任务不存在".into())
}

pub(crate) fn inventory_approval_transaction_missing() -> Error {
    Error::Internal("库存调整审批过账缺少运行时事务会话".into())
}

pub(crate) fn inventory_approval_unsupported() -> Error {
    Error::ValidationError("该库存调整单不支持此审批操作，请从对应审批待办办理".into())
}

pub(crate) fn inventory_approval_workflow_changed() -> Error {
    Error::ConflictError("库存调整适用的审批流程已变化，请刷新后重试".into())
}

pub(crate) fn inventory_approval_workflow_mismatch() -> Error {
    Error::ConflictError("库存调整单的审批流程版本不一致，请联系管理员核对".into())
}

pub(crate) fn inventory_approver_mismatch() -> Error {
    Error::Internal("库存调整启动计划的审批人绑定或写入集合不一致".into())
}

pub(crate) const INVENTORY_BINDING_REQUIRED: &str = "库存调整单必须绑定已发布定义";
pub(crate) const INVENTORY_CHANGED: &str = "库存余额已变化，请刷新后重试";
pub(crate) fn inventory_command_mismatch() -> Error {
    Error::Internal("库存调整启动计划与签署命令身份不一致".into())
}

pub(crate) fn inventory_command_missing() -> Error {
    Error::Internal("库存调整启动命令缺少 V3 scope".into())
}

pub(crate) fn inventory_context_changed() -> Error {
    Error::ConflictError("库存调整受阻实例上下文已变化".into())
}

pub(crate) fn inventory_context_mismatch() -> Error {
    Error::ConflictError("库存调整受阻取消上下文不匹配".into())
}

pub(crate) fn inventory_create_required() -> Error {
    Error::Internal("库存调整启动计划必须且只能创建一个入口执行".into())
}

pub(crate) fn inventory_line_changed() -> Error {
    Error::ConflictError("库存调整明细身份或版本已变化，请刷新后重试".into())
}

pub(crate) const INVENTORY_MISMATCH: &str = "库存余额与调整单维度不一致";
pub(crate) const INVENTORY_NOT_FOUND: &str = "库存余额不存在";
pub(crate) fn inventory_organization_required() -> Error {
    Error::ValidationError("库存调整责任组织不能为空".into())
}

pub(crate) fn inventory_required() -> Error {
    Error::Internal("库存调整启动计划必须包含唯一且身份一致的 Started/Entered 通知意图".into())
}

pub(crate) fn inventory_submission_approval_not_found() -> Error {
    Error::ConflictError("找不到原库存调整提交对应的审批记录，请联系管理员核对".into())
}

pub(crate) fn inventory_submission_conflict() -> Error {
    Error::ConflictError("原库存调整提交与对应审批记录不符，请联系管理员核对".into())
}

pub(crate) fn inventory_submission_disallowed() -> Error {
    Error::Internal("新库存调整提交不得进入回放分支".into())
}

pub(crate) fn inventory_submission_not_found() -> Error {
    Error::NotFound("库存调整提交结果不存在".into())
}

pub(crate) fn inventory_submission_record_conflict() -> Error {
    Error::ConflictError("原库存调整提交记录与本次操作不符，请核对原提交记录".into())
}

pub(crate) fn inventory_submission_result_conflict() -> Error {
    Error::ConflictError("库存调整提交结果与送审时的单据资料不符，请联系管理员核对".into())
}

pub(crate) fn inventory_task_invalid() -> Error {
    Error::Internal("库存调整启动任务类型非法".into())
}

pub(crate) fn inventory_task_mismatch() -> Error {
    Error::Internal("库存调整启动计划的入口任务身份不一致".into())
}

pub(crate) fn inventory_task_required() -> Error {
    Error::Internal("库存调整启动任务必须覆盖全部审批人".into())
}

pub(crate) fn inventory_transaction_missing() -> Error {
    Error::Internal("库存调整事务内定义缺少入口节点".into())
}

pub(crate) fn inventory_update_conflict() -> Error {
    Error::ConflictError("库存调整单信息已更新，请刷新后核对再提交".into())
}

pub(crate) const INVENTORY_WITHDRAW_DISALLOWED: &str = "新库存调整撤回不得进入回放分支";
pub(crate) fn inventory_withdraw_mismatch() -> Error {
    Error::Internal("库存调整普通撤回通知意图与持久化合同不一致".into())
}

pub(crate) fn inventory_withdraw_not_found() -> Error {
    Error::ConflictError("找不到原库存调整撤回的办理记录，请联系管理员核对".into())
}

pub(crate) fn inventory_withdraw_required() -> Error {
    Error::Internal("库存调整普通撤回必须产生唯一取消通知意图".into())
}

pub(crate) fn inventory_work_item_conflict() -> Error {
    Error::ConflictError("库存调整待办与当前审批进度不符，请刷新后核对待办".into())
}

pub(crate) fn line_not_found() -> Error {
    Error::NotFound("调整明细不存在".into())
}

pub(crate) fn load_adjustment_submission_draft_inventory_approval_changed() -> Error {
    Error::ConflictError("库存调整审批主题版本已变化，请刷新后重试".into())
}

pub(crate) const LOAD_CANCEL_TARGET_STEP_INVENTORY_APPROVAL_CHANGED: &str =
    "库存调整审批主题版本已变化，请刷新后重试";
pub(crate) fn load_post_runtime_snapshot_inventory_changed() -> Error {
    Error::ConflictError("库存调整送审资料已变化，请核对审批记录".into())
}

pub(crate) fn load_start_receipt_facts_inventory_not_found() -> Error {
    Error::ConflictError("找不到库存调整送审时的单据资料，请联系管理员核对".into())
}

pub(crate) fn reconcile_stock_adjustment_start_receipt_inventory_not_found() -> Error {
    Error::NotFound("库存调整单不存在".into())
}

pub(crate) fn reject_inventory_transaction_missing() -> Error {
    Error::Internal("库存调整驳回缺少运行时事务".into())
}

pub(crate) fn revalidate_cancel_open_tasks_inventory_approval_changed() -> Error {
    Error::ConflictError("库存调整审批执行已变化".into())
}

pub(crate) fn revalidate_cancel_open_tasks_inventory_approval_task_changed() -> Error {
    Error::ConflictError("库存调整当前审批任务已变化，请刷新页面后核对".into())
}

pub(crate) fn revalidate_cancel_source_inventory_approval_changed() -> Error {
    Error::ConflictError("库存调整审批进度已变化，请刷新后核对是否仍可撤回".into())
}

pub(crate) fn staff_approval_forbidden() -> Error {
    Error::ValidationError("所选人员无权查看并办理该审批，请重新选择审批人或联系管理员".into())
}

pub(crate) fn staff_approval_required() -> Error {
    Error::ConflictError("人员失效阻塞审批撤回的任务版本必须为空".into())
}

pub(crate) fn submission_inventory_mismatch() -> Error {
    Error::ConflictError("当前提交操作与原库存调整单据不一致，请刷新页面后重新提交".into())
}

pub(crate) fn submission_inventory_missing() -> Error {
    Error::Internal("启动计划缺少入口执行，不得提交库存调整".into())
}

pub(crate) fn submission_unavailable() -> Error {
    Error::ValidationError("无法确认提交人账号，请重新登录后再提交".into())
}

pub(crate) fn update_revision_conflict() -> Error {
    Error::ConflictError("当前资料已有更新版本，请刷新核对后再试".into())
}

pub(crate) fn validate_blocked_cancel_runtime_context_inventory_approval_changed() -> Error {
    Error::ConflictError("库存调整受阻审批的送审资料已变化，请联系管理员核对".into())
}

pub(crate) fn validate_blocked_execution_inventory_context_changed() -> Error {
    Error::ConflictError("库存调整受阻执行上下文已变化".into())
}

pub(crate) fn validate_blocked_execution_inventory_not_found() -> Error {
    Error::ConflictError("库存调整受阻执行不存在".into())
}

pub(crate) fn validate_post_runtime_context_inventory_approval_missing() -> Error {
    Error::ConflictError("库存调整最终动作缺少审批执行".into())
}

pub(crate) fn validate_post_runtime_context_inventory_context_mismatch() -> Error {
    Error::ConflictError("库存调整最终动作上下文不匹配".into())
}

pub(crate) fn validate_start_execution_inventory_mismatch() -> Error {
    Error::Internal("库存调整启动计划的入口执行身份不一致".into())
}

pub(crate) fn validate_start_result_snapshot_inventory_submission_conflict() -> Error {
    Error::ConflictError("库存调整提交结果与送审时的审批流程版本不符，请联系管理员核对".into())
}

pub(crate) fn validate_start_result_snapshot_inventory_submission_record_conflict() -> Error {
    Error::ConflictError("库存调整提交记录中的提交人与送审资料不符，请联系管理员核对".into())
}

pub(crate) const WAREHOUSE_NOT_FOUND: &str = "仓库不存在";
pub(crate) fn withdraw_approval_missing() -> Error {
    Error::ConflictError("撤回审批中单据时缺少当前审批任务版本，请刷新页面后重试".into())
}

pub(crate) fn withdraw_reason_required() -> Error {
    Error::ValidationError("撤回原因不能为空".into())
}

pub(crate) fn withdraw_record_conflict() -> Error {
    Error::ConflictError("原撤回记录与库存调整单当前的审批状态不符，请核对撤回结果".into())
}

pub(crate) fn withdraw_unavailable() -> Error {
    Error::ValidationError("无法确认撤回人账号，请重新登录后再办理".into())
}

pub(crate) const APPROVAL_DEFINITION_MISSING: &str = "库存调整单绑定的审批定义不存在";
