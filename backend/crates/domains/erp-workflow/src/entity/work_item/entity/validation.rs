//! 工作项构造与字段校验。

use entity_core::BaseModel;
use erp_core::common::time::Instant;
use erp_core::ids::WorkItemId;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_core::{Error, Result};
use serde::{Deserialize, Serialize};

use super::{AssignmentSource, WorkItem, WorkItemPriority, WorkItemStatus, WorkItemType};
use crate::entity::work_item::WorkItemLink;

const OBJECT_TYPE_MAX_LEN: usize = 64;
const OBJECT_ID_MAX_LEN: usize = 128;
const RESPONSIBILITY_KEY_MAX_LEN: usize = 128;
const RESPONSIBILITY_SCOPE_MAX_ITEMS: usize = 200;
const SUBJECT_VERSION_MAX_LEN: usize = 128;
const ROLE_MAX_LEN: usize = 128;
const ORGANIZATION_ID_MAX_LEN: usize = 128;
pub(super) const USER_ID_MAX_LEN: usize = 128;
const REASON_CODE_MAX_LEN: usize = 64;
const IMPACT_SUMMARY_MAX_LEN: usize = 512;
pub(super) const CLOSE_REASON_MAX_LEN: usize = 512;

/// 业务对象允许工作项引用的权威版本集合。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkItemSubjectVersions {
    values: Vec<String>,
    historical_rework: Vec<(String, String)>,
}

impl WorkItemSubjectVersions {
    /// 创建不限制对象版本的关系。
    /// 返回接受任意任务对象版本的空约束。
    pub fn unrestricted() -> Self {
        Self::default()
    }

    /// 退货单首次提交前按存量无版本方式核验，首次提交起只接受当前审批版本。
    pub fn return_approval(version: u32) -> Result<Self> {
        if version == 0 {
            return Ok(Self::unrestricted());
        }
        Self::constrained(vec![version.to_string()])
    }

    /// 创建只接受指定权威版本的关系。
    /// 返回已规范化、排序并去重的版本约束。
    ///
    /// 集合为空、任一版本为空或过长时返回错误。
    ///
    /// `values`：业务对象生产者允许的版本集合。
    pub fn constrained(values: Vec<String>) -> Result<Self> {
        if values.is_empty() {
            return Err(Error::from(crate::error::messages::work_item::REVISION_REQUIRED));
        }
        let mut normalized = values
            .into_iter()
            .map(|value| {
                normalize_required_text(
                    value,
                    crate::error::messages::work_item::CONSTRAINED_REVISION_REQUIRED,
                    SUBJECT_VERSION_MAX_LEN,
                    crate::error::messages::work_item::WORK_ITEM_OBJECT_REVISION_TOO_LONG,
                )
            })
            .collect::<Result<Vec<_>>>()?;
        normalized.sort();
        normalized.dedup();
        Ok(Self { values: normalized, historical_rework: Vec::new() })
    }

    /// 当任务对象版本被当前关系接受时返回 `true`。
    /// 无约束或命中权威版本集合时返回 `true`，否则返回 `false`。
    ///
    /// `actual`：工作项冻结的对象版本。
    pub fn accepts(&self, actual: &str) -> bool {
        self.values.is_empty() || self.values.iter().any(|expected| expected == actual)
    }

    /// 登记当前对象不可变审批快照证明的历史驳回任务版本。
    /// 仅记录该实例唯一驳回任务的精确身份，不扩大当前可执行版本集合。
    ///
    /// 不返回错误；调用方须从匹配当前对象的不可变快照取得参数。
    ///
    /// `instance_id` / `subject_version`：当前对象持久化快照中的实例及提交版本。
    pub fn register_rework_history(
        &mut self,
        instance_id: &bpm::ApprovalProcessInstanceId,
        subject_version: u32,
    ) {
        let identity = (format!("approval-rework:{instance_id}"), subject_version.to_string());
        if !self.historical_rework.contains(&identity) {
            self.historical_rework.push(identity);
        }
    }

