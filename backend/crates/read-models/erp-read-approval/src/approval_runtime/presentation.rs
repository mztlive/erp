//! 单据详情共用的审批展示容器、定义摘要与历史分页合同。

use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use serde::Serialize;

use super::{DocumentApprovalHistoryItemView, DocumentApprovalInstanceView, DocumentApprovalNodeView};

/// 单据详情返回的统一只读审批结构。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DocumentApprovalView<
    Instance = DocumentApprovalInstanceView,
    HistoryItem = DocumentApprovalHistoryItemView,
> {
    /// `PROCESS_REQUIRED` 或 `NO_APPROVAL`。
    pub requirement: String,
    /// 创建时冻结的定义摘要；未绑定为空。
    pub definition: Option<DocumentApprovalDefinitionView>,
    /// 已启动后的实例摘要；未提交为空。
    pub instance: Option<Instance>,
    /// 有界最近历史。
    pub recent_history: Vec<HistoryItem>,
    /// 完整历史分页游标。
    pub history_page: DocumentApprovalHistoryPageView,
    /// 服务端允许的动作；不含选择定义或审批人。
    pub allowed_actions: Vec<String>,
}

/// 绑定定义只读摘要。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DocumentApprovalDefinitionView {
    /// 定义主键。
    pub id: String,
    /// 定义名称。
    pub name: String,
    /// 定义业务版本。
    pub version: u32,
    /// 节点摘要。单据详情不展开审批人。
    pub nodes: Vec<DocumentApprovalNodeView>,
}

impl From<&ApprovalDefinitionBinding> for DocumentApprovalDefinitionView {
    fn from(binding: &ApprovalDefinitionBinding) -> Self {
        Self {
            id: binding.approval_process_definition_id.as_ref().to_string(),
            name: String::new(),
            version: binding.approval_definition_version,
            nodes: Vec::new(),
        }
    }
}

impl DocumentApprovalDefinitionView {
    /// 初始化单据审批所用的定义摘要，版本和节点由调用方按绑定事实填入。
    ///
    /// # 参数
    /// * `id` - 定义主键
    /// * `name` - 定义名称
    ///
    /// # 返回
    /// 返回版本为零、节点为空的摘要。
    pub fn new(id: String, name: String) -> Self {
        Self { id, name, version: 0, nodes: Vec::new() }
    }

    /// 组装绑定定义摘要时填入定义业务版本。
    ///
    /// # 参数
    /// * `version` - 定义业务版本
    pub fn with_version(mut self, version: u32) -> Self {
        self.version = version;
        self
    }

    /// 组装绑定定义摘要时填入节点摘要。
    ///
    /// # 参数
    /// * `nodes` - 节点摘要
    pub fn with_nodes(mut self, nodes: Vec<DocumentApprovalNodeView>) -> Self {
        self.nodes = nodes;
        self
    }
}

/// 完整历史分页。
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct DocumentApprovalHistoryPageView {
    /// 下一页游标。
    pub next_cursor: Option<String>,
    /// 是否还有更多。
    pub has_more: bool,
}
