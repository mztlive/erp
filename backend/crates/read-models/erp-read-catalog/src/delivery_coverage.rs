//! SKU 配送覆盖的只读事实和后台刷新计算。

use std::collections::HashMap;

use erp_catalog::repository::prelude::*;
use erp_catalog::{CatalogExt, ProductKind};
use erp_core::common::time::BusinessDate;
use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRuleSet, DeliveryTerm};
use erp_core::ids::SkuId;
use erp_procurement::entity::facts::{AvailabilityStatus, OfferingRevisionFact};
use erp_procurement::entity::purchase_order::CreationBasisFacts;
use erp_supply::entity::supplier_offering::{SkuDeliveryCoverage, SkuDeliveryCoverageMemo, SkuDeliveryInput};
use mongodb::Database;
use persistence_core::{Executor, Result};

use crate::load_creation_basis_facts;

/// 调用此入口时，为后台重算生成一批 SKU 配送覆盖记录。
///
/// # 参数
/// * `db` - 供给、商品与配送模板所在数据库。
/// * `sku_ids` - 当前待重算批次的公司 SKU。
/// * `today` - 有效期判定日。
/// * `computed_at` - 记录的计算时间（Unix 秒）。
/// * `memo` - 本轮重算的政策计算缓存。
/// * `executor` - 待重算批次读取及保存使用的原执行器。
///
/// # 返回
/// 返回可按原待重算标记序号保存的覆盖记录；不开放供给事实读取入口。
///
/// # 错误
/// 供给、模板或商品事实读取失败时返回错误。
pub async fn delivery_coverage_refresh_records(
    db: &Database,
    sku_ids: &[String],
    today: BusinessDate,
    computed_at: i64,
    memo: &mut SkuDeliveryCoverageMemo,
    executor: &mut dyn Executor,
) -> Result<Vec<SkuDeliveryCoverage>> {
    let inputs = sku_delivery_inputs(db, sku_ids, today, executor).await?;
    Ok(inputs
        .into_iter()
        .map(|input| {
            let coverage = memo.coverage(&input);
            input.into_record(coverage, computed_at)
        })
        .collect())
}

// 只为当前后台投影批次读取有效供给与商品配送限制。
async fn sku_delivery_inputs(
    db: &Database,
    sku_ids: &[String],
    today: BusinessDate,
    executor: &mut dyn Executor,
) -> Result<Vec<SkuDeliveryInput>> {
    let ids = sku_ids.iter().map(|id| SkuId::new(id.as_str())).collect::<Vec<_>>();
    let facts = load_creation_basis_facts(db, &ids, executor).await?;
    let restricted = restricted_skus(db, &ids, executor).await?;

    let mut supplies = effective_supply(&facts, today);
    Ok(sku_ids
        .iter()
        .map(|sku_id| {
            let supply = supplies.remove(sku_id).unwrap_or_default();
            let mut policies: Vec<DeliveryPolicy> = Vec::new();
            for policy in supply.policies {
                if !policies.contains(&policy) {
                    policies.push(policy);
                }
            }
            SkuDeliveryInput {
                sku_id: sku_id.clone(),
                restricted: restricted.get(sku_id).copied().unwrap_or(true),
                policies,
                supplier_ids: supply.supplier_ids,
                next_change_date: supply.next_change_date,
            }
        })
        .collect())
}

