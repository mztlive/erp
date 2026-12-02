//! 已登记的 22 种单据使用穷尽审批政策（见 `ALL_DOCUMENT_TYPES`）。
//!
//! 政策由代码注册，禁止默认政策、Noop 动作或复制 `process_kind.rs` 映射。

use bpm::ProcessKind;
use erp_permissions::{Permission, approval_admin};

use super::process_kind::process_kind_of;
pub use crate::entity::approval_integration::ApprovalDomainAction;
use crate::entity::document_registry::DocumentType;
use crate::error::{Error, ErrorCode, Result};

/// 历史销售单草稿可能仍带有的采购确认用途键。发布不再要求，保存时清除。
pub const SALES_ORDER_PROCUREMENT_CONFIRMATION: &str = "SALES_ORDER_PROCUREMENT_CONFIRMATION";

/// 已登记的 22 种单据类型，复用实体层权威穷尽集合。
pub const ALL_DOCUMENT_TYPES: [DocumentType; 22] = DocumentType::ALL;

const NO_PURPOSES: &[ApprovalNodePurpose] = &[];

/// 全部快照表共享的公共前缀字段（顺序固定，变更时三表同步生效）。
const SNAPSHOT_COMMON_PREFIX: &[ApprovalSubjectSnapshotField] = &[
    ApprovalSubjectSnapshotField::DocumentNo,
    ApprovalSubjectSnapshotField::ResponsibleOrgId,
    ApprovalSubjectSnapshotField::SubmittedBy,
    ApprovalSubjectSnapshotField::SubmittedAt,
    ApprovalSubjectSnapshotField::CounterpartyOptional,
];

const SALES_PURCHASE_SNAPSHOT: &[ApprovalSubjectSnapshotField] = &[
    ApprovalSubjectSnapshotField::DocumentNo,
    ApprovalSubjectSnapshotField::ResponsibleOrgId,
    ApprovalSubjectSnapshotField::SubmittedBy,
    ApprovalSubjectSnapshotField::SubmittedAt,
    ApprovalSubjectSnapshotField::CounterpartyOptional,
    ApprovalSubjectSnapshotField::TotalAmount,
    ApprovalSubjectSnapshotField::TotalQuantity,
    ApprovalSubjectSnapshotField::LineCount,
];
const FINANCE_SNAPSHOT: &[ApprovalSubjectSnapshotField] = &[
    ApprovalSubjectSnapshotField::DocumentNo,
    ApprovalSubjectSnapshotField::ResponsibleOrgId,
    ApprovalSubjectSnapshotField::SubmittedBy,
    ApprovalSubjectSnapshotField::SubmittedAt,
    ApprovalSubjectSnapshotField::CounterpartyOptional,
    ApprovalSubjectSnapshotField::TotalAmount,
    ApprovalSubjectSnapshotField::LineCount,
];
const STOCK_SNAPSHOT: &[ApprovalSubjectSnapshotField] = &[
    ApprovalSubjectSnapshotField::DocumentNo,
    ApprovalSubjectSnapshotField::ResponsibleOrgId,
    ApprovalSubjectSnapshotField::SubmittedBy,
    ApprovalSubjectSnapshotField::SubmittedAt,
    ApprovalSubjectSnapshotField::CounterpartyOptional,
    ApprovalSubjectSnapshotField::TotalQuantity,
    ApprovalSubjectSnapshotField::LineCount,
];

// 调试构建检查三张快照表与唯一登记的公共前缀一致，及早发现政策漂移；发布构建不执行断言。
fn debug_assert_snapshot_prefixes() {
    debug_assert_eq!(&SALES_PURCHASE_SNAPSHOT[..SNAPSHOT_COMMON_PREFIX.len()], SNAPSHOT_COMMON_PREFIX);
    debug_assert_eq!(&FINANCE_SNAPSHOT[..SNAPSHOT_COMMON_PREFIX.len()], SNAPSHOT_COMMON_PREFIX);
    debug_assert_eq!(&STOCK_SNAPSHOT[..SNAPSHOT_COMMON_PREFIX.len()], SNAPSHOT_COMMON_PREFIX);
}

/// 单据类型审批要求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalRequirement {
    /// 该类型不启动审批。
    NoApproval,
    /// 创建单据前必须存在可绑定的已发布定义。
    ProcessRequired,
}

/// 发布时必须满足的 ERP 节点用途。当前政策均不要求用途。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalNodePurpose {
    /// 历史 `SalesOrder` 采购确认用途，仅用于识别遗留数据。
    SalesOrderProcurementConfirmation,
}

impl ApprovalNodePurpose {
    /// 取得稳定用途键。
    /// 返回合同签署的用途代码。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SalesOrderProcurementConfirmation => SALES_ORDER_PROCUREMENT_CONFIRMATION,
        }
    }
}

/// 冻结提交版本的权威来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalSubjectVersionSource {
    /// `sales_order_submission.submission_no`。
    SalesOrderSubmissionNo,
    /// `sales_change_submission.submission_no`。
    SalesChangeSubmissionNo,
    /// 业务实体 `approval_subject_version`。
    EntityApprovalSubjectVersion,
}

