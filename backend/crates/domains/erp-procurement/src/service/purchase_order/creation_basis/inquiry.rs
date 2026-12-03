//! 专项报价候选沿同一采购依据入口分组，成本与通用条款分离。
use erp_core::ids::SupplierOfferingId;
use erp_core::money::Quantity;
use rust_decimal::Decimal;

use super::mapping::settlement_terms_for;
use crate::Result;
use crate::entity::facts::SalesOrderBasisFact;
use crate::entity::purchase_order::{
    BasisGroup, BasisLine, BasisScope, CreationBasisFacts, LineSupply, PurchaseInquiryAddress,
    PurchaseInquiryQuoteSource, SalesProcurementCoverage, SalesProcurementCoverageLine, business_date_of,
    maximum_create_quantity, purchase_options, purchase_type_from_product_kind,
};

/// 由跨域读模型核验销售需求来源与接受记录后提供的专项候选。
#[derive(Debug, Clone)]
pub struct InquiryBasisCandidate {
    pub sales_order_line_id: String,
    pub supplier_offering_id: SupplierOfferingId,
    pub source: PurchaseInquiryQuoteSource,
    pub remaining_quote_quantity: Quantity,
    pub remaining_address_limits: Vec<PurchaseInquiryAddress>,
}

/// 计算已生效销售单的采购创建依据时，只把当前责任范围内、与稳定销售行及精确 SKU 匹配的专项报价加入候选。
/// 按报价修订和既有拆单维度分组；按销售缺口、报价及地址剩余、可供量和交期约束筛选。不用通用供给价替代专项条款。
pub fn inquiry_basis_groups(
    order: &SalesOrderBasisFact,
    coverage: &SalesProcurementCoverage,
    responsibility: &[String],
    facts: &CreationBasisFacts,
    candidates: &[InquiryBasisCandidate],
) -> Result<Vec<BasisGroup>> {
    if !order.is_effective {
        return Ok(vec![]);
    }

    let mut groups = Vec::new();
    for candidate in candidates {
        candidate.source.validate()?;
        let Some(line) = coverage.lines.iter().find(|line| {
            line.revision_line.sales_order_line_id.as_ref() == candidate.sales_order_line_id
                && responsibility.iter().any(|id| id == &candidate.sales_order_line_id)
        }) else {
            continue;
        };
        if candidate.source.expected_delivery_date > business_date_of(line.goods_line.fulfillment_due_at)? {
            continue;
        }

        let Some(supply) = special_supply(facts, &candidate.supplier_offering_id) else { continue };
        if supply.offering.sku_id != line.goods_line.sku_id {
            continue;
        }

        let max = maximum_create_quantity(
            line.summary.remaining_quantity,
            Some(candidate.remaining_quote_quantity),
        )?;
        let max = address_maximum(line, candidate, max)?;
        if max.to_decimal() <= Decimal::ZERO {
            continue;
        }

        append_groups(coverage, line, &supply, candidate, max, facts, &mut groups)?;
    }
    Ok(groups)
}
fn special_supply(facts: &CreationBasisFacts, id: &SupplierOfferingId) -> Option<LineSupply> {
    let offering = facts.offerings.iter().find(|offering| offering.base.id == id.as_ref())?;
    let revision = facts.revisions.get(offering.stable.current_revision_id.as_ref()?)?;
    let availability = facts.availabilities.get(&offering.base.id)?;
    Some(LineSupply {
        offering: offering.clone(),
        revision: revision.clone(),
        availability: availability.clone(),
        delivery: facts.deliveries.get(&offering.base.id).cloned().unwrap_or_default(),
    })
}

fn append_groups(
    coverage: &SalesProcurementCoverage,
    line: &SalesProcurementCoverageLine,
    supply: &LineSupply,
    candidate: &InquiryBasisCandidate,
    max: Quantity,
    facts: &CreationBasisFacts,
    groups: &mut Vec<BasisGroup>,
) -> Result<()> {
    let settlement = settlement_terms_for(facts, &supply.offering.supplier_id);
    for &(fulfillment_responsibility, price_basis) in purchase_options(line.product_kind)? {
        let scope = BasisScope {
            inquiry_quote_revision_id: Some(candidate.source.quote_revision_id.clone()),
            supplier_id: supply.offering.supplier_id.clone(),
            purchase_type: purchase_type_from_product_kind(line.product_kind)?,
            payment_term_code: settlement.payment_term_code.clone(),
            fulfillment_responsibility,
            price_basis,
        };
        let basis = BasisLine {
            coverage: line.clone(),
            supply: supply.clone(),
            max_create_quantity: max,
            inquiry_quote: Some(candidate.source.clone()),
        };
        groups.push(BasisGroup {
            revision: coverage.revision.clone(),
            scope,
            business_category: settlement.business_category.clone(),
            lines: vec![basis],
        });
    }
    Ok(())
}