// 处理 SKU 配送覆盖时，读取 SKU 是否为实物商品；虚拟商品、线下服务与卡券不受配送范围限制。
async fn restricted_skus(
    db: &Database,
    sku_ids: &[SkuId],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, bool>> {
    let skus = db.skus().find_by_ids(sku_ids, executor).await?;
    let product_ids = skus.iter().map(|sku| sku.product_id.clone()).collect::<Vec<_>>();
    let products = db.products().find_by_ids(&product_ids, executor).await?;
    let kinds = products
        .into_iter()
        .map(|product| (product.base.id.clone(), product.product_kind))
        .collect::<HashMap<_, _>>();

    Ok(skus
        .into_iter()
        .map(|sku| {
            let kind = kinds.get(&sku.product_id.to_string()).copied();
            (sku.base.id, kind.is_none_or(|kind| kind == ProductKind::Physical))
        })
        .collect())
}

/// 一个 SKU 的有效供给汇总。
#[derive(Default)]
pub struct EffectiveSupply {
    pub policies: Vec<DeliveryPolicy>,
    supplier_ids: Vec<String>,
    next_change_date: Option<BusinessDate>,
}

/// 归集当前有效、可供的 SKU 配送政策与供应商，记录其下一次生效或失效的日期。
pub fn effective_supply(facts: &CreationBasisFacts, today: BusinessDate) -> HashMap<String, EffectiveSupply> {
    let mut supplies: HashMap<String, EffectiveSupply> = HashMap::new();
    for offering in &facts.offerings {
        let Some(revision) =
            offering.stable.current_revision_id.as_ref().and_then(|id| facts.revisions.get(id))
        else {
            continue;
        };
        let supply = supplies.entry(offering.sku_id.to_string()).or_default();
        supply.next_change_date = earliest(supply.next_change_date, next_validity_change(revision, today));

        let available = facts.availabilities.get(&offering.base.id).is_some_and(|availability| {
            availability.availability_status == AvailabilityStatus::Available
                && availability
                    .available_quantity
                    .is_none_or(|quantity| quantity.to_decimal() > rust_decimal::Decimal::ZERO)
        });
        let Some(delivery) = facts.deliveries.get(&offering.base.id) else { continue };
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

// 处理 SKU 配送覆盖时，条款下一次按日期改变有效性的日期：未来的生效日或失效日。
fn next_validity_change(revision: &OfferingRevisionFact, today: BusinessDate) -> Option<BusinessDate> {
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
    use erp_core::common::time::BusinessDate;
    use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRuleSet, DeliveryTerm};
    use erp_core::ids::{SkuId, SupplierOfferingId};
    use erp_core::region::RegionCode;
    use erp_procurement::entity::facts::{
        AvailabilityFact, AvailabilityStatus, CurrentRevisionFact, FactIdentity, OfferingFact,
        OfferingRevisionFact, VersionedFactIdentity,
    };
    use erp_procurement::entity::purchase_order::{CreationBasisFacts, OfferingDeliveryFact};

    use super::{effective_supply, next_validity_change};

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

    fn revision(offer: &Offer) -> OfferingRevisionFact {
        OfferingRevisionFact {
            base: FactIdentity { id: format!("{}-terms", offer.id) },
            version: 1,
            supplier_offering_id: SupplierOfferingId::new(offer.id),
            valid_from: date(offer.from),
            valid_to: offer.to.map(date),
            bulk_supply_price_gross: Some("10".parse().unwrap()),
            dropship_supply_price_gross: "11".parse().unwrap(),
            input_tax_rate: "0.13".parse().unwrap(),
            bulk_minimum_order_quantity: Some("1".parse().unwrap()),
        }
    }

    fn facts(offers: &[Offer], policy: &DeliveryPolicy) -> CreationBasisFacts {
        let mut facts = CreationBasisFacts::default();
        for offer in offers {
            facts.offerings.push(OfferingFact {
                base: FactIdentity { id: offer.id.into() },
                version: 1,
                stable: CurrentRevisionFact { current_revision_id: Some(format!("{}-terms", offer.id)) },
                sku_id: SkuId::new("sku-1"),
                supplier_id: offer.supplier.to_string().into(),
            });
            facts.revisions.insert(format!("{}-terms", offer.id), revision(offer));
            facts.availabilities.insert(
                offer.id.into(),
                AvailabilityFact {
                    base: VersionedFactIdentity { id: format!("{}-availability", offer.id), version: 1 },
                    supplier_offering_id: SupplierOfferingId::new(offer.id),
                    availability_status: offer.status,
                    available_quantity: offer.quantity.map(|value| value.parse().unwrap()),
                    source_revision_token: None,
                },
            );
            facts.deliveries.insert(
                offer.id.into(),
                OfferingDeliveryFact { policy: policy.clone(), ..Default::default() },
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

        let supplies = effective_supply(&facts, date("2026-10-14"));
        let supply = supplies.get("sku-1").unwrap();
        assert_eq!(supply.policies.len(), 2);
        assert_eq!(supply.supplier_ids, vec!["supplier-a".to_string()]);
        assert_eq!(supply.next_change_date, Some(date("2026-10-16")));
        assert!(effective_supply(&CreationBasisFacts::default(), date("2026-10-14")).is_empty());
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

        let supplies = effective_supply(&facts, date("2026-10-14"));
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
