//! 按当前供给条款、可供状态和配送模板聚合 SKU 的有效配送条件。
use std::collections::HashMap;

use erp_core::common::time::BusinessDate;
use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRuleSet, DeliveryTerm};

use crate::entity::supplier_offering::{AvailabilityStatus, SupplierOfferingRevision};
use crate::repository::supplier_offering::active::ActiveOfferings;

/// 一个 SKU 的有效供给汇总。
#[derive(Default)]
pub struct EffectiveSupply {
    pub policies: Vec<DeliveryPolicy>,
    pub supplier_ids: Vec<String>,
    pub next_change_date: Option<BusinessDate>,
}

impl ActiveOfferings {
    /// 归集当前有效、可供的 SKU 配送政策与供应商，记录其下一次生效或失效的日期。
    pub fn effective_delivery(&self, today: BusinessDate) -> HashMap<String, EffectiveSupply> {
        let mut supplies: HashMap<String, EffectiveSupply> = HashMap::new();
        for offering in &self.offerings {
            let Some(revision) =
                offering.stable.current_revision_id.as_ref().and_then(|id| self.revisions.get(id))
            else {
                continue;
            };
            let supply = supplies.entry(offering.sku_id.to_string()).or_default();
            supply.next_change_date =
                earliest(supply.next_change_date, next_validity_change(revision, today));

            let available = self.availabilities.get(&offering.base.id).is_some_and(|availability| {
                availability.availability_status == AvailabilityStatus::Available
                    && availability
                        .available_quantity
                        .is_none_or(|quantity| quantity.to_decimal() > rust_decimal::Decimal::ZERO)
            });
            let Some(delivery) = self.deliveries.get(&offering.base.id) else { continue };
            if !today.is_within(revision.valid_from, revision.valid_to) || !available {
                continue;
            }

            let mut policy = delivery.policy.clone();
            if revision.bulk_supply_price_gross.is_none() || revision.bulk_minimum_order_quantity.is_none() {
                policy.bulk = DeliveryRuleSet::uniform(DeliveryTerm::NotDeliverable);
            }
            supply.policies.push(policy);
            let supplier_id = offering.supplier_id.to_string();
            if !supply.supplier_ids.contains(&supplier_id) {
                supply.supplier_ids.push(supplier_id);
            }
        }
        supplies
    }
}

// 处理 SKU 配送覆盖时，条款下一次按日期改变有效性的日期：未来的生效日或失效日。
fn next_validity_change(revision: &SupplierOfferingRevision, today: BusinessDate) -> Option<BusinessDate> {
    let start = (revision.valid_from > today).then_some(revision.valid_from);
    let end = revision.valid_to.filter(|until| *until > today);
    earliest(start, end)
}

