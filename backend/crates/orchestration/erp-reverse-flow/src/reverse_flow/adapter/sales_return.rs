//! `SalesReturnCase` 审批业务 Adapter。

use std::str::FromStr;

use bpm::SubjectRef;
use erp_core::common::time::Instant;
use erp_core::ids::CustomerAccountId;
use erp_core::money::Quantity;
use erp_returns::entity::returns::{ResolutionMode, SalesReturnCase, SalesReturnLine};
pub use erp_returns::service::approval::{
    cancel_sales_return_case_to_draft, ensure_sales_return_case_final_approve,
};
use erp_workflow::entity::approval_integration::{
    ApprovalSubjectCounterparty, ApprovalSubjectSnapshotPayload, document_object_readable,
};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::service::approval::business_adapter::{
    AdapterReadScope, ApprovalAdapterSpec, adapter_spec_of, ensure_adapter_spec_complete,
};
use erp_workflow::service::approval::policy::{
    ApprovalDomainAction, ApprovalSubjectVersionSource, OwnerOrganizationSource,
};

use super::common::{ExpectedReverseAdapterContracts, ensure_reverse_adapter_spec};
use crate::{Error, Result};

/// 已注册的销售售后处理单适配器规格。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesReturnAdapter {
    pub document_type: DocumentType,
    pub process_kind: bpm::ProcessKind,
    pub subject_ref_builder: &'static str,
    pub subject_version_source: ApprovalSubjectVersionSource,
    pub subject_snapshot_builder: &'static str,
    pub on_approval_start: ApprovalDomainAction,
    pub on_final_approve: ApprovalDomainAction,
    pub cancel_action: ApprovalDomainAction,
    pub owner_role: &'static str,
    pub owner_organization_snapshot: OwnerOrganizationSource,
    pub read_scope: AdapterReadScope,
}

/// 装配销售售后处理单的审批适配器。
pub fn sales_return_adapter() -> Result<SalesReturnAdapter> {
    let spec = adapter_spec_of(DocumentType::SalesReturnCase)?;
    ensure_adapter_spec_complete(&spec)?;
    sales_return_adapter_from_spec(spec)
}

fn sales_return_adapter_from_spec(spec: ApprovalAdapterSpec) -> Result<SalesReturnAdapter> {
    ensure_reverse_adapter_spec(
        &spec,
        &ExpectedReverseAdapterContracts {
            document_type: DocumentType::SalesReturnCase,
            on_approval_start: ApprovalDomainAction::SalesReturnCaseSubmit,
            on_final_approve: ApprovalDomainAction::SalesReturnCaseApprove,
            cancel_action: ApprovalDomainAction::SalesReturnCaseCancelApproval,
            owner_role: "sales_return_case_approver",
            mismatch_message: "销售售后处理单审批适配器登记不完整",
        },
    )?;

    Ok(SalesReturnAdapter {
        document_type: spec.document_type,
        process_kind: spec.process_kind,
        subject_ref_builder: "subject_ref_for(SalesReturnCase)",
        subject_version_source: spec.subject_version_source,
        subject_snapshot_builder: "build_sales_return_snapshot",
        on_approval_start: spec.on_approval_start,
        on_final_approve: spec.on_final_approve,
        cancel_action: spec.cancel_action,
        owner_role: spec.owner_role.as_str(),
        owner_organization_snapshot: spec.owner_organization_source,
        read_scope: spec.read_scope,
    })
}

/// 为销售售后处理单构造唯一 `bpm::SubjectRef`。
pub fn sales_return_subject_ref(business_object_id: &str) -> Result<SubjectRef> {
    erp_workflow::entity::approval_integration::subject_ref_for(
        DocumentType::SalesReturnCase,
        business_object_id,
    )
    .map_err(|error| Error::ValidationError(error.to_string()))
}

/// 无已绑定定义的必须审批单据不得提交。
pub fn require_sales_return_binding(
    binding: Option<&ApprovalDefinitionBinding>,
) -> Result<&ApprovalDefinitionBinding> {
    binding.ok_or_else(crate::errors::messages::reverse_flow::approval_binding_handle_disallowed)
}

/// 执行签署的销售售后处理单领域动作。
pub fn execute_sales_return_domain_action(
    case: &mut SalesReturnCase,
    action: ApprovalDomainAction,
) -> Result<()> {
    match action {
        ApprovalDomainAction::SalesReturnCaseApprove => {
            ensure_sales_return_case_final_approve(case).map_err(Error::from)
        },
        ApprovalDomainAction::SalesReturnCaseCancelApproval => {
            cancel_sales_return_case_to_draft(case).map_err(Error::from)
        },
        _ => Err(crate::errors::messages::reverse_flow::handle_approval_unsupported()),
    }
}

/// 按单据组织判定审批人对象读取权。
pub fn sales_return_object_readable(organization_id: &str, assignee_user_id: &str) -> Result<bool> {
    document_object_readable(organization_id, assignee_user_id).map_err(Into::into)
}

/// 责任组织取来源销售单的结算主体。
pub fn sales_return_responsible_org_id(organization_id: &str) -> Result<String> {
    if organization_id.trim().is_empty() {
        return Err(crate::errors::messages::reverse_flow::handle_settlement_missing());
    }
    Ok(organization_id.to_string())
}

/// 冻结销售售后处理单审批主体快照。
pub fn build_sales_return_snapshot(
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    customer_id: CustomerAccountId,
    responsible_org_id: &str,
    submitted_by: &str,
    submitted_at: Instant,
) -> Result<ApprovalSubjectSnapshotPayload> {
    let mut total_decimal = Quantity::from_str("0")?.to_decimal();
    for line in lines {
        total_decimal += line.requested_quantity.to_decimal();
    }
    let total_quantity = (!total_decimal.is_zero()).then(|| Quantity::try_from(total_decimal)).transpose()?;
    let line_count = u32::try_from(lines.len())
        .map_err(|_| crate::errors::messages::reverse_flow::line_approval_out_of_range())?;
    Ok(ApprovalSubjectSnapshotPayload {
        document_no: case.return_no.clone(),
        responsible_org_id: sales_return_responsible_org_id(responsible_org_id)?,
        submitted_by: submitted_by.to_string(),
        submitted_at,
        counterparty: Some(ApprovalSubjectCounterparty::Customer { customer_id }),
        total_amount: (case.resolution_mode == ResolutionMode::ReturnRefund)
            .then_some(case.credit_amount)
            .flatten(),
        total_quantity,
        line_count,
    })
}