    /// 校验当前任务版本或有不可变快照证明的已结束驳回责任。
    /// 当前版本沿原规则；历史版本只接受精确匹配且已结束的驳回任务。
    ///
    /// 不返回错误。本方法不替代当前账号、权限、对象范围和责任历史校验。
    ///
    /// `kind` / `status` / `task_id` / `actual`：持久化任务的类型、状态、身份和版本。
    pub fn accepts_task(
        &self,
        kind: WorkItemType,
        status: WorkItemStatus,
        task_id: &str,
        actual: &str,
    ) -> bool {
        self.accepts(actual)
            || (kind == WorkItemType::ApprovalRework
                && matches!(status, WorkItemStatus::Completed | WorkItemStatus::Closed)
                && self.historical_rework.iter().any(|(id, version)| id == task_id && version == actual))
    }

    /// 返回已规范化的权威版本集合。
    /// 无约束时返回空切片，否则返回排序去重后的版本。
    pub fn as_slice(&self) -> &[String] {
        &self.values
    }
}

/// 创建任务所需的责任与业务对象快照。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkItemData {
    /// 固定任务类型。
    pub work_item_type: WorkItemType,
    /// 业务对象类型。
    pub business_object_type: String,
    /// 业务对象 ID。
    pub business_object_id: String,
    /// 被处理的不可变提交或业务版本。
    pub subject_version: String,
    /// 责任角色。
    pub owner_role: String,
    /// 责任组织。
    pub owner_organization_id: String,
    /// 当前个人责任人；创建开放任务时必填。
    pub owner_user_id: String,
    /// 初始责任来源。
    pub assignment_source: AssignmentSource,
    /// 优先级。
    pub priority: WorkItemPriority,
    /// 时限。
    pub due_at: Option<Instant>,
    /// 产生原因代码。
    pub reason_code: Option<String>,
    /// 业务影响摘要。
    pub impact_summary: Option<String>,
}

impl WorkItem {
    /// 创建任务并建立初始责任事实。
    ///
    /// 开放任务必须给出唯一责任人，并立即形成 `assigned_at` 与
    /// `current_assignment_at`。
    ///
    /// 返回以当前时间为责任形成时间、且不带责任键和行范围的任务。
    ///
    /// 必填字段为空或超长，或该任务类型不能走不带责任键和行范围的通用构造时返回错误。
    ///
    /// `data`：任务责任与业务对象快照。
    pub fn new(id: WorkItemId, data: WorkItemData) -> Result<Self> {
        Self::new_at_with_optional_responsibility(id, data, None, Vec::new(), Instant::now())
    }

    /// 创建带服务端责任维度的任务。
    ///
    /// 责任维度在创建时规范化并冻结；后续转交不得修改。
    /// 客户端输入不得直接调用本入口，应用服务只能传入已注册的固定维度。
    ///
    /// 返回已冻结责任键、行范围为空的任务。
    ///
    /// 责任维度为空、字段超长，或任务基础数据无效时返回错误。
    ///
    /// `data`：任务责任与业务对象快照；`responsibility_key`：服务端责任维度。
    pub fn new_with_responsibility_key(
        id: WorkItemId,
        data: WorkItemData,
        responsibility_key: impl Into<String>,
    ) -> Result<Self> {
        let responsibility_key = normalize_responsibility_key(responsibility_key.into())?;
        Self::new_at_with_optional_responsibility(
            id,
            data,
            Some(responsibility_key),
            Vec::new(),
            Instant::now(),
        )
    }

    /// 创建带服务端责任维度与稳定业务行范围的任务。
    /// 返回责任键和责任行集合均已规范化、排序并冻结的开放任务。
    ///
    /// 责任键或行 ID 为空、字段过长、行数超过上限，或任务基础数据无效时返回错误。
    ///
    /// `data`：任务责任与业务对象快照；`responsibility_key`：参与开放唯一性的服务端稳定键。
    /// `scope_ids`：已由服务端解析、跨版本稳定的业务行 ID。
    pub fn new_with_responsibility_scope(
        id: WorkItemId,
        data: WorkItemData,
        responsibility_key: impl Into<String>,
        scope_ids: Vec<String>,
    ) -> Result<Self> {
        let responsibility_key = normalize_responsibility_key(responsibility_key.into())?;
        let scope_ids = normalize_responsibility_scope(scope_ids)?;
        Self::new_at_with_optional_responsibility(
            id,
            data,
            Some(responsibility_key),
            scope_ids,
            Instant::now(),
        )
    }

