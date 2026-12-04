use erp_core::ids::{SalesChangeSubmissionId, SalesOrderId, SalesOrderRevisionId, SalesOrderRevisionLineId};
use erp_procurement::entity::facts::{
    FactIdentity, SalesGoodsLineFact, SalesLineType, SalesRevisionLineFact,
};
use erp_procurement::entity::purchase_order::{
    PurchaseDeliveryAllocation, PurchaseOrder, PurchaseSourceImpact, predict_source_impacts,
};
use erp_procurement::ports::coverage::ProcurementCoveragePort;
use erp_sales::entity::sales_order::{LineType, SalesOrder};
use erp_sales::entity::sales_review::SalesChangeSubmissionLine;
use erp_sales::repository::SalesReviewExt;
use erp_sales::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};

/// 依据待审批销售变更的提交内容预判受影响采购。
///
/// # 参数
/// * `order` - 来源销售单
/// * `submission_id` - 变更当前提交
///
/// # 返回
/// 返回参与覆盖的采购与预判结果；预判仅供审批参考。
///
/// # 错误
/// 销售单缺少当前版本、覆盖事实不完整或读取失败时返回错误。
pub(super) async fn predict_change_impacts(
    db: &Database,
    coverage: &dyn ProcurementCoveragePort,
    order: &SalesOrder,
    submission_id: &str,
    executor: &mut dyn Executor,
) -> Result<(Vec<PurchaseOrder>, Vec<PurchaseSourceImpact>)> {
    let revision_id =
        order.current_revision_id().ok_or_else(crate::errors::purchase_impact_sales_revision_missing)?;
    let facts = coverage
        .load_procurement_coverage_facts(
            &SalesOrderRevisionId::new(revision_id),
            &SalesOrderId::new(&order.base.id),
            executor,
        )
        .await?;

    let lines = db
        .sales_change_submission_lines()
        .list_lines_by_submission(&SalesChangeSubmissionId::new(submission_id), executor)
        .await?;
    let proposed = lines.into_iter().filter_map(proposed_line_fact).collect();

    let impacts = predict_source_impacts(&facts, &format!("proposed:{submission_id}"), proposed)
        .map_err(Error::Logic)?;
    Ok((facts.purchase_orders, impacts))
}