/// 启动时冻结的有界快照字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalSubjectSnapshotField {
    /// 单据业务编号。
    DocumentNo,
    /// 责任组织。
    ResponsibleOrgId,
    /// 提交人。
    SubmittedBy,
    /// 提交时间。
    SubmittedAt,
    /// 可空对手方。
    CounterpartyOptional,
    /// 金额合计。
    TotalAmount,
    /// 数量合计。
    TotalQuantity,
    /// 行数。
    LineCount,
}

/// 审批任务 `owner_role` 的稳定语义标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkItemOwnerRole {
    value: &'static str,
}

impl WorkItemOwnerRole {
    /// 取得稳定责任角色标签。
    /// 返回 `<prefix>_approver`。
    pub fn as_str(self) -> &'static str {
        self.value
    }
}

/// 审批任务责任组织来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerOrganizationSource {
    /// 取 `subject_snapshot.responsible_org_id`。
    SubjectSnapshotResponsibleOrgId,
}

/// 定义期与运行期的审批人资格策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApproverEligibilityPolicy {
    /// 后台有效账号且具备静态 `approval_instance:decide`。
    ActiveBackofficeWithDecidePermission,
}

/// 提交人、经办人与审批人之间的岗位分离。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeparationOfDutiesPolicy {
    /// 允许提交人担任已配置的审批人；仍须满足审批资格并执行节点决定。
    AllowSubmitterAsApprover,
    /// 禁止提交人审批自己的提交；节点间允许同一审批人。
    ForbidSubmitterAsApprover,
}

/// 无审批政策。只含单据类型、要求与流程种类。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoApprovalPolicy {
    /// 固定单据类型。
    pub document_type: DocumentType,
    /// 对应 BPM 流程种类。
    pub process_kind: ProcessKind,
}

/// 必须审批的完整运行政策。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessRequiredApprovalPolicy {
    /// 固定单据类型。
    pub document_type: DocumentType,
    /// 对应 BPM 流程种类。
    pub process_kind: ProcessKind,
    /// 类型级定义管理权限。
    pub definition_admin_permission: Permission,
    /// 类型级运行管理权限。
    pub runtime_admin_permission: Permission,
    /// 审批人资格策略。
    pub approver_eligibility_policy: ApproverEligibilityPolicy,
    /// 岗位分离策略。
    pub separation_of_duties_policy: SeparationOfDutiesPolicy,
    /// 发布时必须恰好满足的用途集合。销售单与其它必须审批类型均为空。
    pub required_node_purposes: &'static [ApprovalNodePurpose],
    /// 提交版本权威来源。
    pub subject_version_source: ApprovalSubjectVersionSource,
    /// 启动快照字段。
    pub subject_snapshot_fields: &'static [ApprovalSubjectSnapshotField],
    /// WorkItem 责任角色。
    pub work_item_owner_role: WorkItemOwnerRole,
    /// WorkItem 责任组织来源。
    pub owner_organization_source: OwnerOrganizationSource,
    /// 提交并启动动作。
    pub start_action: ApprovalDomainAction,
    /// 最终通过动作。
    pub final_approve_action: ApprovalDomainAction,
    /// 终态驳回动作。
    pub on_reject: ApprovalDomainAction,
    /// 撤回与受阻取消动作。
    pub cancel_action: ApprovalDomainAction,
}

/// 合同 §4.3 的穷尽政策。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentApprovalPolicy {
    /// 无需审批。
    NoApproval(NoApprovalPolicy),
    /// 必须审批。
    ProcessRequired(ProcessRequiredApprovalPolicy),
}

impl DocumentApprovalPolicy {
    /// 返回审批要求。
    /// 返回 `NO_APPROVAL` 或 `PROCESS_REQUIRED`。
    pub fn requirement(&self) -> ApprovalRequirement {
        match self {
            Self::NoApproval(_) => ApprovalRequirement::NoApproval,
            Self::ProcessRequired(_) => ApprovalRequirement::ProcessRequired,
        }
    }

    /// 返回对应流程种类。
    /// 返回已冻结映射的 `ProcessKind`。
    pub fn process_kind(&self) -> ProcessKind {
        match self {
            Self::NoApproval(policy) => policy.process_kind,
            Self::ProcessRequired(policy) => policy.process_kind,
        }
    }

    /// 返回单据类型。
    /// 返回政策绑定的 `DocumentType`。
    pub fn document_type(&self) -> DocumentType {
        match self {
            Self::NoApproval(policy) => policy.document_type,
            Self::ProcessRequired(policy) => policy.document_type,
        }
    }
}