    /// 使用确定时间创建任务，供事务编排和确定性测试使用。
    /// 返回不带责任键和行范围的任务。
    ///
    /// 必填字段为空或超长，或该任务类型不能走不带责任键和行范围的通用构造时返回错误。
    ///
    /// `data`：任务责任与业务对象快照；`at`：责任形成时间。
    pub fn new_at(id: WorkItemId, data: WorkItemData, at: Instant) -> Result<Self> {
        Self::new_at_with_optional_responsibility(id, data, None, Vec::new(), at)
    }

    // 使用已规范化的可选责任键和责任范围创建任务。
    // 返回初始状态为开放且已指定到人的任务。
    //
    // 必填字段为空或超长，或任务类型与责任键、行范围不满足固定创建路径时返回错误。
    //
    // `responsibility_key`：可选服务端责任键；`responsibility_scope_ids`：已规范化的稳定业务行集合。
    // `at`：责任形成时间。
    pub(super) fn new_at_with_optional_responsibility(
        id: WorkItemId,
        data: WorkItemData,
        responsibility_key: Option<String>,
        responsibility_scope_ids: Vec<String>,
        at: Instant,
    ) -> Result<Self> {
        let normalized = NormalizedWorkItemData::try_from(data)?;
        normalized.ensure_creation_contract(responsibility_key.as_deref(), &responsibility_scope_ids)?;

        let responsibility_actor_ids = vec![normalized.owner_user_id.clone()];
        Ok(Self {
            base: BaseModel::new(id.to_string()),
            links: vec![WorkItemLink::new(&normalized.business_object_type, &normalized.business_object_id)?],
            work_item_type: normalized.work_item_type,
            approval_node_execution_id: None,
            business_object_type: normalized.business_object_type,
            business_object_id: normalized.business_object_id,
            responsibility_key,
            responsibility_scope_ids,
            subject_version: normalized.subject_version,
            status: WorkItemStatus::Open,
            owner_role: normalized.owner_role,
            owner_organization_id: normalized.owner_organization_id,
            owner_user_id: Some(normalized.owner_user_id),
            responsibility_actor_ids,
            assignment_source: normalized.assignment_source,
            assigned_at: Some(at),
            started_at: None,
            current_assignment_at: Some(at),
            last_activity_at: None,
            priority: normalized.priority,
            due_at: normalized.due_at,
            reason_code: normalized.reason_code,
            impact_summary: normalized.impact_summary,
            completed_at: None,
            completed_by: None,
            closed_at: None,
            closed_by: None,
            close_reason: None,
        })
    }

    /// 更新开放任务的业务影响摘要。
    /// 更新成功返回 `Ok(())`。
    ///
    /// 任务非开放或摘要超过长度上限时返回错误。
    ///
    /// `impact_summary`：面向用户的最新业务影响；空白值会规范化为空。
    pub fn update_impact_summary(&mut self, impact_summary: Option<String>) -> Result<()> {
        self.ensure_open()?;
        self.impact_summary = normalize_optional_text(impact_summary, "影响摘要", IMPACT_SUMMARY_MAX_LEN)?;
        Ok(())
    }

