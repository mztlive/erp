//! 统一任务中心请求参数与响应视图（全量对齐 Tier A + Tier B 任务模型）。

use serde::{Deserialize, Serialize};
use validator::Validate;

/// 任务来源分类（对应各所属领域的持久化源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskCenterSource {
    BackgroundJob,
    ContractImport,
    CatalogAdoptionBatch,
    SalesSelectionPrepare,
}

/// 面向前端展示与行动引导的任务族。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskCenterFamily {
    Export,
    PreviewImport,
    BatchWrite,
    RowImport,
    BusinessTask,
}

/// 统一任务生命周期状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskCenterStatus {
    Pending,
    Running,
    PartiallySucceeded,
    Succeeded,
    Failed,
    Cancelled,
    ReviewPending,
}

/// 业务实际生效状态，用于回答“数据是否已写入业务单据/主数据”。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BusinessEffectStatus {
    NoneReadonly,
    NotYetApplied,
    PartiallyApplied,
    FullyApplied,
    UnknownNeedsReconcile,
}

/// 个人任务中心分页筛选查询参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize, Validate)]
pub struct TaskCenterListParams {
    #[validate(range(min = 1, message = "页码必须大于0"))]
    pub page: Option<u64>,
    #[validate(range(min = 1, max = 100, message = "分页大小必须在1-100之间"))]
    pub page_size: Option<u32>,
    #[serde(default)]
    pub active_only: bool,
    pub attention_only: Option<bool>,
    pub family: Option<TaskCenterFamily>,
    /// 角标或页签只读取计数，保留筛选后的 `total`，不返回任务明细。
    #[serde(default)]
    pub counts_only: bool,
}

impl TaskCenterListParams {
    /// 解析生效页码（缺省为第 1 页）。
    pub fn resolved_page(&self) -> u64 {
        self.page.unwrap_or(1)
    }

    /// 解析生效分页大小（缺省为 20）。
    pub fn resolved_page_size(&self) -> u32 {
        self.page_size.unwrap_or(20)
    }
}

/// 统一任务中心单条任务视图（含进度、生效语义、防误操作引导与直达路由）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskCenterItemView {
    pub id: String,
    pub source: TaskCenterSource,
    pub task_no: String,
    pub task_family: TaskCenterFamily,
    pub domain_job_type: String,
    pub transfer_kind: Option<String>,
    pub title: String,
    pub file_name: Option<String>,
    pub status: TaskCenterStatus,
    pub is_active: bool,
    pub needs_attention: bool,
    pub stage: Option<String>,
    pub stage_label: Option<String>,
    pub business_effect_status: BusinessEffectStatus,
    pub resume_state: Option<String>,
    pub can_cancel: bool,
    pub can_recover: bool,
    pub can_download: bool,
    pub total_count: u64,
    pub processed_count: u64,
    pub success_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    pub unknown_count: u64,
    pub error_summary: Option<String>,
    pub target_route: Option<String>,
    pub result_expires_at: Option<u64>,
    pub started_at: Option<u64>,
    pub finished_at: Option<u64>,
    pub created_at: u64,
    pub version: Option<u64>,
    pub detail_meta: Option<serde_json::Value>,
}

/// 统一任务中心分页响应（`active_count` 与 `attention_count` 始终统计当前用户全量任务）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskCenterPageView {
    pub items: Vec<TaskCenterItemView>,
    pub total: i64,
    pub page: u64,
    pub page_size: u32,
    pub active_count: u64,
    pub attention_count: u64,
}