/// 按合同 §4.3 返回该单据类型的唯一政策。
/// 返回穷尽注册的政策。
///
/// 类型级权限字符串无法解析时返回部署不变量错误。
pub fn policy_of(document_type: DocumentType) -> Result<DocumentApprovalPolicy> {
    debug_assert_snapshot_prefixes();
    match document_type {
        DocumentType::SalesOrder | DocumentType::VoucherSalesOrder | DocumentType::SalesChangeOrder => {
            sales_policy(document_type)
        },
        DocumentType::PurchaseOrder | DocumentType::PurchaseChangeOrder => purchase_policy(document_type),
        DocumentType::StockAdjustment => process_required(
            document_type,
            NO_PURPOSES,
            ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
            STOCK_SNAPSHOT,
            ApprovalDomainAction::StockAdjustmentSubmit,
            ApprovalDomainAction::StockAdjustmentPost,
            ApprovalDomainAction::StockAdjustmentCancelApproval,
        ),
        DocumentType::SalesInvoiceRequest
        | DocumentType::PurchasePaymentRequest
        | DocumentType::CustomerReceipt
        | DocumentType::CustomerRefund
        | DocumentType::SupplierRefund
        | DocumentType::ReceiptReversal
        | DocumentType::PaymentReversal => finance_policy(document_type),
        DocumentType::SalesReturnCase | DocumentType::PurchaseReturnOrder => returns_policy(document_type),
        DocumentType::SupplierPayment
        | DocumentType::PurchaseReceipt
        | DocumentType::Delivery
        | DocumentType::ElectronicDelivery
        | DocumentType::ServiceFulfillment
        | DocumentType::CustomerAcceptance
        | DocumentType::Invoice => Ok(no_approval(document_type)),
    }
}

fn sales_policy(document_type: DocumentType) -> Result<DocumentApprovalPolicy> {
    let (version, start, approve, cancel) = match document_type {
        DocumentType::SalesOrder => (
            ApprovalSubjectVersionSource::SalesOrderSubmissionNo,
            ApprovalDomainAction::SalesOrderStartApprovalSubmission,
            ApprovalDomainAction::SalesOrderFormalizeApprovedSubmission,
            ApprovalDomainAction::SalesOrderCancelApprovalSubmission,
        ),
        DocumentType::VoucherSalesOrder => (
            ApprovalSubjectVersionSource::SalesOrderSubmissionNo,
            ApprovalDomainAction::VoucherSalesOrderStartApprovalSubmission,
            ApprovalDomainAction::VoucherSalesOrderFormalizeApprovedSubmission,
            ApprovalDomainAction::VoucherSalesOrderCancelApprovalSubmission,
        ),
        DocumentType::SalesChangeOrder => (
            ApprovalSubjectVersionSource::SalesChangeSubmissionNo,
            ApprovalDomainAction::SalesChangeOrderSubmitSalesChange,
            ApprovalDomainAction::SalesChangeOrderApplyEffectiveChange,
            ApprovalDomainAction::SalesChangeOrderCancelApproval,
        ),
        _ => return Err(crate::error::messages::approval::sales_policy_approval_disallowed()),
    };
    process_required(document_type, NO_PURPOSES, version, SALES_PURCHASE_SNAPSHOT, start, approve, cancel)
}

fn purchase_policy(document_type: DocumentType) -> Result<DocumentApprovalPolicy> {
    let (start, approve, cancel) = match document_type {
        DocumentType::PurchaseOrder => (
            ApprovalDomainAction::PurchaseOrderSubmit,
            ApprovalDomainAction::PurchaseOrderFormalizeApprovedOrder,
            ApprovalDomainAction::PurchaseOrderCancelApproval,
        ),
        DocumentType::PurchaseChangeOrder => (
            ApprovalDomainAction::PurchaseChangeOrderSubmitChange,
            ApprovalDomainAction::PurchaseChangeOrderApplyEffectiveChange,
            ApprovalDomainAction::PurchaseChangeOrderCancelApproval,
        ),
        _ => return Err(crate::error::messages::approval::procurement_approval_disallowed()),
    };
    process_required(
        document_type,
        NO_PURPOSES,
        ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
        SALES_PURCHASE_SNAPSHOT,
        start,
        approve,
        cancel,
    )
}

fn finance_policy(document_type: DocumentType) -> Result<DocumentApprovalPolicy> {
    let (start, approve, cancel) = match document_type {
        DocumentType::SalesInvoiceRequest => (
            ApprovalDomainAction::SalesInvoiceRequestSubmit,
            ApprovalDomainAction::SalesInvoiceRequestApprove,
            ApprovalDomainAction::SalesInvoiceRequestCancelApproval,
        ),
        DocumentType::PurchasePaymentRequest => (
            ApprovalDomainAction::PurchasePaymentRequestSubmit,
            ApprovalDomainAction::PurchasePaymentRequestApprove,
            ApprovalDomainAction::PurchasePaymentRequestCancelApproval,
        ),
        DocumentType::CustomerReceipt => (
            ApprovalDomainAction::CustomerReceiptSubmit,
            ApprovalDomainAction::CustomerReceiptPost,
            ApprovalDomainAction::CustomerReceiptCancelApproval,
        ),
        DocumentType::CustomerRefund => (
            ApprovalDomainAction::CustomerRefundSubmit,
            ApprovalDomainAction::CustomerRefundPost,
            ApprovalDomainAction::CustomerRefundCancelApproval,
        ),
        DocumentType::SupplierRefund => (
            ApprovalDomainAction::SupplierRefundSubmit,
            ApprovalDomainAction::SupplierRefundPost,
            ApprovalDomainAction::SupplierRefundCancelApproval,
        ),
        DocumentType::ReceiptReversal => (
            ApprovalDomainAction::ReceiptReversalSubmit,
            ApprovalDomainAction::ReceiptReversalPost,
            ApprovalDomainAction::ReceiptReversalCancelApproval,
        ),
        DocumentType::PaymentReversal => (
            ApprovalDomainAction::PaymentReversalSubmit,
            ApprovalDomainAction::PaymentReversalPost,
            ApprovalDomainAction::PaymentReversalCancelApproval,
        ),
        _ => return Err(crate::error::messages::approval::approval_disallowed()),
    };
    finance_required(document_type, start, approve, cancel)
}

