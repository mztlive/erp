//! 供应商列表/详情共用的最小读模型装配。

use std::collections::HashMap;

use erp_core::common::time::BusinessDate;

use erp_party::{Party, PartyRevision};
use erp_supplier::dto::supplier::{CommercialProfileView, SupplierQualificationHealth, SupplierView};
use erp_supplier::entity::supplier::{
    CapabilityCode, SupplierCapability, SupplierCommercialProfileRevision, SupplierQualification,
};
use erp_supplier::repository::SupplierAccountRow;

/// 装配供应商列表视图所需的批量事实。
pub(super) struct SupplierViewAssembleInput {
    /// 当前页或单条供应商投影行。
    pub rows: Vec<SupplierAccountRow>,
    /// 主体列表事实。
    pub parties: Vec<Party>,
    /// 主体当前名称修订。
    pub revisions: Vec<PartyRevision>,
    /// 当前商务资料版本。
    pub profiles: Vec<SupplierCommercialProfileRevision>,
    /// 当前页能力事实。
    pub capabilities: Vec<SupplierCapability>,
    /// 当前页资质事实。
    pub qualifications: Vec<SupplierQualification>,
    /// 签约/付款主体法定名称，键为主体 ID 字符串。
    pub entity_names: HashMap<String, String>,
    /// 整体维护人显示名。
    pub maintainer_names: HashMap<String, String>,
    /// 能力与资质判定业务日。
    pub as_of: BusinessDate,
}

// 将批量读取结果按稳定 ID 装配为供应商列表/详情统一视图。
// 返回与输入行顺序一致的供应商视图。
pub(super) fn assemble_supplier_views(input: SupplierViewAssembleInput) -> Vec<SupplierView> {
    let context = SupplierRowContext {
        parties: party_by_id(input.parties),
        revisions: revision_by_id(input.revisions),
        profiles: profile_by_id(input.profiles),
        capabilities: capability_codes_by_supplier(&input.capabilities, input.as_of),
        qualifications: qualifications_by_supplier(&input.qualifications),
        entity_names: input.entity_names,
        maintainer_names: input.maintainer_names,
        as_of: input.as_of,
    };
    input.rows.into_iter().map(|row| assemble_one_supplier_view(row, &context)).collect()
}

/// 单行装配所需的已建字典。
struct SupplierRowContext<'a> {
    /// 主体字典。
    parties: HashMap<String, Party>,
    /// 名称修订字典。
    revisions: HashMap<String, PartyRevision>,
    /// 商务资料字典。
    profiles: HashMap<String, SupplierCommercialProfileRevision>,
    /// 供应商到有效能力代码。
    capabilities: HashMap<String, Vec<CapabilityCode>>,
    /// 供应商到资质引用。
    qualifications: HashMap<String, Vec<&'a SupplierQualification>>,
    /// 签约/付款主体名称。
    entity_names: HashMap<String, String>,
    /// 整体维护人显示名。
    maintainer_names: HashMap<String, String>,
    /// 判定业务日。
    as_of: BusinessDate,
}

// 装配单行供应商视图。
// 返回该行的列表视图。
fn assemble_one_supplier_view(row: SupplierAccountRow, context: &SupplierRowContext<'_>) -> SupplierView {
    let party = context.parties.get(&row.party_id);
    let revision = party
        .and_then(|party| party.stable.current_revision_id.as_ref())
        .and_then(|id| context.revisions.get(id));

    let current_profile = row
        .current_commercial_profile_revision_id
        .as_ref()
        .and_then(|id| context.profiles.get(id))
        .cloned()
        .map(|profile| named_profile(profile, &context.entity_names));

    let quals = context.qualifications.get(&row.id).map(|items| items.as_slice()).unwrap_or(&[]);
    let maintainer_user_name = context.maintainer_names.get(&row.maintainer_user_id).cloned();
    let capability_codes = context.capabilities.get(&row.id).cloned().unwrap_or_default();

    SupplierView {
        id: row.id,
        party_id: row.party_id,
        party_no: party.map(|party| party.party_no.clone()),
        legal_name: revision.map(|revision| revision.legal_name.clone()),
        short_name: revision.and_then(|revision| revision.short_name.clone()),
        party_version: party.map(|party| party.base.version),
        supplier_no: row.supplier_no,
        default_payment_term_id: row.default_payment_term_id,
        current_commercial_profile_revision_id: row.current_commercial_profile_revision_id,
        status: row.status,
        version: row.version,
        created_at: row.created_at,
        maintainer_user_id: row.maintainer_user_id,
        maintainer_user_name,
        business_org_unit_id: row.business_org_unit_id,
        current_profile,
        capability_codes,
        qualification_health: Some(SupplierQualificationHealth::from(SupplierQualification::rollup_health(
            quals.iter().copied(),
            context.as_of,
        ))),
        qualification_types: SupplierQualification::registered_types(quals.iter().copied()),
    }
}