// 处理采购授权映射时，投影销售变更提交的商品/服务行，作为预判时的拟生效销售行。
//
// 调用参数：
// * `value` - 销售变更提交行
//
// 商品/服务行且字段完整时返回公共行与商品子行；卡券行或缺字段时返回 `None`。
fn proposed_line_fact(
    value: SalesChangeSubmissionLine,
) -> Option<(SalesRevisionLineFact, SalesGoodsLineFact)> {
    if value.line_type != LineType::GoodsService {
        return None;
    }

    let goods = SalesGoodsLineFact {
        revision_line_id: SalesOrderRevisionLineId::new(&value.base.id),
        sku_id: value.sku_id?,
        sku_revision_id: value.sku_revision_id?,
        quantity: value.quantity?,
        base_unit_code: value.base_unit_code?,
        fulfillment_due_at: value.fulfillment_due_at?,
        delivery_allocations: value
            .delivery_allocations
            .into_iter()
            .map(|row| PurchaseDeliveryAllocation {
                recipient: row.recipient,
                phone: row.phone,
                region_code: row.region_code,
                region_name: row.region_name,
                address: row.address,
                quantity: row.quantity,
            })
            .collect(),
        assigned_delivery_allocations: Vec::new(),
    };

    let line = SalesRevisionLineFact {
        base: FactIdentity { id: value.base.id },
        sales_order_line_id: value.sales_order_line_id,
        line_no: value.line_no,
        line_type: SalesLineType::GoodsService,
        item_name_snapshot: value.item_name_snapshot,
        spec_snapshot: value.spec_snapshot,
        unit_snapshot: value.unit_snapshot,
    };
    Some((line, goods))
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesChangeSubmissionLineId, SalesOrderLineId, SkuId, SkuRevisionId};
    use erp_core::region::RegionCode;
    use erp_sales::entity::sales_order::{GoodsLineFields, SalesDeliveryAllocation, SalesPricingMode};
    use erp_sales::entity::sales_review::SalesChangeSubmissionLineData;

    use super::*;
    fn proposed_goods_line() -> SalesChangeSubmissionLine {
        let mut line = SalesChangeSubmissionLine::new(
            SalesChangeSubmissionLineId::new("proposed-line"),
            SalesChangeSubmissionId::new("submission"),
            SalesChangeSubmissionLineData {
                sales_order_line_id: SalesOrderLineId::new("sales-line"),
                line_no: 3,
                line_type: LineType::GoodsService,
                sales_tax_rate: "0.13".parse().unwrap(),
                item_name_snapshot: "商品快照".into(),
                spec_snapshot: Some("规格快照".into()),
                unit_snapshot: Some("盒".into()),
                goods: Some(GoodsLineFields {
                    sku_id: SkuId::new("sku"),
                    sku_revision_id: SkuRevisionId::new("sku-revision"),
                    welfare_scenario: None,
                    procurement_supply_price_gross: Some("10".parse().unwrap()),
                    procurement_price_basis: None,
                    fulfillment_due_at: Instant::from_unix_secs(1_800_000_000),
                    quantity: "2.125".parse().unwrap(),
                    base_unit_code: "BOX".into(),
                    unit_price_gross: "12".parse().unwrap(),
                    pricing_mode: SalesPricingMode::Manual,
                    delivery_allocations: Vec::new(),
                }),
                voucher: None,
            },
        )
        .unwrap();
        line.base = BaseModel::fake();
        line.base.id = "proposed-line".into();
        line.delivery_allocations = ["1.25", "0.875"]
            .into_iter()
            .map(|quantity| SalesDeliveryAllocation {
                recipient: quantity.into(),
                phone: "13800000000".into(),
                region_code: RegionCode::parse_leaf("310101").unwrap(),
                region_name: "上海市黄浦区".into(),
                address: format!("地址 {quantity}"),
                quantity: quantity.parse().unwrap(),
            })
            .collect();
        line
    }

    #[test]
    fn proposed_line_preserves_snapshots_exact_quantities_and_delivery_order() {
        let input = proposed_goods_line();
        let deliveries = input.delivery_allocations.clone();
        let (line, goods) = proposed_line_fact(input).unwrap();

        assert_eq!(line.base.id, "proposed-line");
        assert_eq!(line.sales_order_line_id.as_ref(), "sales-line");
        assert_eq!(line.line_no, 3);
        assert_eq!(line.line_type, SalesLineType::GoodsService);
        assert_eq!(line.item_name_snapshot, "商品快照");
        assert_eq!(line.spec_snapshot.as_deref(), Some("规格快照"));
        assert_eq!(line.unit_snapshot.as_deref(), Some("盒"));

        assert_eq!(goods.revision_line_id.as_ref(), "proposed-line");
        assert_eq!(goods.sku_id.as_ref(), "sku");
        assert_eq!(goods.sku_revision_id.as_ref(), "sku-revision");
        assert_eq!(goods.quantity, "2.125".parse().unwrap());
        assert_eq!(goods.base_unit_code, "BOX");
        assert_eq!(goods.fulfillment_due_at, Instant::from_unix_secs(1_800_000_000));

        assert!(goods.assigned_delivery_allocations.is_empty());
        assert_eq!(goods.delivery_allocations.len(), deliveries.len());
        for (actual, expected) in goods.delivery_allocations.iter().zip(deliveries) {
            assert_eq!(actual.recipient, expected.recipient);
            assert_eq!(actual.phone, expected.phone);
            assert_eq!(actual.region_code, expected.region_code);
            assert_eq!(actual.region_name, expected.region_name);
            assert_eq!(actual.address, expected.address);
            assert_eq!(actual.quantity, expected.quantity);
        }
    }

    #[test]
    fn proposed_line_preserves_empty_delivery_and_missing_field_semantics() {
        let mut empty = proposed_goods_line();
        empty.delivery_allocations.clear();
        assert!(proposed_line_fact(empty).unwrap().1.delivery_allocations.is_empty());

        for missing in 0..6 {
            let mut input = proposed_goods_line();
            match missing {
                0 => input.sku_id = None,
                1 => input.sku_revision_id = None,
                2 => input.quantity = None,
                3 => input.base_unit_code = None,
                4 => input.fulfillment_due_at = None,
                5 => input.line_type = LineType::Voucher,
                _ => unreachable!(),
            }
            assert!(proposed_line_fact(input).is_none(), "missing field {missing}");
        }
    }
}
