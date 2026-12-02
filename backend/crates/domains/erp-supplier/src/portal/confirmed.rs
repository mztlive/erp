use application_core::AuditActor;
use erp_core::AccountKind;
use erp_core::ids::SupplierCommercialProfileRevisionId;

use super::application::ensure_actor;
use super::{CooperationApplication, CooperationRequest, CooperationResult};
use crate::profile_change::{PlanCommercialProfileRevisionParams, plan_commercial_profile_revision};
use crate::{Result, SupplierAccount, SupplierCommercialProfileRevision};

/// 正式写入计划；不触及已有采购订单的冻结快照。
#[derive(Debug)]
pub struct ConfirmedCooperation {
    pub supplier: SupplierAccount,
    pub profile: SupplierCommercialProfileRevision,
    pub result: CooperationResult,
}

/// 内部人员确认已授权的待办申请时，以冻结提交准备下一商务修订和供应商指针，保留原发票、经营类目及签约与
/// 付款主体。供应商停用、归属不符或申请状态错误时拒绝，版本、指针、新身份或商务条款不合法时也不返回计划；
/// 不写入或改动以往采购快照。
pub fn plan_confirmed_cooperation(
    application: &CooperationApplication,
    supplier: &SupplierAccount,
    current: &SupplierCommercialProfileRevision,
    revision_id: SupplierCommercialProfileRevisionId,
    actor: &AuditActor,
    now: u64,
) -> Result<ConfirmedCooperation> {
    ensure_actor(actor, AccountKind::Admin)?;
    let proposal = &application.pending_submission()?.proposal;
    ensure_current(application, proposal, supplier, current)?;

    let revision_key: &str = revision_id.as_ref();
    if revision_key.trim().is_empty() || revision_key == current.base.id {
        return Err(crate::error::messages::portal::revision_key_trim_current_invalid());
    }
    let revision_no = current
        .revision
        .revision_no
        .checked_add(1)
        .ok_or_else(crate::error::messages::portal::revision_conflict)?;
    let supplier_version = supplier
        .base
        .version
        .checked_add(1)
        .ok_or_else(crate::error::messages::portal::supplier_revision_conflict)?;

    let mut supplier = supplier.clone();
    let profile = plan_commercial_profile_revision(PlanCommercialProfileRevisionParams {
        supplier: &mut supplier,
        settlement_mode: proposal.settlement_mode,
        reconciliation_cycle: proposal.reconciliation_cycle,
        payment_term_snapshot: proposal.payment_term.clone(),
        business_category: current.business_category.clone(),
        invoice_type: current.invoice_type,
        invoice_tax_rate: current.invoice_tax_rate,
        invoice_tax_rates: current.invoice_tax_rates.clone(),
        signing_entity_party_id: current.signing_entity_party_id.clone(),
        payment_entity_party_id: current.payment_entity_party_id.clone(),
        change_reason: proposal.reason.clone(),
        revision_id,
        revision_no,
        actor_id: actor.id(),
    })?;

    let result = CooperationResult {
        profile_id: profile.base.id.clone(),
        profile_revision_no: revision_no,
        supplier_version,
        confirmed_by: actor.id().into(),
        confirmed_at: now,
    };
    Ok(ConfirmedCooperation { supplier, profile, result })
}

// 供应商须启用且与申请绑定，商务指针和期望版本必须仍是当前值。
fn ensure_current(
    application: &CooperationApplication,
    proposal: &CooperationRequest,
    supplier: &SupplierAccount,
    current: &SupplierCommercialProfileRevision,
) -> Result<()> {
    if supplier.base.is_deleted()
        || !supplier.stable.status.is_active()
        || supplier.base.id != application.supplier_id
        || current.supplier_id.as_ref() != supplier.base.id
    {
        return Err(crate::error::messages::portal::supplier_status_disallowed());
    }

    if supplier.base.version != proposal.expected_supplier_version
        || current.base.is_deleted()
        || current.base.id != proposal.expected_profile_id
        || supplier.current_commercial_profile_revision_id.as_ref().map(|id| id.as_ref())
            != Some(proposal.expected_profile_id.as_str())
    {
        return Err(crate::error::messages::portal::supplier_conflict());
    }
    Ok(())
}