fn returns_policy(document_type: DocumentType) -> Result<DocumentApprovalPolicy> {
    let (start, approve, cancel) = match document_type {
        DocumentType::SalesReturnCase => (
            ApprovalDomainAction::SalesReturnCaseSubmit,
            ApprovalDomainAction::SalesReturnCaseApprove,
            ApprovalDomainAction::SalesReturnCaseCancelApproval,
        ),
        DocumentType::PurchaseReturnOrder => (
            ApprovalDomainAction::PurchaseReturnOrderSubmit,
            ApprovalDomainAction::PurchaseReturnOrderApprove,
            ApprovalDomainAction::PurchaseReturnOrderCancelApproval,
        ),
        _ => return Err(crate::error::messages::approval::return_approval_disallowed()),
    };
    process_required(
        document_type,
        NO_PURPOSES,
        ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
        SALES_PURCHASE_SNAPSHOT,
        start,
        approve,
        cancel,
    )
}

/// 要求该类型政策为必须审批并返回完整政策。
/// 返回该类型的 `ProcessRequiredApprovalPolicy`。
///
/// 类型为 `NO_APPROVAL` 时返回业务错误；政策构造失败时传播 `policy_of` 的错误。
pub fn require_process_required(document_type: DocumentType) -> Result<ProcessRequiredApprovalPolicy> {
    match policy_of(document_type)? {
        DocumentApprovalPolicy::ProcessRequired(policy) => Ok(policy),
        DocumentApprovalPolicy::NoApproval(_) => Err(Error::BusinessLogicError(
            crate::error::formatting::approval!(approval_disallowed, document_type.label()),
        )),
    }
}

/// 校验三类强类型动作均已注册且互不相同。
/// 三类动作互异时无返回值。
///
/// 三类动作不互异时返回 `ApprovalPolicyNotRegistered`。
///
/// `policy`：必须审批政策。
pub fn ensure_actions_registered(policy: &ProcessRequiredApprovalPolicy) -> Result<()> {
    if !ApprovalDomainAction::are_distinct(
        policy.start_action,
        policy.final_approve_action,
        policy.cancel_action,
    ) || [policy.start_action, policy.final_approve_action, policy.cancel_action]
        .contains(&policy.on_reject)
        || policy.on_reject.document_type() != policy.document_type
    {
        return Err(Error::from_approval_code(ErrorCode::ApprovalPolicyNotRegistered));
    }
    Ok(())
}

/// 按政策校验节点用途完整性。
/// 校验通过时返回 `()`。
///
/// 非销售单出现任何用途，或销售单出现未知用途时返回错误。销售单允许没有用途，也允许遗留采购确认用途。
///
/// `policy`：必须审批政策；`node_purposes`：当前定义各节点用途。
pub fn validate_required_purposes(
    policy: &ProcessRequiredApprovalPolicy,
    node_purposes: &[Option<&str>],
) -> Result<()> {
    let actual = node_purposes.iter().filter_map(|purpose| *purpose).collect::<Vec<_>>();
    match policy.required_node_purposes {
        [] => {
            if policy.document_type == DocumentType::SalesOrder {
                return ensure_sales_order_purposes_optional(&actual);
            }
            if actual.is_empty() {
                return Ok(());
            }
            Err(Error::ValidationError(crate::error::formatting::approval!(
                node_disallowed,
                policy.document_type.label()
            )))
        },
        _ => Err(Error::from_approval_code(ErrorCode::ApprovalPolicyNotRegistered)),
    }
}

// 构造资金类必须审批政策。
// 类型级权限无法解析时返回部署不变量错误。
fn finance_required(
    document_type: DocumentType,
    start_action: ApprovalDomainAction,
    final_approve_action: ApprovalDomainAction,
    cancel_action: ApprovalDomainAction,
) -> Result<DocumentApprovalPolicy> {
    process_required(
        document_type,
        NO_PURPOSES,
        ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
        FINANCE_SNAPSHOT,
        start_action,
        final_approve_action,
        cancel_action,
    )
}

// 构造必须审批政策。
// 单据类型没有稳定责任角色时返回内部错误。
fn process_required(
    document_type: DocumentType,
    required_node_purposes: &'static [ApprovalNodePurpose],
    subject_version_source: ApprovalSubjectVersionSource,
    subject_snapshot_fields: &'static [ApprovalSubjectSnapshotField],
    start_action: ApprovalDomainAction,
    final_approve_action: ApprovalDomainAction,
    cancel_action: ApprovalDomainAction,
) -> Result<DocumentApprovalPolicy> {
    Ok(DocumentApprovalPolicy::ProcessRequired(ProcessRequiredApprovalPolicy {
        document_type,
        process_kind: process_kind_of(document_type),
        definition_admin_permission: type_permission(document_type, "approval_definition_admin")?,
        runtime_admin_permission: type_permission(document_type, "approval_runtime_admin")?,
        approver_eligibility_policy: ApproverEligibilityPolicy::ActiveBackofficeWithDecidePermission,
        separation_of_duties_policy: match document_type {
            DocumentType::SalesOrder
            | DocumentType::VoucherSalesOrder
            | DocumentType::SalesChangeOrder
            | DocumentType::SalesReturnCase
            | DocumentType::PurchaseReturnOrder => SeparationOfDutiesPolicy::AllowSubmitterAsApprover,
            _ => SeparationOfDutiesPolicy::ForbidSubmitterAsApprover,
        },
        required_node_purposes,
        subject_version_source,
        subject_snapshot_fields,
        work_item_owner_role: owner_role(document_type)?,
        owner_organization_source: OwnerOrganizationSource::SubjectSnapshotResponsibleOrgId,
        start_action,
        final_approve_action,
        on_reject: reject_action(document_type)?,
        cancel_action,
    }))
}