fn address_maximum(
    line: &SalesProcurementCoverageLine,
    candidate: &InquiryBasisCandidate,
    max: Quantity,
) -> Result<Quantity> {
    if candidate.source.address_limits.is_empty() {
        return Ok(max);
    }
    let mut total = Decimal::ZERO;
    for row in &line.goods_line.delivery_allocations {
        let fingerprint = PurchaseInquiryAddress::fingerprint(
            &row.recipient,
            &row.phone,
            row.region_code.as_str(),
            &row.address,
        );
        let Some(limit) =
            candidate.remaining_address_limits.iter().find(|limit| limit.address_fingerprint == fingerprint)
        else {
            continue;
        };

        let assigned = line
            .goods_line
            .assigned_delivery_allocations
            .iter()
            .filter(|assigned| {
                PurchaseInquiryAddress::fingerprint(
                    &assigned.recipient,
                    &assigned.phone,
                    assigned.region_code.as_str(),
                    &assigned.address,
                ) == fingerprint
            })
            .try_fold(Decimal::ZERO, |sum, assigned| {
                sum.checked_add(assigned.quantity.to_decimal())
                    .ok_or_else(crate::error::messages::purchase_order::address_maximum_address_quantity_scope_out_of_range)
            })?;
        let remaining = row
            .quantity
            .to_decimal()
            .checked_sub(assigned)
            .ok_or_else(
                crate::error::messages::purchase_order::address_maximum_address_quantity_out_of_range,
            )?
            .max(Decimal::ZERO);
        total = total
            .checked_add(remaining.min(limit.quantity.to_decimal()))
            .ok_or_else(crate::error::messages::purchase_order::address_quantity_out_of_range)?;
    }
    Ok(max.min(Quantity::try_from(total)?))
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::{BusinessDate, Instant};

    use super::*;
    use crate::entity::facts::{
        AvailabilityFact, AvailabilityStatus, CurrentRevisionFact, FactIdentity, OfferingFact,
        OfferingRevisionFact, ProductKind, SalesCustomerSnapshotFact, SalesGoodsLineFact, SalesLineType,
        SalesRevisionFact, SalesRevisionLineFact, VersionedFactIdentity,
    };
    use crate::entity::purchase_order::{
        FulfillmentResponsibility, ProcurementCoverageSummary, SupplyPriceBasis,
    };

    fn order() -> SalesOrderBasisFact {
        SalesOrderBasisFact {
            is_effective: true,
            base: FactIdentity { id: "sales-1".into() },
            order_no: "XS001".into(),
            procurement_guard_version: 1,
        }
    }

    fn coverage(due_unix: i64) -> SalesProcurementCoverage {
        let summary = ProcurementCoverageSummary::new("10".parse().unwrap(), "0".parse().unwrap()).unwrap();
        SalesProcurementCoverage {
            revision: SalesRevisionFact {
                base: FactIdentity { id: "rev-1".into() },
                customer_snapshot: SalesCustomerSnapshotFact { customer_name: "客户".into() },
                contract_snapshot: None,
            },
            lines: vec![SalesProcurementCoverageLine {
                quantity_scale: Some(0),
                revision_line: SalesRevisionLineFact {
                    base: FactIdentity { id: "rev-line-1".into() },
                    sales_order_line_id: "sol-1".to_string().into(),
                    line_no: 1,
                    line_type: SalesLineType::GoodsService,
                    item_name_snapshot: "商品".into(),
                    spec_snapshot: None,
                    unit_snapshot: Some("件".into()),
                },
                goods_line: SalesGoodsLineFact {
                    revision_line_id: "rev-line-1".to_string().into(),
                    sku_id: "sku-1".to_string().into(),
                    sku_revision_id: "skur-1".to_string().into(),
                    fulfillment_due_at: Instant::from_unix_secs(due_unix),
                    quantity: "10".parse().unwrap(),
                    base_unit_code: "件".into(),
                    delivery_allocations: vec![],
                    assigned_delivery_allocations: vec![],
                },
                product_kind: ProductKind::Physical,
                summary,
            }],
            summary,
        }
    }

    fn facts(
        availability_status: AvailabilityStatus,
        available_quantity: Option<&str>,
        bulk_price: Option<&str>,
        bulk_moq: Option<&str>,
    ) -> CreationBasisFacts {
        CreationBasisFacts {
            offerings: vec![OfferingFact {
                base: FactIdentity { id: "off-1".into() },
                version: 1,
                stable: CurrentRevisionFact { current_revision_id: Some("offrev-1".into()) },
                sku_id: "sku-1".to_string().into(),
                supplier_id: "sup-1".to_string().into(),
            }],
            revisions: [(
                "offrev-1".into(),
                OfferingRevisionFact {
                    base: FactIdentity { id: "offrev-1".into() },
                    version: 1,
                    supplier_offering_id: "off-1".to_string().into(),
                    valid_from: "2000-01-01".parse().unwrap(),
                    valid_to: None,
                    bulk_supply_price_gross: bulk_price.map(|v| v.parse().unwrap()),
                    dropship_supply_price_gross: "60".parse().unwrap(),
                    input_tax_rate: "0.13".parse().unwrap(),
                    bulk_minimum_order_quantity: bulk_moq.map(|v| v.parse().unwrap()),
                },
            )]
            .into(),
            availabilities: [(
                "off-1".into(),
                AvailabilityFact {
                    base: VersionedFactIdentity { id: "avail-1".into(), version: 1 },
                    supplier_offering_id: "off-1".to_string().into(),
                    availability_status,
                    available_quantity: available_quantity.map(|v| v.parse().unwrap()),
                    source_revision_token: None,
                },
            )]
            .into(),
            ..CreationBasisFacts::default()
        }
    }

    fn candidate(remaining: &str, expected_date: &str) -> InquiryBasisCandidate {
        InquiryBasisCandidate {
            sales_order_line_id: "sol-1".into(),
            supplier_offering_id: "off-1".to_string().into(),
            remaining_quote_quantity: remaining.parse().unwrap(),
            remaining_address_limits: vec![],
            source: PurchaseInquiryQuoteSource {
                inquiry_id: "iq-1".into(),
                requirement_version: 1,
                feedback_round: 1,
                inquiry_line_id: "demand-1".into(),
                quote_id: "q-1".into(),
                quote_revision_id: "qr-1".into(),
                quote_revision_no: 1,
                quote_version: 1,
                unit_cost_gross: "42".parse().unwrap(),
                input_tax_rate: "0.06".parse().unwrap(),
                available_quantity: "8".parse().unwrap(),
                address_limits: vec![],
                expected_delivery_date: expected_date.parse().unwrap(),
                valid_to: None,
            },
        }
    }

    #[test]
    fn inquiry_quote_ignores_general_availability_and_missing_bulk_terms() {
        let coverage = coverage(4_102_444_800);
        let facts = facts(AvailabilityStatus::Unavailable, Some("0"), None, None);
        let groups = inquiry_basis_groups(
            &order(),
            &coverage,
            &["sol-1".into()],
            &facts,
            &[candidate("7", "2026-01-01")],
        )
        .unwrap();

        assert_eq!(groups.len(), 3);
        assert!(groups.iter().any(|g| {
            g.scope.fulfillment_responsibility == FulfillmentResponsibility::Warehouse
                && g.scope.price_basis == SupplyPriceBasis::Bulk
        }));
        assert!(groups.iter().any(|g| {
            g.scope.fulfillment_responsibility == FulfillmentResponsibility::SupplierDirect
                && g.scope.price_basis == SupplyPriceBasis::Dropship
        }));
        assert!(groups.iter().any(|g| {
            g.scope.fulfillment_responsibility == FulfillmentResponsibility::SupplierDirect
                && g.scope.price_basis == SupplyPriceBasis::Bulk
        }));
        for group in &groups {
            assert_eq!(group.lines[0].max_create_quantity, "7".parse().unwrap());
            assert_eq!(group.lines[0].unit_cost(group.scope.price_basis).unwrap(), "42".parse().unwrap());
            assert_eq!(group.lines[0].tax_rate(), "0.06".parse().unwrap());
        }
    }

    #[test]
    fn inquiry_quote_respects_due_date_scope_and_remaining_quantity() {
        let coverage = coverage(1_767_225_600); // 2026-01-01 08:00+08
        let due = business_date_of(coverage.lines[0].goods_line.fulfillment_due_at).unwrap();
        let next_day = BusinessDate::from_ymd(2099, 1, 2).unwrap();
        assert!(next_day > due);

        let facts = facts(AvailabilityStatus::Available, Some("10"), Some("50"), Some("1"));
        assert!(
            inquiry_basis_groups(
                &order(),
                &coverage,
                &["sol-1".into()],
                &facts,
                &[candidate("7", "2099-01-02")],
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            inquiry_basis_groups(
                &order(),
                &coverage,
                &["other-line".into()],
                &facts,
                &[candidate("7", "2026-01-01")],
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            inquiry_basis_groups(
                &order(),
                &coverage,
                &["sol-1".into()],
                &facts,
                &[candidate("0", "2026-01-01")],
            )
            .unwrap()
            .is_empty()
        );
    }
}
