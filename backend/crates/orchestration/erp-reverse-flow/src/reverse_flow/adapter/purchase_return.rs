//! `PurchaseReturnOrder` 审批业务 Adapter。

use std::str::FromStr;

use bpm::SubjectRef;
use erp_core::common::time::Instant;
use erp_core::ids::SupplierAccountId;
use erp_core::money::Quantity;
use erp_returns::entity::returns::{PurchaseReturnLine, PurchaseReturnOrder};
pub use erp_returns::service::approval::{
    cancel_purchase_return_order_to_draft, ensure_purchase_return_order_final_approve,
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

/// 已注册的采购退货单适配器规格。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurchaseReturnAdapter {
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

/// 装配采购退货单的审批适配器。
pub fn purchase_return_adapter() -> Result<PurchaseReturnAdapter> {
    let spec = adapter_spec_of(DocumentType::PurchaseReturnOrder)?;
    ensure_adapter_spec_complete(&spec)?;
    purchase_return_adapter_from_spec(spec)
}

fn purchase_return_adapter_from_spec(spec: ApprovalAdapterSpec) -> Result<PurchaseReturnAdapter> {
    ensure_reverse_adapter_spec(
        &spec,
        &ExpectedReverseAdapterContracts {
            document_type: DocumentType::PurchaseReturnOrder,
            on_approval_start: ApprovalDomainAction::PurchaseReturnOrderSubmit,
            on_final_approve: ApprovalDomainAction::PurchaseReturnOrderApprove,
            cancel_action: ApprovalDomainAction::PurchaseReturnOrderCancelApproval,
            owner_role: "purchase_return_order_approver",
            mismatch_message: "采购退货单审批适配器登记不完整",
        },
    )?;

    Ok(PurchaseReturnAdapter {
        document_type: spec.document_type,
        process_kind: spec.process_kind,
        subject_ref_builder: "subject_ref_for(PurchaseReturnOrder)",
        subject_version_source: spec.subject_version_source,
        subject_snapshot_builder: "build_purchase_return_snapshot",
        on_approval_start: spec.on_approval_start,
        on_final_approve: spec.on_final_approve,
        cancel_action: spec.cancel_action,
        owner_role: spec.owner_role.as_str(),
        owner_organization_snapshot: spec.owner_organization_source,
        read_scope: spec.read_scope,
    })
}

/// 为采购退货单构造唯一 `bpm::SubjectRef`。
pub fn purchase_return_subject_ref(business_object_id: &str) -> Result<SubjectRef> {
    erp_workflow::entity::approval_integration::subject_ref_for(
        DocumentType::PurchaseReturnOrder,
        business_object_id,
    )
    .map_err(|error| Error::ValidationError(error.to_string()))
}

/// 无已绑定定义的必须审批单据不得提交。
pub fn require_purchase_return_binding(
    binding: Option<&ApprovalDefinitionBinding>,
) -> Result<&ApprovalDefinitionBinding> {
    binding.ok_or_else(crate::errors::messages::reverse_flow::approval_binding_purchase_return_disallowed)
}

/// 执行签署的采购退货单领域动作。
pub fn execute_purchase_return_domain_action(
    order: &mut PurchaseReturnOrder,
    action: ApprovalDomainAction,
) -> Result<()> {
    match action {
        ApprovalDomainAction::PurchaseReturnOrderApprove => {
            ensure_purchase_return_order_final_approve(order).map_err(Error::from)
        },
        ApprovalDomainAction::PurchaseReturnOrderCancelApproval => {
            cancel_purchase_return_order_to_draft(order).map_err(Error::from)
        },
        _ => Err(crate::errors::messages::reverse_flow::purchase_return_approval_unsupported()),
    }
}

/// 按单据组织判定审批人对象读取权。
pub fn purchase_return_object_readable(organization_id: &str, assignee_user_id: &str) -> Result<bool> {
    document_object_readable(organization_id, assignee_user_id).map_err(Into::into)
}

/// 责任组织取来源销售单的结算主体。
pub fn purchase_return_responsible_org_id(organization_id: &str) -> Result<String> {
    if organization_id.trim().is_empty() {
        return Err(crate::errors::messages::reverse_flow::purchase_return_settlement_missing());
    }
    Ok(organization_id.to_string())
}

/// 冻结采购退货单审批主体快照。
pub fn build_purchase_return_snapshot(
    order: &PurchaseReturnOrder,
    lines: &[PurchaseReturnLine],
    supplier_id: SupplierAccountId,
    responsible_org_id: &str,
    submitted_by: &str,
    submitted_at: Instant,
) -> Result<ApprovalSubjectSnapshotPayload> {
    let mut total_decimal = Quantity::from_str("0")?.to_decimal();
    for line in lines {
        total_decimal += line.return_quantity.to_decimal();
    }
    let total_quantity = (!total_decimal.is_zero()).then(|| Quantity::try_from(total_decimal)).transpose()?;
    let line_count = u32::try_from(lines.len())
        .map_err(|_| crate::errors::messages::reverse_flow::purchase_return_line_out_of_range())?;
    Ok(ApprovalSubjectSnapshotPayload {
        document_no: order.purchase_return_no.clone(),
        responsible_org_id: purchase_return_responsible_org_id(responsible_org_id)?,
        submitted_by: submitted_by.to_string(),
        submitted_at,
        counterparty: Some(ApprovalSubjectCounterparty::Supplier { supplier_id }),
        total_amount: order.debit_amount,
        total_quantity,
        line_count,
    })
}