// 从必须审批的单据政策选择终态驳回时应调用的领域动作，不由运行请求选择实现。
fn reject_action(document_type: DocumentType) -> Result<ApprovalDomainAction> {
    match document_type {
        DocumentType::SalesOrder => Ok(ApprovalDomainAction::SalesOrderReject),
        DocumentType::VoucherSalesOrder => Ok(ApprovalDomainAction::VoucherSalesOrderReject),
        DocumentType::SalesChangeOrder => Ok(ApprovalDomainAction::SalesChangeOrderReject),
        DocumentType::PurchaseOrder => Ok(ApprovalDomainAction::PurchaseOrderReject),
        DocumentType::PurchaseChangeOrder => Ok(ApprovalDomainAction::PurchaseChangeOrderReject),
        DocumentType::StockAdjustment => Ok(ApprovalDomainAction::StockAdjustmentReject),
        DocumentType::SalesInvoiceRequest => Ok(ApprovalDomainAction::SalesInvoiceRequestReject),
        DocumentType::CustomerReceipt => Ok(ApprovalDomainAction::CustomerReceiptReject),
        DocumentType::CustomerRefund => Ok(ApprovalDomainAction::CustomerRefundReject),
        DocumentType::SupplierRefund => Ok(ApprovalDomainAction::SupplierRefundReject),
        DocumentType::ReceiptReversal => Ok(ApprovalDomainAction::ReceiptReversalReject),
        DocumentType::PaymentReversal => Ok(ApprovalDomainAction::PaymentReversalReject),
        DocumentType::PurchasePaymentRequest => Ok(ApprovalDomainAction::PurchasePaymentRequestReject),
        DocumentType::SalesReturnCase => Ok(ApprovalDomainAction::SalesReturnCaseReject),
        DocumentType::PurchaseReturnOrder => Ok(ApprovalDomainAction::PurchaseReturnOrderReject),
        _ => Err(Error::from_approval_code(ErrorCode::ApprovalPolicyNotRegistered)),
    }
}

// 为不进入审批引擎的单据构造固定政策，保留其强类型单据身份。
fn no_approval(document_type: DocumentType) -> DocumentApprovalPolicy {
    DocumentApprovalPolicy::NoApproval(NoApprovalPolicy {
        document_type,
        process_kind: process_kind_of(document_type),
    })
}

// 解析类型级管理权限。
// 类型或管理动作未登记时返回校验错误。
fn type_permission(document_type: DocumentType, action: &str) -> Result<Permission> {
    let (_, definition, runtime) = approval_admin::TYPES
        .iter()
        .find(|(kind, _, _)| *kind == document_type.as_str())
        .ok_or_else(crate::error::messages::approval::approval_configuration_disallowed)?;
    match action {
        "approval_definition_admin" => Ok(definition.clone()),
        "approval_runtime_admin" => Ok(runtime.clone()),
        _ => Err(crate::error::messages::approval::type_permission_approval_invalid()),
    }
}

// 返回该必须审批类型的稳定责任角色。
// 无审批类型误入时返回部署不变量错误。
fn owner_role(document_type: DocumentType) -> Result<WorkItemOwnerRole> {
    let value = match document_type {
        DocumentType::SalesOrder => "sales_order_approver",
        DocumentType::VoucherSalesOrder => "voucher_sales_order_approver",
        DocumentType::SalesChangeOrder => "sales_change_order_approver",
        DocumentType::PurchaseOrder => "purchase_order_approver",
        DocumentType::PurchaseChangeOrder => "purchase_change_order_approver",
        DocumentType::StockAdjustment => "stock_adjustment_approver",
        DocumentType::PurchasePaymentRequest => "purchase_payment_request_approver",
        DocumentType::CustomerReceipt => "customer_receipt_approver",
        DocumentType::SalesInvoiceRequest => "sales_invoice_request_approver",
        DocumentType::CustomerRefund => "customer_refund_approver",
        DocumentType::SupplierRefund => "supplier_refund_approver",
        DocumentType::ReceiptReversal => "receipt_reversal_approver",
        DocumentType::PaymentReversal => "payment_reversal_approver",
        DocumentType::SalesReturnCase => "sales_return_case_approver",
        DocumentType::PurchaseReturnOrder => "purchase_return_order_approver",
        _ => return Err(crate::error::messages::approval::approval_role_disallowed()),
    };
    Ok(WorkItemOwnerRole { value })
}