// 把商务资料映射为带主体名称的视图。
// 返回填好签约/付款主体名称的商务资料视图。
fn named_profile(
    profile: SupplierCommercialProfileRevision,
    names: &HashMap<String, String>,
) -> CommercialProfileView {
    let mut view = CommercialProfileView::from(profile);
    view.fill_entity_names(names);
    view
}

// 按主体 ID 建字典。
// 返回主体 ID 到事实的映射。
fn party_by_id(parties: Vec<Party>) -> HashMap<String, Party> {
    parties.into_iter().map(|party| (party.base.id.clone(), party)).collect()
}

// 按修订 ID 建字典。
// 返回修订 ID 到事实的映射。
fn revision_by_id(revisions: Vec<PartyRevision>) -> HashMap<String, PartyRevision> {
    revisions.into_iter().map(|revision| (revision.base.id.clone(), revision)).collect()
}

// 按商务资料 ID 建字典。
// 返回资料 ID 到实体的映射。
fn profile_by_id(
    profiles: Vec<SupplierCommercialProfileRevision>,
) -> HashMap<String, SupplierCommercialProfileRevision> {
    profiles.into_iter().map(|profile| (profile.base.id.clone(), profile)).collect()
}

// 按供应商折叠当前有效能力代码。
// 返回供应商 ID 到去重能力代码的映射。
fn capability_codes_by_supplier(
    capabilities: &[SupplierCapability],
    as_of: BusinessDate,
) -> HashMap<String, Vec<CapabilityCode>> {
    let mut grouped: HashMap<String, Vec<&SupplierCapability>> = HashMap::new();
    for capability in capabilities {
        grouped.entry(capability.supplier_id.to_string()).or_default().push(capability);
    }

    grouped
        .into_iter()
        .map(|(supplier_id, items)| (supplier_id, SupplierCapability::list_codes(items, as_of)))
        .collect()
}

