use crate::Error;

pub(crate) fn advance_batch_counts_blocked() -> Error {
    Error::BusinessLogicError("失败行计数溢出".into())
}

pub(crate) const AFFECTED_ITEMS_BLOCKED: &str = "没有可取消的未应用项";
pub(crate) fn apply_batch_stage_import_batch_not_found() -> Error {
    Error::NotFound("导入批次不存在".into())
}

pub(crate) const BATCH_BLOCKED: &str = "当前批次没有待应用项";
pub(crate) const BATCH_COMMAND_MISMATCH: &str = "路径批次与执行命令批次不一致";
pub(crate) const BATCH_FAILED: &str = "批次失败计数与失败行快照不一致";
pub(crate) fn batch_import_blocked() -> Error {
    Error::BusinessLogicError("当前批次未到导入阶段，请先完成试算与确认".into())
}

pub(crate) const BATCH_MISSING: &str = "当前批次缺少有效试算确认";
pub(crate) const BATCH_RETRY_FAILED: &str = "当前批次没有可重试的失败项";
pub(crate) const BATCH_SCOPE_BLOCKED: &str = "当前批次不需要确认此范围，请重新选择需要确认的事项";
pub(crate) const BATCH_SCOPE_CONFLICT: &str = "同一批次、范围与试算版本已用于不同的确认任务";
pub(crate) const BATCH_TASK_DISALLOWED: &str = "当前批次或后台任务状态不允许取消未应用项";
pub(crate) const DATA_RESULT_UNSUPPORTED: &str =
    "历史期初数据暂不支持直接应用入账，当前仅可保留试算及责任确认结果，待后续开放后再处理";
pub(crate) fn ensure_no_missing_apply_rows_import_batch_not_found() -> Error {
    Error::ValidationError("选中的导入行不属于当前批次或已不存在，请刷新批次后重新选择".into())
}

pub(crate) fn import_apply_blocked() -> Error {
    Error::BusinessLogicError("成功行计数溢出".into())
}

pub(crate) const IMPORT_BATCH_CHANGED: &str = "导入批次版本已变化，请刷新后重试";
pub(crate) const IMPORT_BATCH_CONFLICT: &str = "导入批次或试算结果已更新，请刷新后按最新结果确认";
pub(crate) const IMPORT_BATCH_MISMATCH: &str = "导入批次与后台任务关联不一致";
pub(crate) const IMPORT_BATCH_MISSING: &str = "导入批次后台任务缺失";
pub(crate) const IMPORT_BATCH_NOT_FOUND: &str = "导入批次不存在";
pub(crate) fn import_batch_task_missing() -> Error {
    Error::Internal("导入批次后台任务缺失".into())
}

pub(crate) const IMPORT_MISSING: &str = "导入确认动作缺少领域决策";
pub(crate) const IMPORT_NOT_FOUND: &str = "导入确认事实不存在";
pub(crate) const IMPORT_RECEIPT_BATCH_MISSING: &str = "导入执行回执对应批次缺失";
pub(crate) const IMPORT_RECEIPT_MISSING: &str = "导入执行回执对应后台任务缺失";
pub(crate) const IMPORT_RECEIPT_TASK_MISSING: &str = "导入确认回执对应任务缺失";
pub(crate) const IMPORT_RECORD_MISMATCH: &str = "导入执行记录与当前批次或导入任务不匹配，请刷新后核对";
pub(crate) const IMPORT_RECORD_WORK_ITEM_MISMATCH: &str =
    "导入确认记录与当前待办或批次状态不一致，请刷新后核对";
pub(crate) const IMPORT_REVISION_CHANGED: &str = "导入规则版本已变化，请重新试算";
pub(crate) const IMPORT_ROLE_NOT_REGISTERED: &str = "导入确认责任角色未注册或已停用";
pub(crate) fn import_start_blocked() -> Error {
    Error::BusinessLogicError("后台导入尚未开始，请先在批次页面启动导入".into())
}

pub(crate) const IMPORT_TASK_CHANGED: &str = "导入确认任务或批次版本已变化，请刷新后重试";
pub(crate) const IMPORT_TASK_MISMATCH: &str = "导入确认任务、责任范围或批次不匹配";
pub(crate) const IMPORT_TASK_MISSING: &str = "导入确认任务关联缺失";
pub(crate) const IMPORT_TASK_NOT_FOUND: &str = "导入确认任务不存在";
pub(crate) const IMPORT_WORK_ITEM_ALREADY_ENDED: &str = "该导入确认待办已结束或关闭，请刷新后查看最新状态";
pub(crate) const IS_TRIAL_CONFIRMED_CONFIRMATIONS_TRIAL_VERSION_BLOCKED: &str =
    "当前试算尚未完成全部必要责任确认";
pub(crate) const PREPARE_FAILED_IMPORT_RETRY_REQUIRES_ELIGIBLE_STATE: &str =
    "只有失败或部分失败批次可重新准备失败项";
pub(crate) const REPLAY_CONFIRMATION_STEP_IMPORT_RECEIPT_MISSING: &str = "导入确认回执对应事实缺失";
pub(crate) const REPLAY_CONFIRMATION_STEP_IMPORT_RECORD_MISMATCH: &str =
    "导入确认记录与当前操作不匹配，请刷新批次详情后核对";
pub(crate) const REPLAY_EXECUTION_STEP_IMPORT_RECORD_MISMATCH: &str =
    "导入执行记录与当前操作不匹配，请刷新批次详情后核对";
pub(crate) fn scope_import_missing() -> Error {
    Error::Internal("应用范围缺失已确认存在的导入行".into())
}

pub(crate) const START_IMPORT_APPLICATION_REQUIRES_ELIGIBLE_STATE: &str =
    "只有待应用批次与等待执行任务可以提交应用";
pub(crate) const TASK_FAILED: &str = "后台任务进度计数异常";
pub(crate) fn task_missing() -> Error {
    Error::Internal("被新试算取代的确认任务缺失".into())
}

pub(crate) const VALIDATE_CONFIRMATION_COMPLETION_BATCH_SCOPE_BLOCKED: &str =
    "本批次已不需要确认当前范围，请刷新查看仍需确认的事项";
pub(crate) const VALIDATE_IMPORT_EXECUTION_TRIAL_IMPORT_REVISION_CHANGED: &str =
    "导入试算版本已变化，请刷新后重试";
pub(crate) const VALIDATE_TRIAL_SNAPSHOT_IMPORT_REVISION_CHANGED: &str =
    "导入规则版本已变化，请重新试算后再提交";

pub(crate) const IMPORT_RULE_VERSION_REQUIRED: &str = "导入规则版本不能为空";