// 销售单不再强制采购确认用途；仅拒绝未知用途字符串。
// 全为空或均为遗留采购确认用途时返回 `()`。
//
// 出现其它用途字符串时返回校验错误。
//
// `actual`：节点上已出现的用途值。
fn ensure_sales_order_purposes_optional(actual: &[&str]) -> Result<()> {
    if actual
        .iter()
        .all(|purpose| *purpose == ApprovalNodePurpose::SalesOrderProcurementConfirmation.as_str())
    {
        return Ok(());
    }
    Err(crate::error::messages::approval::sales_order_node_disallowed())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::approval::process_kind::{document_type_of, process_kind_of};

    // 验证：22 行政策穷尽：15 个 PROCESS_REQUIRED 逐行断言矩阵，7 个 NO_APPROVAL 仅身份字段。
    #[test]
    fn policies_are_exhaustive_and_match_process_kind() {
        assert_eq!(ALL_DOCUMENT_TYPES.len(), 22);
        let mut required = 0;
        let mut no_approval = 0;
        for document_type in ALL_DOCUMENT_TYPES {
            let policy = policy_of(document_type).expect("政策必须可构造");
            assert_eq!(policy.document_type(), document_type);
            assert_eq!(policy.process_kind(), process_kind_of(document_type));
            assert_eq!(document_type_of(policy.process_kind()), document_type);
            match expected_process_required(document_type) {
                Some(expected) => {
                    required += 1;
                    assert_required_policy(&policy, document_type, expected);
                },
                None => {
                    no_approval += 1;
                    assert_no_approval_policy(&policy, document_type);
                },
            }
        }
        assert_eq!(required, 15);
        assert_eq!(no_approval, 7);
    }

    // 验证：无审批政策不得进入定义管理。
    #[test]
    fn no_approval_policy_has_only_identity_fields() {
        for document_type in ALL_DOCUMENT_TYPES {
            if expected_process_required(document_type).is_some() {
                continue;
            }
            let policy = policy_of(document_type).expect("无审批政策必须存在");
            assert_no_approval_policy(&policy, document_type);
        }
    }

    // 验证：销售单政策不含强制用途、提交版本与三类真实动作。
    #[test]
    fn sales_order_policy_matches_contract_matrix() {
        let policy = require_process_required(DocumentType::SalesOrder).expect("销售单必须审批");
        assert_eq!(policy.required_node_purposes, NO_PURPOSES);
        assert_eq!(policy.subject_version_source, ApprovalSubjectVersionSource::SalesOrderSubmissionNo);
        assert_eq!(policy.subject_snapshot_fields, SALES_PURCHASE_SNAPSHOT);
        assert_eq!(policy.work_item_owner_role.as_str(), "sales_order_approver");
        assert_eq!(
            policy.owner_organization_source,
            OwnerOrganizationSource::SubjectSnapshotResponsibleOrgId
        );
        ensure_actions_registered(&policy).expect("三类动作必须已注册");
        assert_eq!(policy.start_action, ApprovalDomainAction::SalesOrderStartApprovalSubmission);
        assert_ne!(policy.start_action, policy.cancel_action);
    }

    // 验证：库存调整使用实体版本与数量快照，不含金额必填。
    #[test]
    fn stock_adjustment_uses_entity_version_and_quantity_snapshot() {
        let policy = require_process_required(DocumentType::StockAdjustment).expect("库存调整必须审批");
        assert!(policy.required_node_purposes.is_empty());
        assert_eq!(policy.subject_version_source, ApprovalSubjectVersionSource::EntityApprovalSubjectVersion);
        assert_eq!(policy.subject_snapshot_fields, STOCK_SNAPSHOT);
        assert!(policy.subject_snapshot_fields.contains(&ApprovalSubjectSnapshotField::TotalQuantity));
        assert!(!policy.subject_snapshot_fields.contains(&ApprovalSubjectSnapshotField::TotalAmount));
    }

    // 验证：三快照表公共前缀与 `SNAPSHOT_COMMON_PREFIX` 一致（顺序固定，防漂移）。
    #[test]
    fn snapshot_tables_share_common_prefix() {
        for table in [SALES_PURCHASE_SNAPSHOT, FINANCE_SNAPSHOT, STOCK_SNAPSHOT] {
            assert_eq!(&table[..SNAPSHOT_COMMON_PREFIX.len()], SNAPSHOT_COMMON_PREFIX);
        }
    }

    // 验证：资金类快照必填金额、不要求数量。
    #[test]
    fn finance_policies_require_amount_not_quantity() {
        for document_type in [
            DocumentType::CustomerReceipt,
            DocumentType::CustomerRefund,
            DocumentType::SupplierRefund,
            DocumentType::ReceiptReversal,
            DocumentType::PaymentReversal,
        ] {
            let policy = require_process_required(document_type).expect("资金类必须审批");
            assert_eq!(policy.subject_snapshot_fields, FINANCE_SNAPSHOT);
            assert!(policy.required_node_purposes.is_empty());
        }
    }

    struct ExpectedRequiredPolicy {
        purposes: &'static [ApprovalNodePurpose],
        version: ApprovalSubjectVersionSource,
        snapshot: &'static [ApprovalSubjectSnapshotField],
        owner_role: &'static str,
        start: ApprovalDomainAction,
        approve: ApprovalDomainAction,
        cancel: ApprovalDomainAction,
    }

    fn expected_process_required(document_type: DocumentType) -> Option<ExpectedRequiredPolicy> {
        match document_type {
            DocumentType::SalesOrder => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::SalesOrderSubmissionNo,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "sales_order_approver",
                start: ApprovalDomainAction::SalesOrderStartApprovalSubmission,
                approve: ApprovalDomainAction::SalesOrderFormalizeApprovedSubmission,
                cancel: ApprovalDomainAction::SalesOrderCancelApprovalSubmission,
            }),
            DocumentType::VoucherSalesOrder => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::SalesOrderSubmissionNo,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "voucher_sales_order_approver",
                start: ApprovalDomainAction::VoucherSalesOrderStartApprovalSubmission,
                approve: ApprovalDomainAction::VoucherSalesOrderFormalizeApprovedSubmission,
                cancel: ApprovalDomainAction::VoucherSalesOrderCancelApprovalSubmission,
            }),
            DocumentType::SalesChangeOrder => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::SalesChangeSubmissionNo,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "sales_change_order_approver",
                start: ApprovalDomainAction::SalesChangeOrderSubmitSalesChange,
                approve: ApprovalDomainAction::SalesChangeOrderApplyEffectiveChange,
                cancel: ApprovalDomainAction::SalesChangeOrderCancelApproval,
            }),
            DocumentType::PurchaseOrder => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "purchase_order_approver",
                start: ApprovalDomainAction::PurchaseOrderSubmit,
                approve: ApprovalDomainAction::PurchaseOrderFormalizeApprovedOrder,
                cancel: ApprovalDomainAction::PurchaseOrderCancelApproval,
            }),
            DocumentType::PurchaseChangeOrder => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "purchase_change_order_approver",
                start: ApprovalDomainAction::PurchaseChangeOrderSubmitChange,
                approve: ApprovalDomainAction::PurchaseChangeOrderApplyEffectiveChange,
                cancel: ApprovalDomainAction::PurchaseChangeOrderCancelApproval,
            }),
            DocumentType::StockAdjustment => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: STOCK_SNAPSHOT,
                owner_role: "stock_adjustment_approver",
                start: ApprovalDomainAction::StockAdjustmentSubmit,
                approve: ApprovalDomainAction::StockAdjustmentPost,
                cancel: ApprovalDomainAction::StockAdjustmentCancelApproval,
            }),
            DocumentType::PurchasePaymentRequest => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "purchase_payment_request_approver",
                start: ApprovalDomainAction::PurchasePaymentRequestSubmit,
                approve: ApprovalDomainAction::PurchasePaymentRequestApprove,
                cancel: ApprovalDomainAction::PurchasePaymentRequestCancelApproval,
            }),
            DocumentType::CustomerReceipt => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "customer_receipt_approver",
                start: ApprovalDomainAction::CustomerReceiptSubmit,
                approve: ApprovalDomainAction::CustomerReceiptPost,
                cancel: ApprovalDomainAction::CustomerReceiptCancelApproval,
            }),
            DocumentType::SalesInvoiceRequest => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "sales_invoice_request_approver",
                start: ApprovalDomainAction::SalesInvoiceRequestSubmit,
                approve: ApprovalDomainAction::SalesInvoiceRequestApprove,
                cancel: ApprovalDomainAction::SalesInvoiceRequestCancelApproval,
            }),
            DocumentType::CustomerRefund => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "customer_refund_approver",
                start: ApprovalDomainAction::CustomerRefundSubmit,
                approve: ApprovalDomainAction::CustomerRefundPost,
                cancel: ApprovalDomainAction::CustomerRefundCancelApproval,
            }),
            DocumentType::SupplierRefund => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "supplier_refund_approver",
                start: ApprovalDomainAction::SupplierRefundSubmit,
                approve: ApprovalDomainAction::SupplierRefundPost,
                cancel: ApprovalDomainAction::SupplierRefundCancelApproval,
            }),
            DocumentType::ReceiptReversal => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "receipt_reversal_approver",
                start: ApprovalDomainAction::ReceiptReversalSubmit,
                approve: ApprovalDomainAction::ReceiptReversalPost,
                cancel: ApprovalDomainAction::ReceiptReversalCancelApproval,
            }),
            DocumentType::PaymentReversal => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: FINANCE_SNAPSHOT,
                owner_role: "payment_reversal_approver",
                start: ApprovalDomainAction::PaymentReversalSubmit,
                approve: ApprovalDomainAction::PaymentReversalPost,
                cancel: ApprovalDomainAction::PaymentReversalCancelApproval,
            }),
            DocumentType::SalesReturnCase => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "sales_return_case_approver",
                start: ApprovalDomainAction::SalesReturnCaseSubmit,
                approve: ApprovalDomainAction::SalesReturnCaseApprove,
                cancel: ApprovalDomainAction::SalesReturnCaseCancelApproval,
            }),
            DocumentType::PurchaseReturnOrder => Some(ExpectedRequiredPolicy {
                purposes: NO_PURPOSES,
                version: ApprovalSubjectVersionSource::EntityApprovalSubjectVersion,
                snapshot: SALES_PURCHASE_SNAPSHOT,
                owner_role: "purchase_return_order_approver",
                start: ApprovalDomainAction::PurchaseReturnOrderSubmit,
                approve: ApprovalDomainAction::PurchaseReturnOrderApprove,
                cancel: ApprovalDomainAction::PurchaseReturnOrderCancelApproval,
            }),
            DocumentType::SupplierPayment
            | DocumentType::PurchaseReceipt
            | DocumentType::Delivery
            | DocumentType::ElectronicDelivery
            | DocumentType::ServiceFulfillment
            | DocumentType::CustomerAcceptance
            | DocumentType::Invoice => None,
        }
    }

    fn assert_required_policy(
        policy: &DocumentApprovalPolicy,
        document_type: DocumentType,
        expected: ExpectedRequiredPolicy,
    ) {
        let DocumentApprovalPolicy::ProcessRequired(policy) = policy else {
            panic!("{} 必须是 PROCESS_REQUIRED", document_type.as_str());
        };
        assert_eq!(policy.document_type, document_type);
        assert_eq!(policy.process_kind, process_kind_of(document_type));

        assert_eq!(
            policy.definition_admin_permission.to_string(),
            format!("{}:approval_definition_admin", document_type.as_str())
        );
        assert_eq!(
            policy.runtime_admin_permission.to_string(),
            format!("{}:approval_runtime_admin", document_type.as_str())
        );
        assert_eq!(
            policy.approver_eligibility_policy,
            ApproverEligibilityPolicy::ActiveBackofficeWithDecidePermission
        );
        let separation = match document_type {
            DocumentType::SalesOrder
            | DocumentType::VoucherSalesOrder
            | DocumentType::SalesChangeOrder
            | DocumentType::SalesReturnCase
            | DocumentType::PurchaseReturnOrder => SeparationOfDutiesPolicy::AllowSubmitterAsApprover,
            _ => SeparationOfDutiesPolicy::ForbidSubmitterAsApprover,
        };
        assert_eq!(policy.separation_of_duties_policy, separation);

        assert_eq!(policy.required_node_purposes, expected.purposes);
        assert_eq!(policy.subject_version_source, expected.version);
        assert_eq!(policy.subject_snapshot_fields, expected.snapshot);
        assert_eq!(policy.work_item_owner_role.as_str(), expected.owner_role);
        assert_eq!(
            policy.owner_organization_source,
            OwnerOrganizationSource::SubjectSnapshotResponsibleOrgId
        );

        assert_eq!(policy.start_action, expected.start);
        assert_eq!(policy.final_approve_action, expected.approve);
        assert_eq!(policy.cancel_action, expected.cancel);
        ensure_actions_registered(policy).expect("三类动作必须已注册且互异");
        assert_ne!(policy.start_action, policy.final_approve_action);
        assert_ne!(policy.start_action, policy.cancel_action);
        assert_ne!(policy.final_approve_action, policy.cancel_action);
    }

    fn assert_no_approval_policy(policy: &DocumentApprovalPolicy, document_type: DocumentType) {
        let DocumentApprovalPolicy::NoApproval(policy) = policy else {
            panic!("{} 必须是 NO_APPROVAL", document_type.as_str());
        };
        assert_eq!(policy.document_type, document_type);
        assert_eq!(policy.process_kind, process_kind_of(document_type));
        assert_eq!(
            policy_of(document_type).expect("政策必须存在").requirement(),
            ApprovalRequirement::NoApproval
        );
        assert!(require_process_required(document_type).is_err());
    }

    // 验证：销售单不强制采购确认用途；其它必须审批类型不得带用途。
    #[test]
    fn sales_order_does_not_require_procurement_purpose() {
        for document_type in ALL_DOCUMENT_TYPES {
            let policy = policy_of(document_type).expect("政策必须存在");
            let purposes = match &policy {
                DocumentApprovalPolicy::ProcessRequired(policy) => policy.required_node_purposes,
                DocumentApprovalPolicy::NoApproval(_) => continue,
            };
            assert!(purposes.is_empty());
        }

        let sales = require_process_required(DocumentType::SalesOrder).expect("销售单");
        validate_required_purposes(&sales, &[]).expect("销售单无用途应通过");
        validate_required_purposes(&sales, &[None, None]).expect("销售单空用途应通过");
        validate_required_purposes(&sales, &[Some(SALES_ORDER_PROCUREMENT_CONFIRMATION)])
            .expect("销售单遗留采购确认用途应通过");
        validate_required_purposes(
            &sales,
            &[Some(SALES_ORDER_PROCUREMENT_CONFIRMATION), Some(SALES_ORDER_PROCUREMENT_CONFIRMATION)],
        )
        .expect("销售单多个遗留采购确认用途应通过");

        assert!(validate_required_purposes(&sales, &[Some("WRONG_PURPOSE")]).is_err());
        assert!(
            validate_required_purposes(
                &require_process_required(DocumentType::StockAdjustment).expect("库存调整"),
                &[Some(SALES_ORDER_PROCUREMENT_CONFIRMATION)],
            )
            .is_err()
        );
    }

    // 验证：无审批类型不能进入定义管理。
    #[test]
    fn no_approval_cannot_enter_definition_management() {
        let error = require_process_required(DocumentType::Invoice).expect_err("发票不得管理定义");
        assert!(matches!(error, Error::BusinessLogicError(_)));
    }
}
