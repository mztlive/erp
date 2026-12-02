//! 流程定义图与冻结指派的模型错误。

use super::model::ModelError;

impl ModelError {
    pub(crate) const INSTANCE_ASSIGNMENT_DEFINITION_MISMATCH: Self =
        Self::InvalidField("实例指派与定义不匹配");
    pub(crate) const INVALID_INSTANCE_ASSIGNMENT_COUNT: Self = Self::InvalidField("实例节点指派缺失或重复");
    pub(crate) const INSTANCE_ASSIGNMENT_OWNER_MISMATCH: Self = Self::InvalidField("实例指派归属不一致");
    pub(crate) const DUPLICATE_INSTANCE_BINDING_ID: Self = Self::InvalidField("实例审批人绑定主键不得重复");
    pub(crate) const NODE_CANNOT_SKIP: Self = Self::InvalidField("定义节点不允许自动跳过");
    pub(crate) const INVALID_FROZEN_ASSIGNMENT_RESOLUTION: Self =
        Self::InvalidField("动态指派冻结依据缺失或不一致");
    pub(crate) const SPECIFIC_ASSIGNEE_BINDING_MISMATCH: Self =
        Self::InvalidField("指定审批人与实例绑定不一致");
    pub(crate) const INSTANCE_ASSIGNEE_SET_MISMATCH: Self = Self::InvalidField("实例审批人集合不一致");
    pub(crate) const LINEAR_TRANSITION_ID_COUNT_MISMATCH: Self = Self::InvalidField("线性连线身份数量不匹配");
    pub(crate) const EMPTY_LINEAR_GRAPH: Self = Self::InvalidField("线性流程至少需要一个节点");
    pub(crate) const DUPLICATE_NODE_KEY: Self = Self::InvalidField("节点键不能重复");
    pub(crate) const NODE_ORDER_MUST_START_AT_ONE: Self = Self::InvalidField("节点顺序必须从 1 开始");
    pub(crate) const MISSING_EXISTING_NODE_ID: Self = Self::InvalidField("已有节点ID不能为空");
    pub(crate) const MISSING_NEW_NODE_ID: Self = Self::InvalidField("新节点ID不能为空");
    pub(crate) const COPIED_NODE_ID_COUNT_MISMATCH: Self = Self::InvalidField("复制节点身份数量不匹配");
    pub(crate) const DEFINITION_NODE_CANNOT_STORE_SKIP: Self =
        Self::InvalidField("定义节点不能保存运行时跳过状态");
    pub(crate) const INVALID_NODE_COUNT: Self = Self::InvalidField("审批节点数量必须在 1 到 20 之间");
    pub(crate) const INVALID_NODE_ORDER: Self = Self::InvalidField("节点顺序必须从 1 连续且无重复");
    pub(crate) const DUPLICATE_NODE_ID: Self = Self::InvalidField("节点ID不能重复");
    pub(crate) const NODE_NOT_IN_CURRENT_DRAFT: Self =
        Self::InvalidField("节点不属于当前草稿，不能跨定义引用或改写已删除节点");
    pub(crate) const NODE_DEFINITION_MISMATCH: Self = Self::InvalidField("节点归属定义不一致");
    pub(crate) const ENTRY_NODE_NOT_IN_GRAPH: Self = Self::InvalidField("入口节点必须存在于节点集合");
    pub(crate) const ENTRY_NODE_NOT_FIRST: Self = Self::InvalidField("入口必须是顺序第一节点");
    pub(crate) const ALL_NODES_OPTIONAL: Self = Self::InvalidField("至少一个审批节点不能配置自动跳过");
    pub(crate) const UNPUBLISHED_DEFINITION_BINDING: Self = Self::InvalidStatus("只有已发布定义可以绑定");
    pub(crate) const LEGACY_REJECTION_TARGET_NOT_ENTRY: Self =
        Self::InvalidTransition("历史驳回连线必须指向入口");
    pub(crate) const MISSING_DECISION_TRANSITION: Self = Self::InvalidTransition("审批定义缺少决定连线");
    pub(crate) const DUPLICATE_DECISION_TRANSITION: Self =
        Self::InvalidTransition("审批定义存在重复决定连线");
    pub(crate) const TRANSITION_DEFINITION_MISMATCH: Self = Self::InvalidTransition("连线归属定义不一致");
    pub(crate) const NONLINEAR_TRANSITIONS: Self = Self::InvalidTransition("连线与线性生成器结果不一致");
}