    /// 为重新释放的采购需求创建一条新的开放任务。
    /// 历史终态任务保持不变；重新释放必须形成新任务身份。
    ///
    /// 返回复制当前责任人、责任来源和冻结行范围的新开放任务。
    ///
    /// 当前任务不是采购建单终态、缺少责任人或冻结责任事实时返回错误。
    ///
    /// `subject_version`：重新释放时的销售当前版本；`impact_summary`：重新释放后的剩余数量摘要。
    pub fn successor_for_released_requirement(
        &self,
        id: WorkItemId,
        subject_version: String,
        impact_summary: Option<String>,
    ) -> Result<Self> {
        if self.work_item_type != WorkItemType::ProcurementOrderCreation {
            return Err(Error::from(
                crate::error::messages::work_item::SUCCESSOR_FOR_RELEASED_REQUIREMENT_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        if self.status == WorkItemStatus::Open {
            return Err(Error::from(crate::error::messages::work_item::HANDLE_TASK_DISALLOWED));
        }

        let responsibility_key = self
            .responsibility_key()
            .ok_or_else(|| Error::from(crate::error::messages::work_item::TASK_KEY_MISSING))?
            .to_string();
        let owner_user_id = self
            .owner_user_id
            .clone()
            .ok_or_else(|| Error::from(crate::error::messages::work_item::TASK_MISSING))?;

        Self::new_with_responsibility_scope(
            id,
            WorkItemData {
                work_item_type: WorkItemType::ProcurementOrderCreation,
                business_object_type: self.business_object_type.clone(),
                business_object_id: self.business_object_id.clone(),
                subject_version,
                owner_role: self.owner_role.clone(),
                owner_organization_id: self.owner_organization_id.clone(),
                owner_user_id,
                assignment_source: self.assignment_source,
                priority: self.priority,
                due_at: self.due_at,
                reason_code: Some("PROCUREMENT_QUANTITY_RELEASED".to_string()),
                impact_summary,
            },
            responsibility_key,
            self.responsibility_scope_ids.clone(),
        )
    }
}

// 规范化参与开放任务唯一性的服务端责任键。
// 返回去除首尾空白后的非空责任键。
//
// 责任键为空或超过长度上限时返回错误。
//
// `responsibility_key`：原始责任键。
fn normalize_responsibility_key(responsibility_key: String) -> Result<String> {
    normalize_required_text(
        responsibility_key,
        crate::error::messages::work_item::NORMALIZE_RESPONSIBILITY_KEY_NORMALIZE_REQUIRED_TEXT,
        RESPONSIBILITY_KEY_MAX_LEN,
        crate::error::messages::work_item::RESPONSIBILITY_DIMENSION_TOO_LONG,
    )
}

// 规范化服务端冻结的稳定业务行范围。
// 返回逐项去空白、排序并去重后的非空集合。
//
// 集合为空、超过最大行数，或任一 ID 为空或过长时返回错误。
//
// `scope_ids`：原始稳定业务行 ID 集合。
fn normalize_responsibility_scope(scope_ids: Vec<String>) -> Result<Vec<String>> {
    if scope_ids.is_empty() || scope_ids.len() > RESPONSIBILITY_SCOPE_MAX_ITEMS {
        return Err(Error::from(
            crate::error::messages::work_item::NORMALIZE_RESPONSIBILITY_SCOPE_SCOPE_REQUIRED,
        ));
    }
    let mut normalized = scope_ids
        .into_iter()
        .map(|scope_id| {
            normalize_required_text(
                scope_id,
                crate::error::messages::work_item::SCOPE_REQUIRED,
                OBJECT_ID_MAX_LEN,
                crate::error::messages::work_item::SCOPE_TOO_LONG,
            )
        })
        .collect::<Result<Vec<_>>>()?;
    normalized.sort();
    normalized.dedup();
    Ok(normalized)
}

struct NormalizedWorkItemData {
    work_item_type: WorkItemType,
    business_object_type: String,
    business_object_id: String,
    subject_version: String,
    owner_role: String,
    owner_organization_id: String,
    owner_user_id: String,
    assignment_source: AssignmentSource,
    priority: WorkItemPriority,
    due_at: Option<Instant>,
    reason_code: Option<String>,
    impact_summary: Option<String>,
}

impl NormalizedWorkItemData {
    // 创建任务入库前按真实类型核对固定创建入口、责任键与行范围，不接受错误形状的任务。
    fn ensure_creation_contract(&self, responsibility_key: Option<&str>, scope_ids: &[String]) -> Result<()> {
        if self.work_item_type == WorkItemType::DocumentApproval {
            return Err(Error::from(crate::error::messages::work_item::APPROVAL_TASK_REQUIRED));
        }

        if self.work_item_type == WorkItemType::SupplierPortalReview
            && (self.business_object_type != "supplier_portal_request"
                || responsibility_key
                    != Some(format!("supplier_portal_request:{}", self.business_object_id).as_str()))
        {
            return Err(Error::from(crate::error::messages::work_item::SUPPLIER_TASK_KEY_REQUIRED));
        }

        if self.work_item_type == WorkItemType::PurchaseDirectReturn
            && (self.business_object_type != "purchase_order"
                || self.owner_role != "role-procurement"
                || !responsibility_key.is_some_and(|key| {
                    key.strip_prefix("purchase_direct_return:").is_some_and(|case_id| !case_id.is_empty())
                }))
        {
            return Err(Error::from(crate::error::messages::work_item::CUSTOMER_TASK_REQUIRED));
        }

        if self.work_item_type == WorkItemType::SalesReturnWarehouseInspection
            && (self.business_object_type != "sales_order"
                || !responsibility_key.is_some_and(|key| {
                    key.strip_prefix("sales_return_warehouse_inspection:")
                        .is_some_and(|case_id| !case_id.is_empty())
                }))
        {
            return Err(Error::from(crate::error::messages::work_item::RETURN_ACCEPTANCE_REQUIRED));
        }

        if self.work_item_type == WorkItemType::SalesReturnReshipExecution
            && (self.business_object_type != "sales_order"
                || !responsibility_key.is_some_and(|key| {
                    key.strip_prefix("sales_return_reship_execution:")
                        .is_some_and(|case_id| !case_id.is_empty())
                }))
        {
            return Err(Error::from(crate::error::messages::work_item::FULFILLMENT_TASK_FAILED));
        }

        if self.work_item_type == WorkItemType::PurchaseReturnOutbound
            && (self.business_object_type != "purchase_order"
                || !responsibility_key.is_some_and(|key| {
                    key.strip_prefix("purchase_return_outbound:").is_some_and(|order_id| !order_id.is_empty())
                }))
        {
            return Err(Error::from(crate::error::messages::work_item::PURCHASE_RETURN_TASK_REQUIRED));
        }

        if self.work_item_type == WorkItemType::PurchaseReturnArrange
            && (self.business_object_type != "purchase_order"
                || self.owner_role != "role-procurement"
                || !responsibility_key.is_some_and(|key| {
                    key.strip_prefix("purchase_return_arrange:").is_some_and(|case_id| !case_id.is_empty())
                }))
        {
            return Err(Error::from(
                crate::error::messages::work_item::PURCHASE_RETURN_TASK_BINDING_REQUIRED,
            ));
        }

        if matches!(
            self.work_item_type,
            WorkItemType::SalesReturnCustomerRefund | WorkItemType::SalesReturnRedInvoice
        ) && self.business_object_type != "sales_order"
        {
            return Err(Error::from(crate::error::messages::work_item::SALES_RETURN_TASK_REQUIRED));
        }

        if self.work_item_type == WorkItemType::PurchaseSourceUpdate
            && (self.business_object_type != "purchase_order"
                || responsibility_key
                    != Some(format!("purchase_source_update:{}", self.business_object_id).as_str()))
        {
            return Err(Error::from(crate::error::messages::work_item::PROCUREMENT_UPDATE_REQUIRED));
        }
        if self.work_item_type == WorkItemType::PurchasePaymentArrangement
            && (self.business_object_type != "purchase_order"
                || responsibility_key
                    != Some(format!("purchase_payment_arrangement:{}", self.business_object_id).as_str()))
        {
            return Err(Error::from(crate::error::messages::work_item::PAYMENT_TASK_REQUIRED));
        }

        if self.work_item_type == WorkItemType::ApprovalRework
            && (self.work_item_type.brief_relation(&self.business_object_type).is_none()
                || !responsibility_key
                    .is_some_and(|key| key.starts_with("approval_rework:") && key.len() > 16)
                || self.owner_role != "approval_submitter")
        {
            return Err(Error::from(crate::error::messages::work_item::HANDLE_APPROVAL_INSTANCE_REQUIRED));
        }

        self.ensure_scope_contract(responsibility_key, scope_ids)?;
        if matches!(
            self.work_item_type,
            WorkItemType::FulfillmentOperation
                | WorkItemType::CustomerAcceptanceRegistration
                | WorkItemType::PurchaseReturnRefund
                | WorkItemType::PurchaseReturnInvoice
                | WorkItemType::SalesReturnCustomerRefund
                | WorkItemType::SalesReturnRedInvoice
                | WorkItemType::SupplierPaymentExecution
                | WorkItemType::SalesInvoiceExecution
        ) && responsibility_key.is_none()
        {
            return Err(Error::from(crate::error::messages::work_item::TASK_KEY_REQUIRED));
        }
        Ok(())
    }
    fn ensure_scope_contract(&self, responsibility_key: Option<&str>, scope_ids: &[String]) -> Result<()> {
        let scoped = matches!(
            self.work_item_type,
            WorkItemType::ProcurementOrderCreation | WorkItemType::SalesInquiryProcessing
        );
        if scoped && (responsibility_key.is_none() || scope_ids.is_empty()) {
            return Err(Error::from(crate::error::messages::work_item::PROCUREMENT_TASK_REQUIRED));
        }
        if !scoped && !scope_ids.is_empty() {
            return Err(Error::from(
                crate::error::messages::work_item::ENSURE_SCOPE_CONTRACT_REQUIRES_ELIGIBLE_STATE,
            ));
        }
        if self.work_item_type == WorkItemType::SalesInquiryProcessing
            && self.business_object_type != "sales_inquiry"
        {
            return Err(Error::from(crate::error::messages::work_item::INQUIRY_TASK_REQUIRED));
        }
        Ok(())
    }
}

impl TryFrom<WorkItemData> for NormalizedWorkItemData {
    type Error = Error;

    // 把 `WorkItemData` 规范成创建任务用的字段快照。
    //
    // 成功时返回 `NormalizedWorkItemData`。必填文本去掉首尾空白；`reason_code` 与
    // `impact_summary` 缺省或去掉空白后为空时为 `None`。`work_item_type`、
    // `assignment_source`、`priority` 与 `due_at` 原样保留。
    //
    // 必填文本去掉空白后为空或超过长度上限时，按字段返回对应文案：
    // `business_object_type` 为「业务对象类型不能为空」或「业务对象类型过长」；
    // `business_object_id` 为「业务对象ID不能为空」或「业务对象ID过长」；
    // `subject_version` 为「对象版本不能为空」或「对象版本过长」；
    // `owner_role` 为「责任角色不能为空」或「责任角色过长」；
    // `owner_organization_id` 为「责任组织不能为空」或「责任组织过长」；
    // `owner_user_id` 为「责任人不能为空」或「责任人过长」。
    // `reason_code` 超过 `REASON_CODE_MAX_LEN` 时返回「原因代码长度不符合要求」；
    // `impact_summary` 超过 `IMPACT_SUMMARY_MAX_LEN` 时返回「影响摘要长度不符合要求」。
    // 这两项缺省或空白不是错误。
    //
    // `data`：尚未规范化的任务创建数据。
    fn try_from(data: WorkItemData) -> Result<Self> {
        Ok(Self {
            work_item_type: data.work_item_type,
            business_object_type: normalize_required_text(
                data.business_object_type,
                crate::error::messages::work_item::OBJECT_REQUIRED,
                OBJECT_TYPE_MAX_LEN,
                crate::error::messages::work_item::OBJECT_TOO_LONG,
            )?,
            business_object_id: normalize_required_text(
                data.business_object_id,
                crate::error::messages::shared::OBJECT_REQUIRED,
                OBJECT_ID_MAX_LEN,
                crate::error::messages::shared::OBJECT_TOO_LONG,
            )?,
            subject_version: normalize_required_text(
                data.subject_version,
                crate::error::messages::work_item::OBJECT_REVISION_REQUIRED,
                SUBJECT_VERSION_MAX_LEN,
                crate::error::messages::work_item::OBJECT_REVISION_TOO_LONG,
            )?,
            owner_role: normalize_required_text(
                data.owner_role,
                crate::error::messages::shared::ROLE_REQUIRED,
                ROLE_MAX_LEN,
                crate::error::messages::shared::ROLE_TOO_LONG,
            )?,
            owner_organization_id: normalize_required_text(
                data.owner_organization_id,
                crate::error::messages::shared::ORGANIZATION_REQUIRED,
                ORGANIZATION_ID_MAX_LEN,
                crate::error::messages::shared::ORGANIZATION_TOO_LONG,
            )?,
            owner_user_id: normalize_required_text(
                data.owner_user_id,
                crate::error::messages::work_item::TRY_FROM_NORMALIZE_REQUIRED_TEXT,
                USER_ID_MAX_LEN,
                crate::error::messages::work_item::VALIDATION_NORMALIZE_REQUIRED_TEXT,
            )?,
            assignment_source: data.assignment_source,
            priority: data.priority,
            due_at: data.due_at,
            reason_code: normalize_optional_text(data.reason_code, "原因代码", REASON_CODE_MAX_LEN)?,
            impact_summary: normalize_optional_text(data.impact_summary, "影响摘要", IMPACT_SUMMARY_MAX_LEN)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::WorkItemId;

    use super::super::{
        AssignmentSource, WorkItem, WorkItemData, WorkItemStatus, WorkItemSubjectVersions, WorkItemType,
        direct_data,
    };
    #[test]
    fn subject_version_value_objects_fail_closed() {
        let versions = WorkItemSubjectVersions::constrained(vec![
            "v2".to_string(),
            " v1 ".to_string(),
            "v2".to_string(),
        ])
        .unwrap();
        assert_eq!(versions.as_slice(), &["v1".to_string(), "v2".to_string()]);
        assert!(versions.accepts("v1"));
        assert!(!versions.accepts("v3"));
        assert!(WorkItemSubjectVersions::constrained(vec![" ".to_string()]).is_err());
        assert!(WorkItemSubjectVersions::unrestricted().accepts("any"));
    }

    #[test]
    fn open_task_requires_personal_owner() {
        let item =
            WorkItem::new_at(WorkItemId::new("wi-1"), direct_data(), Instant::from_unix_secs(100)).unwrap();
        assert_eq!(item.status, WorkItemStatus::Open);
        assert_eq!(item.owner_user_id.as_deref(), Some("alice"));
        assert_eq!(item.responsibility_actor_ids, vec!["alice".to_string()]);
        let missing = WorkItemData { owner_user_id: "   ".to_string(), ..direct_data() };
        assert!(WorkItem::new_at(WorkItemId::new("wi-2"), missing, Instant::from_unix_secs(100)).is_err());
    }

    #[test]
    fn procurement_task_cannot_bypass_frozen_scope_constructor() {
        let data = WorkItemData { work_item_type: WorkItemType::ProcurementOrderCreation, ..direct_data() };
        assert!(
            WorkItem::new_at(WorkItemId::new("wi-procurement"), data.clone(), Instant::from_unix_secs(100),)
                .is_err()
        );
        assert!(
            WorkItem::new_with_responsibility_key(
                WorkItemId::new("wi-procurement-key"),
                data,
                "sales-lines:key",
            )
            .is_err()
        );
    }

    // 验证：采购依据更新任务只接受采购单对象和按采购单冻结的责任键。
    #[test]
    fn purchase_source_update_requires_purchase_identity_key() {
        let data = WorkItemData {
            work_item_type: WorkItemType::PurchaseSourceUpdate,
            business_object_type: "purchase_order".to_string(),
            business_object_id: "po-1".to_string(),
            ..direct_data()
        };
        assert!(
            WorkItem::new_at(WorkItemId::new("wi-1"), data.clone(), Instant::from_unix_secs(100)).is_err()
        );
        assert!(
            WorkItem::new_with_responsibility_key(
                WorkItemId::new("wi-2"),
                data.clone(),
                "purchase_source_update:po-2"
            )
            .is_err()
        );
        let wrong_object = WorkItemData { business_object_type: "sales_order".to_string(), ..data.clone() };
        assert!(
            WorkItem::new_with_responsibility_key(
                WorkItemId::new("wi-3"),
                wrong_object,
                "purchase_source_update:po-1"
            )
            .is_err()
        );

        let mut item = WorkItem::new_with_responsibility_key(
            WorkItemId::new("wi-4"),
            data,
            "purchase_source_update:po-1",
        )
        .unwrap();
        assert!(item.complete_when_requirement_satisfied(Instant::from_unix_secs(110)).is_err());
        item.complete_when_source_updated(Instant::from_unix_secs(120)).unwrap();
        assert_eq!(item.status, WorkItemStatus::Completed);
        assert_eq!(item.completed_by.as_deref(), Some("__system__"));
        assert!(item.complete_when_source_updated(Instant::from_unix_secs(130)).is_err());
    }

    // 验证：其他任务类型不能按采购依据处理完成自动完成。
    #[test]
    fn source_update_completion_rejects_other_types() {
        let mut item =
            WorkItem::new_at(WorkItemId::new("wi-1"), direct_data(), Instant::from_unix_secs(100)).unwrap();
        assert!(item.complete_when_source_updated(Instant::from_unix_secs(120)).is_err());
    }

    #[test]
    fn responsibility_scope_is_normalized_and_system_completion_preserves_history() {
        let mut item = WorkItem::new_with_responsibility_scope(
            WorkItemId::new("wi-procurement"),
            WorkItemData { work_item_type: WorkItemType::ProcurementOrderCreation, ..direct_data() },
            " sales-lines:key ",
            vec![" line-b ".to_string(), "line-a".to_string(), "line-a".to_string()],
        )
        .unwrap();
        assert_eq!(item.responsibility_key(), Some("sales-lines:key"));
        assert_eq!(item.responsibility_scope_ids(), &["line-a".to_string(), "line-b".to_string()]);
        item.update_impact_summary(Some(" 剩余 6 件待采购 ".to_string())).unwrap();
        assert_eq!(item.impact_summary.as_deref(), Some("剩余 6 件待采购"));

        item.complete_when_requirement_satisfied(Instant::from_unix_secs(120)).unwrap();
        assert_eq!(item.status, WorkItemStatus::Completed);
        assert_eq!(item.completed_by.as_deref(), Some("__system__"));
        assert_eq!(item.owner_user_id.as_deref(), Some("alice"));
        assert!(item.complete_when_requirement_satisfied(Instant::from_unix_secs(130)).is_err());

        let successor = item
            .successor_for_released_requirement(
                WorkItemId::new("wi-procurement-released"),
                "sales-revision-2".to_string(),
                Some("剩余 4 件待采购".to_string()),
            )
            .unwrap();
        assert_eq!(item.status, WorkItemStatus::Completed);
        assert_eq!(successor.base.id, "wi-procurement-released");
        assert_eq!(successor.status, WorkItemStatus::Open);
        assert_eq!(successor.subject_version, "sales-revision-2");
        assert_eq!(successor.owner_user_id.as_deref(), Some("alice"));
        assert_eq!(successor.assignment_source, AssignmentSource::SystemRule);
        assert_eq!(successor.responsibility_key(), Some("sales-lines:key"));
        assert_eq!(successor.responsibility_scope_ids(), item.responsibility_scope_ids());
        assert_eq!(successor.reason_code.as_deref(), Some("PROCUREMENT_QUANTITY_RELEASED"));
        assert_eq!(successor.impact_summary.as_deref(), Some("剩余 4 件待采购"));
    }

    #[test]
    fn responsibility_scope_rejects_empty_lines() {
        assert!(
            WorkItem::new_with_responsibility_scope(
                WorkItemId::new("wi-empty"),
                WorkItemData { work_item_type: WorkItemType::ProcurementOrderCreation, ..direct_data() },
                "sales-lines:key",
                Vec::new(),
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod rework_history_tests {
    use super::*;

    #[test]
    fn returns_accept_legacy_unversioned_and_then_only_the_current_approval() {
        assert!(WorkItemSubjectVersions::return_approval(0).unwrap().accepts("historical"));
        let current = WorkItemSubjectVersions::return_approval(3).unwrap();
        assert!(current.accepts("3"));
        assert!(!current.accepts("2"));
        assert!(!current.accepts("historical"));
    }

    #[test]
    fn archived_rework_identity_never_authorizes_old_open_or_execution_tasks() {
        let mut versions = WorkItemSubjectVersions::constrained(vec!["2".into()]).unwrap();
        versions.register_rework_history(&bpm::ApprovalProcessInstanceId::new("v1"), 1);
        for status in [WorkItemStatus::Closed, WorkItemStatus::Completed] {
            assert!(versions.accepts_task(WorkItemType::ApprovalRework, status, "approval-rework:v1", "1"));
            assert!(!versions.accepts_task(
                WorkItemType::ApprovalRework,
                status,
                "approval-rework:other",
                "1"
            ));
            assert!(!versions.accepts_task(WorkItemType::ApprovalRework, status, "approval-rework:v1", "0"));
            assert!(!versions.accepts_task(
                WorkItemType::SupplierPaymentExecution,
                status,
                "approval-rework:v1",
                "1"
            ));
        }
        assert!(!versions.accepts_task(
            WorkItemType::ApprovalRework,
            WorkItemStatus::Open,
            "approval-rework:v1",
            "1"
        ));
        assert!(!versions.accepts("1"));
        assert!(versions.accepts("2"));
    }
}