// 按供应商分组资质引用。
// 返回供应商 ID 到资质引用列表的映射。
fn qualifications_by_supplier(
    qualifications: &[SupplierQualification],
) -> HashMap<String, Vec<&SupplierQualification>> {
    let mut grouped: HashMap<String, Vec<&SupplierQualification>> = HashMap::new();
    for qualification in qualifications {
        grouped.entry(qualification.supplier_id.to_string()).or_default().push(qualification);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::str::FromStr;

    use erp_core::common::time::BusinessDate;
    use erp_core::ids::{
        PartyId, SupplierAccountId, SupplierCapabilityId, SupplierCommercialProfileRevisionId,
        SupplierQualificationId,
    };
    use erp_core::money::Rate;

    use super::{SupplierViewAssembleInput, assemble_supplier_views};
    use erp_party::entity::party::{PartyData, PartyRevisionData, PartyRevisionId};
    use erp_party::{Party, PartyKind, PartyRevision, PartyStatus};
    use erp_supplier::entity::supplier::supplier_commercial_profile_revision::commercial_party_ids;
    use erp_supplier::entity::supplier::{
        CapabilityCode, CapabilityStatus, InvoiceType, QualificationStatus, QualificationType,
        ReconciliationCycle, SettlementMode, SupplierAccountStatus, SupplierCapability,
        SupplierCapabilityData, SupplierCommercialProfileRevision, SupplierCommercialProfileRevisionData,
        SupplierQualification, SupplierQualificationData,
    };
    use erp_supplier::repository::SupplierAccountRow;

    /// 返回装配测试业务日。
    fn as_of() -> BusinessDate {
        BusinessDate::from_ymd(2026, 8, 31).unwrap()
    }

    // 验证列表装配写入能力、资质健康度与签约主体名称。
    #[test]
    fn assemble_fills_list_projection() {
        let profile = SupplierCommercialProfileRevision::new(
            SupplierCommercialProfileRevisionId::new("rev-1"),
            SupplierCommercialProfileRevisionData {
                supplier_id: SupplierAccountId::new("sup-1"),
                revision_no: 1,
                settlement_mode: SettlementMode::PayAfterUse,
                reconciliation_cycle: ReconciliationCycle::Monthly,
                payment_term_snapshot: "NET-30".to_string(),
                business_category: Some("礼盒".to_string()),
                invoice_type: InvoiceType::VatSpecial,
                invoice_tax_rate: Some(Rate::from_str("0.13").unwrap()),
                invoice_tax_rates: None,
                signing_entity_party_id: PartyId::new("party-sign"),
                payment_entity_party_id: PartyId::new("party-pay"),
                change_reason: "初始".to_string(),
            },
        )
        .unwrap();

        let capability = SupplierCapability::new(
            SupplierCapabilityId::new("cap-1"),
            SupplierCapabilityData {
                supplier_id: SupplierAccountId::new("sup-1"),
                capability_code: CapabilityCode::Physical,
                service_region: None,
                owner_user_id: "buyer".to_string(),
                fulfillment_note: None,
                valid_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
                valid_to: None,
                status: CapabilityStatus::Active,
            },
            "test",
        )
        .unwrap();

        let qualification = SupplierQualification::new(
            SupplierQualificationId::new("qual-1"),
            SupplierQualificationData {
                supplier_id: SupplierAccountId::new("sup-1"),
                qualification_type: QualificationType::Contract,
                certificate_no: "HT-1".to_string(),
                issuer: None,
                valid_from: Some(BusinessDate::from_ymd(2026, 1, 1).unwrap()),
                valid_to: Some(BusinessDate::from_ymd(2026, 9, 10).unwrap()),
                attachment_id: None,
                status: QualificationStatus::Active,
            },
            "test",
        )
        .unwrap();

        let mut names = HashMap::new();
        names.insert("party-sign".to_string(), "签约公司".to_string());
        names.insert("party-pay".to_string(), "付款公司".to_string());

        let party_id = PartyId::new("party-1");
        let mut party = Party::new(
            party_id.clone(),
            PartyData {
                party_no: "PTY-1".into(),
                party_kind: PartyKind::Enterprise,
                unified_credit_code: None,
                status: PartyStatus::Active,
            },
            "buyer",
        )
        .unwrap();
        party.stable.current_revision_id = Some("party-rev-1".into());
        let revision = PartyRevision::new(
            PartyRevisionId::new("party-rev-1"),
            PartyRevisionData {
                party_id,
                revision_no: 1,
                legal_name: "华东供应商".into(),
                short_name: Some("华东".into()),
                change_reason: "首次".into(),
            },
        )
        .unwrap();
        let views = assemble_supplier_views(SupplierViewAssembleInput {
            rows: vec![SupplierAccountRow {
                id: "sup-1".to_string(),
                party_id: "party-1".to_string(),
                supplier_no: "SUP-1".to_string(),
                maintainer_user_id: "buyer".to_string(),
                business_org_unit_id: "org-a".to_string(),
                default_payment_term_id: None,
                current_commercial_profile_revision_id: Some("rev-1".to_string()),
                status: SupplierAccountStatus::Active,
                version: 1,
                created_at: 1,
            }],
            parties: vec![party],
            revisions: vec![revision],
            profiles: vec![profile.clone()],
            capabilities: vec![capability],
            qualifications: vec![qualification],
            entity_names: names,
            maintainer_names: HashMap::from([("buyer".to_string(), "采购员".to_string())]),
            as_of: as_of(),
        });

        let view = &views[0];
        assert_eq!(view.legal_name.as_deref(), Some("华东供应商"));
        assert_eq!(view.capability_codes, vec![CapabilityCode::Physical]);
        assert_eq!(
            view.qualification_health,
            Some(erp_supplier::dto::supplier::SupplierQualificationHealth::Expiring30)
        );
        assert_eq!(view.qualification_types, vec![QualificationType::Contract]);

        let profile_view = view.current_profile.as_ref().expect("商务资料");
        assert_eq!(profile_view.signing_entity_name.as_deref(), Some("签约公司"));
        assert_eq!(profile_view.payment_entity_name.as_deref(), Some("付款公司"));

        let mut party_ids: Vec<String> =
            commercial_party_ids(&[profile]).into_iter().map(|id| id.to_string()).collect();
        party_ids.sort();
        assert_eq!(party_ids, vec!["party-pay".to_string(), "party-sign".to_string()]);
    }
}