fn earliest(left: Option<BusinessDate>, right: Option<BusinessDate>) -> Option<BusinessDate> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (left, right) => left.or(right),
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::{BusinessDate, Instant};
    use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRuleSet, DeliveryTerm};
    use erp_core::ids::{
        SkuId, SupplierAccountId, SupplierOfferingAvailabilityId, SupplierOfferingId,
        SupplierOfferingRevisionId,
    };
    use erp_core::region::RegionCode;

    use super::next_validity_change;
    use crate::entity::supplier_offering::{
        AvailabilityStatus, FromGrossPricesParams, OfferingSourceType, PrefillSourceRefs, SupplierOffering,
        SupplierOfferingAvailability, SupplierOfferingAvailabilityData, SupplierOfferingData,
        SupplierOfferingRevision, SupplierOfferingRevisionData, resolve_offering_delivery,
    };
    use crate::repository::supplier_offering::active::ActiveOfferings;

    fn date(value: &str) -> BusinessDate {
        value.parse().unwrap()
    }

    struct Offer {
        id: &'static str,
        supplier: &'static str,
        from: &'static str,
        to: Option<&'static str>,
        status: AvailabilityStatus,
        quantity: Option<&'static str>,
    }

    fn revision(offer: &Offer) -> SupplierOfferingRevision {
        SupplierOfferingRevision::new(
            SupplierOfferingRevisionId::new(format!("{}-terms", offer.id)),
            SupplierOfferingRevisionData::from_gross_prices(FromGrossPricesParams {
                supplier_offering_id: SupplierOfferingId::new(offer.id),
                revision_no: 1,
                dropship_supply_price_gross: "11".parse().unwrap(),
                bulk_supply_price_gross: Some("10".parse().unwrap()),
                input_tax_rate: "0.13".parse().unwrap(),
                bulk_minimum_order_quantity: Some("1".parse().unwrap()),
                product_capabilities: Vec::new(),
                valid_from: date(offer.from),
                valid_to: offer.to.map(date),
                prefill_source_refs: PrefillSourceRefs {
                    input_tax_rate: None,
                    valid_from_date: None,
                    valid_from_timezone: None,
                    valid_from_calendar_version: None,
                },
            }),
        )
        .unwrap()
    }

    fn facts(offers: &[Offer], policy: &DeliveryPolicy) -> ActiveOfferings {
        let mut facts = ActiveOfferings::default();
        for offer in offers {
            let mut offering = SupplierOffering::new(
                SupplierOfferingId::new(offer.id),
                SupplierOfferingData {
                    sku_id: SkuId::new("sku-1"),
                    supplier_id: SupplierAccountId::new(offer.supplier),
                    supplier_product_code: None,
                    supplier_sku_code: offer.id.into(),
                    source_type: OfferingSourceType::Manual,
                    source_connection_id: None,
                    maintainer_user_id: "owner".into(),
                    business_org_unit_id: "org".into(),
                },
                "test",
            )
            .unwrap();
            let revision = revision(offer);
            offering.stable.current_revision_id = Some(revision.base.id.clone());
            let mut delivery = resolve_offering_delivery(&offering, &[]);
            delivery.policy = policy.clone();
            facts.deliveries.insert(offer.id.into(), delivery);
            facts.offerings.push(offering);
            facts.revisions.insert(revision.base.id.clone(), revision);
            facts.availabilities.insert(
                offer.id.into(),
                SupplierOfferingAvailability::new(
                    SupplierOfferingAvailabilityId::new(format!("{}-availability", offer.id)),
                    SupplierOfferingAvailabilityData {
                        supplier_offering_id: SupplierOfferingId::new(offer.id),
                        availability_status: offer.status,
                        available_quantity: offer.quantity.map(|q| q.parse().unwrap()),
                        source_updated_at: None,
                        received_at: Instant::from_unix_secs(1800000000),
                        source_revision_token: None,
                        updated_by: "test".into(),
                    },
                )
                .unwrap(),
            );
        }
        facts
    }

    fn offer(
        id: &'static str,
        supplier: &'static str,
        from: &'static str,
        to: Option<&'static str>,
    ) -> Offer {
        Offer { id, supplier, from, to, status: AvailabilityStatus::Available, quantity: None }
    }

    #[test]
    fn only_valid_available_offerings_contribute_and_next_change_is_earliest() {
        let policy = DeliveryPolicy::new(
            DeliveryRuleSet::uniform(DeliveryTerm::NotDeliverable),
            DeliveryRuleSet::uniform(DeliveryTerm::FreightExtra),
        )
        .unwrap();
        let offers = [
            offer("open", "supplier-a", "2026-10-01", None),
            offer("future", "supplier-b", "2026-10-20", None),
            Offer {
                quantity: Some("0"),
                ..offer("sold-out", "supplier-c", "2026-10-01", Some("2026-10-16"))
            },
            Offer {
                status: AvailabilityStatus::Unavailable,
                ..offer("paused", "supplier-d", "2026-10-01", None)
            },
            offer("open-twin", "supplier-a", "2026-09-01", None),
            offer("expired-today", "supplier-e", "2026-10-01", Some("2026-10-14")),
        ];
        let facts = facts(&offers, &policy);

        let supplies = facts.effective_delivery(date("2026-10-14"));
        let supply = supplies.get("sku-1").unwrap();
        assert_eq!(supply.policies.len(), 2);
        assert_eq!(supply.supplier_ids, vec!["supplier-a".to_string()]);
        assert_eq!(supply.next_change_date, Some(date("2026-10-16")));
        assert!(ActiveOfferings::default().effective_delivery(date("2026-10-14")).is_empty());
    }

    #[test]
    fn missing_bulk_terms_do_not_claim_bulk_delivery_coverage() {
        let policy = DeliveryPolicy::new(
            DeliveryRuleSet::uniform(DeliveryTerm::NotDeliverable),
            DeliveryRuleSet::uniform(DeliveryTerm::FreightIncluded),
        )
        .unwrap();
        let mut facts = facts(&[offer("api", "supplier", "2026-10-01", None)], &policy);
        let revision = facts.revisions.get_mut("api-terms").unwrap();
        revision.bulk_supply_price_gross = None;
        revision.bulk_minimum_order_quantity = None;

        let supplies = facts.effective_delivery(date("2026-10-14"));
        let policies = supplies.get("sku-1").unwrap().policies.iter().collect::<Vec<_>>();
        assert_eq!(
            erp_core::delivery_coverage::delivery_reach(&policies, &RegionCode::parse("440305").unwrap()),
            erp_core::delivery_coverage::DeliveryReach::NotDeliverable
        );
    }

    #[test]
    fn expiry_date_is_the_change_date() {
        let ending = revision(&offer("ending", "supplier-a", "2026-10-01", Some("2026-10-15")));
        assert_eq!(next_validity_change(&ending, date("2026-10-14")), Some(date("2026-10-15")));
        assert_eq!(next_validity_change(&ending, date("2026-10-15")), None);
        let starting = revision(&offer("starting", "supplier-a", "2026-10-20", Some("2026-11-01")));
        assert_eq!(next_validity_change(&starting, date("2026-10-14")), Some(date("2026-10-20")));
    }
}
