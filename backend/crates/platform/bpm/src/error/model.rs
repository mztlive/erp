//! BPM 模型、字段校验和持久化回读的错误。

/// BPM 模型操作结果。
pub type ModelResult<T> = std::result::Result<T, ModelError>;

/// BPM 模型失败关闭错误。不含 HTTP、仓储或 ERP 业务语义。
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// 名称、节点键、原因等字段为空、超长或形态非法。
    #[error("字段无效: {0}")]
    InvalidField(&'static str),
    /// 定义、实例或执行处于不允许该动作的状态。
    #[error("状态非法: {0}")]
    InvalidStatus(&'static str),
    /// 连线目标不满足「节点与终态恰有一个」或事件约束。
    #[error("连线非法: {0}")]
    InvalidTransition(&'static str),
    /// 已结束的节点执行不得重开或覆盖决定。
    #[error("节点执行已结束，不得重开或覆盖")]
    ExecutionAlreadyEnded,
    /// 轮次或版本 checked add 溢出。
    #[error("计数溢出: {0}")]
    Overflow(&'static str),
    /// 相同幂等键但载荷摘要不同。
    #[error("命令收据载荷冲突")]
    CommandReceiptConflict,
    /// 调用方时间不能表示为持久化秒。
    #[error("时间戳无效")]
    InvalidTimestamp,
}

impl ModelError {
    pub(crate) const TOO_MANY_APPROVERS: Self = Self::InvalidField("每个节点最多配置 50 名审批人");
    pub(crate) const DUPLICATE_NODE_APPROVER: Self = Self::InvalidField("同一节点审批人不能重复");
    pub(crate) const MISSING_IDEMPOTENCY_KEY: Self = Self::InvalidField("幂等键不能为空");
    pub(crate) const IDEMPOTENCY_KEY_TOO_LONG: Self = Self::InvalidField("幂等键过长");
    pub(crate) const INVALID_DIGEST_DOMAIN: Self = Self::InvalidField("命令摘要域无效");
    pub(crate) const DIGEST_DOMAIN_TOO_LONG: Self = Self::InvalidField("命令摘要域过长");
    pub(crate) const MISSING_SPECIFIC_ASSIGNEE: Self = Self::InvalidField("指定审批人不能为空");
    pub(crate) const INVALID_SPECIFIC_ASSIGNEE_FALLBACK: Self =
        Self::InvalidField("指定审批人节点不能设置兜底或跳过");
    pub(crate) const DYNAMIC_ASSIGNMENT_RESOLUTION_MISMATCH: Self =
        Self::InvalidField("动态指派规则与解析结果不匹配");
    pub(crate) const INVALID_SKIPPED_NODE_ASSIGNMENT: Self =
        Self::InvalidField("跳过节点必须配置自动跳过且不能指派人员");
    pub(crate) const MISSING_FALLBACK_APPROVER: Self = Self::InvalidField("兜底审批人不能为空");
    pub(crate) const UNEXPECTED_FALLBACK_APPROVER: Self =
        Self::InvalidField("非指定兜底策略不能设置兜底审批人");
    pub(crate) const UNRESOLVED_ASSIGNEE: Self = Self::InvalidField("审批人来源尚未解析");
    pub(crate) const MIXED_DYNAMIC_AND_SPECIFIC_ASSIGNEES: Self =
        Self::InvalidField("动态节点不得混合指定人员");
    pub(crate) const INVALID_EXECUTION_SEQUENCE: Self = Self::InvalidField("轮次和执行序号必须从 1 开始");
    pub(crate) const INVALID_REPLACEMENT_EXECUTION: Self =
        Self::InvalidField("定义进入不得替换执行，原审批人恢复必须关联旧执行并创建活动执行");
    pub(crate) const INVALID_DEFINITION_VERSION: Self = Self::InvalidField("定义版本必须从 1 开始");
    pub(crate) const PURPOSE_KEY_TOO_LONG: Self = Self::InvalidField("用途键过长");
    pub(crate) const DECISION_REASON_TOO_LONG: Self = Self::InvalidField("决定原因过长");
    pub(crate) const INSTANCE_BINDING_SNAPSHOT_CHANGED: Self =
        Self::InvalidStatus("实例审批人绑定必须保持定义快照不变");
    pub(crate) const INACTIVE_EXECUTION_BLOCKING: Self = Self::InvalidStatus("只有活动执行可以进入受阻");
    pub(crate) const UNBLOCKED_EXECUTION_REPLACEMENT: Self = Self::InvalidStatus("只有受阻执行可以替换");
    pub(crate) const MISSING_EXECUTION_BLOCKER: Self = Self::InvalidStatus("受阻执行缺少 blocker");
    pub(crate) const NON_PERSONNEL_BLOCKER_PREVENTS_RESUME: Self =
        Self::InvalidStatus("结构性或一致性阻塞不得恢复原审批人");
    pub(crate) const INACTIVE_EXECUTION_DECISION: Self = Self::InvalidStatus("只有活动执行可以记录决定");
    pub(crate) const STALE_DEFINITION_VERSION: Self = Self::InvalidStatus("定义锁版本已过期");
    pub(crate) const NON_DRAFT_DEFINITION_EDIT: Self = Self::InvalidStatus("只有草稿定义可以修改");
    pub(crate) const UNPUBLISHED_DEFINITION_RETIREMENT: Self = Self::InvalidStatus("只有已发布定义可以退役");
    pub(crate) const RUNNING_INSTANCE_OPEN_TASK_COUNT: Self =
        Self::InvalidStatus("运行中审批实例必须恰有一个开放任务");
    pub(crate) const BLOCKED_INSTANCE_OPEN_TASK_COUNT: Self =
        Self::InvalidStatus("受阻审批实例不得存在开放任务");
    pub(crate) const APPROVED_INSTANCE_WITHDRAWAL: Self = Self::InvalidStatus("已最终通过的审批实例不得撤回");
    pub(crate) const REJECTED_INSTANCE_WITHDRAWAL: Self = Self::InvalidStatus("已最终驳回的审批实例不得撤回");
    pub(crate) const REPEATED_INSTANCE_CANCELLATION: Self =
        Self::InvalidStatus("已取消的审批实例不得重复撤回");
    pub(crate) const MISSING_WITHDRAWAL_EXECUTION: Self =
        Self::InvalidStatus("可撤回审批实例必须存在当前执行");
    pub(crate) const INACTIVE_INSTANCE_ROUND_ADVANCE: Self =
        Self::InvalidStatus("只有运行中的实例可以进入下一轮");
    pub(crate) const UNBLOCKED_INSTANCE_RESTART: Self = Self::InvalidStatus("只有受阻实例可以恢复运行");
    pub(crate) const INACTIVE_INSTANCE_REJECTION: Self = Self::InvalidStatus("只有运行中的实例可以最终驳回");
    pub(crate) const TERMINAL_INSTANCE_RESUME: Self = Self::InvalidStatus("终态实例不得恢复原审批人");
    pub(crate) const UNBLOCKED_INSTANCE_ASSIGNEE_RESUME: Self =
        Self::InvalidStatus("只有受阻实例可以恢复原审批人");
    pub(crate) const MISSING_INSTANCE_BLOCKER: Self = Self::InvalidStatus("受阻实例缺少 blocker");
    pub(crate) const TERMINAL_INSTANCE_EDIT: Self = Self::InvalidStatus("终态实例不得再变更运行字段");
    pub(crate) const REJECTION_TRANSITION_HAS_TERMINAL_RESULT: Self =
        Self::InvalidTransition("驳回连线不得携带终态");
    pub(crate) const MISSING_TARGET_NODE_KEY: Self = Self::InvalidTransition("目标节点键不能为空");
    pub(crate) const TRANSITION_EVENT_RESULT_MISMATCH: Self = Self::InvalidTransition("连线事件与终态不一致");
    pub(crate) const MISSING_APPROVAL_TARGET: Self = Self::InvalidTransition("通过连线必须指向节点或终态");
    pub(crate) const CONFLICTING_TRANSITION_TARGETS: Self =
        Self::InvalidTransition("节点目标与终态不能同时存在");
    pub(crate) const MISSING_TRANSITION_TARGET: Self = Self::InvalidTransition("连线必须有且仅有一个目标");
    pub(crate) const DEFINITION_VERSION_OVERFLOW: Self = Self::Overflow("定义版本");
    pub(crate) const ROUND_OVERFLOW: Self = Self::Overflow("轮次");
    pub(crate) const LOCK_VERSION_OVERFLOW: Self = Self::Overflow("乐观锁版本");
}

pub(crate) struct RequiredText {
    pub(crate) empty: ModelError,
    pub(crate) too_long: ModelError,
}

impl RequiredText {
    pub(crate) const NODE_KEY: Self = Self::new("节点键不能为空", "节点键过长");
    pub(crate) const NODE_NAME: Self = Self::new("节点名称不能为空", "节点名称过长");
    pub(crate) const ENTRY_NODE_KEY: Self = Self::new("入口节点键不能为空", "入口节点键过长");
    pub(crate) const SOURCE_NODE_KEY: Self = Self::new("来源节点键不能为空", "来源节点键过长");
    pub(crate) const TARGET_NODE_KEY: Self = Self::new("目标节点键不能为空", "目标节点键过长");
    pub(crate) const DEFINITION_NAME: Self = Self::new("定义名称不能为空", "定义名称过长");
    pub(crate) const APPROVER_NAME: Self = Self::new("审批人显示名不能为空", "审批人显示名过长");
    pub(crate) const FALLBACK_APPROVER_NAME: Self =
        Self::new("兜底审批人显示名不能为空", "兜底审批人显示名过长");
    pub(crate) const REJECTION_REASON: Self = Self::new("驳回原因不能为空", "驳回原因过长");
    pub(crate) const SKIP_REASON: Self = Self::new("跳过原因不能为空", "跳过原因过长");
    pub(crate) const RESULT_REFERENCE: Self = Self::new("结果引用不能为空", "结果引用过长");

    const fn new(empty: &'static str, too_long: &'static str) -> Self {
        Self { empty: ModelError::InvalidField(empty), too_long: ModelError::InvalidField(too_long) }
    }
}

pub(crate) const NON_CANONICAL_IDEMPOTENCY_KEY: &str = "持久化幂等键不是规范形态";
pub(crate) const TOO_MANY_RECEIPT_CREATION_TIMES: &str =
    "created_at may appear at most twice for legacy receipts";
pub(crate) const RECEIPT_CREATION_TIME_MISMATCH: &str = "duplicate created_at values do not match";
pub(crate) const RECEIPT_EXPECTATION: &str = "an approval command receipt";
