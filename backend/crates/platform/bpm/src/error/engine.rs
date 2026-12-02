//! 引擎命令与计划计算的错误。

use super::model::ModelError;

/// 引擎计算失败。不可提交的不变量错误不得被应用层改写为半结构终态。
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum EngineError {
    /// 命令字段或前置条件非法。
    #[error("命令无效: {0}")]
    InvalidCommand(&'static str),
    /// 定义图损坏。
    #[error("定义图损坏")]
    GraphCorrupted,
    /// 无法形成合法快照，禁止提交。
    #[error("无法形成合法快照: {0}")]
    Uncommittable(&'static str),
    /// 领域模型不变式失败。
    #[error("{0}")]
    Model(ModelError),
}

impl From<ModelError> for EngineError {
    // 用 `?` 从模型操作返回时保留原始不变式错误，不把它转换成可提交的阻塞计划。
    fn from(error: ModelError) -> Self {
        Self::Model(error)
    }
}

/// 引擎计算结果。
pub type EngineResult<T> = std::result::Result<T, EngineError>;

impl EngineError {
    pub(crate) const MISSING_CANCELLATION_REASON: Self = Self::InvalidCommand("取消原因不能为空");
    pub(crate) const TERMINAL_INSTANCE_CANCELLATION: Self = Self::InvalidCommand("终态实例不得取消");
    pub(crate) const EXECUTION_NOT_CURRENT_TOKEN: Self = Self::InvalidCommand("执行不是实例当前令牌");
    pub(crate) const TERMINAL_REJECTION_REQUIRES_REJECT_COMMAND: Self =
        Self::InvalidCommand("终态驳回只接受驳回命令");
    pub(crate) const EXECUTION_PARTICIPANT_MISMATCH: Self =
        Self::InvalidCommand("执行参与人必须匹配冻结定义");
    pub(crate) const DECISION_ACTOR_MISMATCH: Self = Self::InvalidCommand("决定人及资格必须属于当前节点");
    pub(crate) const DECISION_ACTOR_INELIGIBLE: Self = Self::InvalidCommand("当前或签审批人资格已失效");
    pub(crate) const MISSING_REJECTION_REASON: Self = Self::InvalidCommand("驳回原因不能为空");
    pub(crate) const TERMINAL_INSTANCE_DECISION: Self = Self::InvalidCommand("终态实例不得提交决定");
    pub(crate) const MISSING_CURRENT_EXECUTION: Self = Self::InvalidCommand("实例缺少当前执行");
    pub(crate) const INACTIVE_EXECUTION_DECISION: Self = Self::InvalidCommand("只有活动执行可以接受决定");
    pub(crate) const SKIPPED_NODE_EXECUTION: Self = Self::InvalidCommand("跳过节点不能创建执行");
    pub(crate) const NODE_ASSIGNEE_MISMATCH: Self = Self::InvalidCommand("节点责任人必须匹配定义审批人");
    pub(crate) const INVALID_APPROVER_COUNT: Self = Self::InvalidCommand("节点审批人数必须为 1 至 50");
    pub(crate) const INVALID_ANY_OF_ELIGIBILITY: Self = Self::InvalidCommand("或签资格不能重复或嵌套");
    pub(crate) const APPROVER_ELIGIBILITY_MISMATCH: Self = Self::InvalidCommand("资格结果必须属于定义审批人");
    pub(crate) const INVALID_RESUMED_EXECUTION_SEQUENCE: Self = Self::InvalidCommand("恢复执行序号必须递增");
    pub(crate) const REUSED_RESUMED_EXECUTION_ID: Self = Self::InvalidCommand("恢复执行必须使用新主键");
    pub(crate) const ORIGINAL_ASSIGNEE_INELIGIBLE: Self = Self::InvalidCommand("原审批人资格尚未恢复");
    pub(crate) const RESUME_REQUIRES_BLOCKED_INSTANCE_AND_EXECUTION: Self =
        Self::InvalidCommand("只有受阻实例和受阻执行可以恢复");
    pub(crate) const MISSING_EXECUTION_BLOCKER: Self = Self::InvalidCommand("受阻执行缺少 blocker");
    pub(crate) const STRUCTURAL_BLOCKER_PREVENTS_RESUME: Self =
        Self::InvalidCommand("结构性阻塞不得恢复原审批人");
    pub(crate) const EXECUTION_BLOCKER_MISMATCH: Self = Self::InvalidCommand("实例与执行 blocker 不一致");
    pub(crate) const RESUME_INSTANCE_MISMATCH: Self = Self::InvalidCommand("恢复事实不属于同一审批实例");
    pub(crate) const BLOCKED_EXECUTION_ROUND_MISMATCH: Self =
        Self::InvalidCommand("受阻执行不属于实例当前轮次");
    pub(crate) const RESUME_GRAPH_MISMATCH: Self = Self::InvalidCommand("恢复图与实例冻结定义不一致");
    pub(crate) const BLOCKED_ASSIGNEE_BINDING_MISMATCH: Self =
        Self::InvalidCommand("实例审批人绑定与受阻节点不一致");
    pub(crate) const ORIGINAL_ASSIGNEE_MISMATCH: Self = Self::InvalidCommand("原审批人与旧受阻执行不一致");
    pub(crate) const ORIGINAL_ASSIGNEE_ELIGIBILITY_MISMATCH: Self =
        Self::InvalidCommand("资格结果必须属于原审批人");
    pub(crate) const DEFINED_ASSIGNEE_MISMATCH: Self =
        Self::InvalidCommand("实例审批人绑定必须匹配定义审批人");
    pub(crate) const SKIP_REASON_MISMATCH: Self = Self::InvalidCommand("实例跳过原因必须匹配运行节点");
    pub(crate) const NODE_BINDING_STATE_MISMATCH: Self = Self::InvalidCommand("实例绑定状态必须匹配运行节点");
    pub(crate) const ALL_NODES_SKIPPED: Self = Self::InvalidCommand("所有审批节点均被跳过，不能启动审批实例");
    pub(crate) const MISSING_ENTRY_NODE_BINDING: Self = Self::InvalidCommand("入口节点缺少审批人绑定");
    pub(crate) const INSTANCE_BINDING_COUNT_MISMATCH: Self =
        Self::InvalidCommand("实例审批人绑定必须与定义节点一一对应");
    pub(crate) const DUPLICATE_INSTANCE_BINDING_ID: Self = Self::InvalidCommand("实例审批人绑定主键不得重复");
    pub(crate) const INVALID_NODE_BINDING_COUNT: Self = Self::InvalidCommand("节点审批人绑定缺失或重复");
    pub(crate) const INELIGIBLE_START_APPROVER: Self =
        Self::InvalidCommand("启动时全部审批人必须有效，不得创建受阻实例");
    pub(crate) const DYNAMIC_ASSIGNMENT_SOURCE_MISMATCH: Self =
        Self::InvalidCommand("动态审批来源必须属于本次申请人或关联对象");
    pub(crate) const FROZEN_BINDING_VERSION_MISMATCH: Self = Self::InvalidCommand("定义版本与冻结绑定不一致");
    pub(crate) const EMPTY_DEFINITION: Self = Self::InvalidCommand("审批定义没有节点，无法启动");
    pub(crate) const START_BINDING_COUNT_MISMATCH: Self =
        Self::InvalidCommand("启动绑定必须与定义节点一一对应");
    pub(crate) const MISSING_ENTRY_NODE: Self = Self::InvalidCommand("审批定义缺少入口节点");
    pub(crate) const INVALID_CANCELLATION_EXECUTION_STATE: Self =
        Self::Uncommittable("当前执行状态无法形成合法取消计划");
    pub(crate) const MISSING_CANCELLATION_EXECUTION: Self =
        Self::Uncommittable("实例缺少当前执行，无法形成合法取消计划");
    pub(crate) const MISSING_TARGET_NODE: Self =
        Self::Uncommittable("定义图缺少目标节点，无法形成合法阻塞快照");
    pub(crate) const MISSING_BLOCKED_NODE_KEY: Self = Self::Uncommittable("缺失节点键，无法形成合法阻塞快照");
}
