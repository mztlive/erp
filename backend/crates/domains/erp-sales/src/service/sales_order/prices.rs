//! 已授权销售行的价格对比；只读锁定 SKU 修订，不使用当前目录价格。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{SalesOrderRevisionLineId, SkuId, SkuRevisionId};
use erp_core::money::{Amount, UnitPrice};
use mongodb::Database;
use persistence_core::Executor;
use serde::Serialize;

use crate::Result;
use crate::dto::sales_order::{SalesOrderWorkingCopyLineView, SalesReferencePricesView};
use crate::entity::sales_order::SalesProcurementPriceBasis;
use crate::entity::sales_order::inquiry_source::SalesOrderInquirySource;
use crate::repository::SalesOrderExt;
use crate::repository::prelude::*;
use crate::repository::sales_order::inquiry_source::inquiry_sources_by_orders;
use crate::repository::sales_order::revision_lines;

/// 同一销售版本行的含税单价对比；缺失原价不伪装成零或未调价。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SalesLinePrices {
    pub original_procurement_supply_price_gross: Option<UnitPrice>,
    pub procurement_supply_price_gross: Option<UnitPrice>,
    pub unit_price_gross: Option<UnitPrice>,
    pub procurement_price_basis: Option<SalesProcurementPriceBasis>,
}

impl From<&SalesOrderWorkingCopyLineView> for SalesLinePrices {
    fn from(line: &SalesOrderWorkingCopyLineView) -> Self {
        Self {
            original_procurement_supply_price_gross: line.original_procurement_supply_price_gross,
            procurement_supply_price_gross: line.procurement_supply_price_gross,
            unit_price_gross: line.unit_price_gross,
            procurement_price_basis: line.procurement_price_basis,
        }
    }
}

pub fn sku_revision_ids(lines: &[SalesOrderWorkingCopyLineView]) -> Vec<SkuRevisionId> {
    lines.iter().filter_map(|line| line.sku_revision_id.clone()).collect::<HashSet<_>>().into_iter().collect()
}

/// 仅在销售行与目录修订的 SKU 和修订 ID 同时匹配时采用参考价。
pub fn apply_reference_prices(
    lines: &mut [SalesOrderWorkingCopyLineView],
    revisions: &HashMap<(SkuId, SkuRevisionId), SalesReferencePricesView>,
) -> Result<()> {
    if !lines.iter().any(|line| line.sku_revision_id.is_some()) {
        return Ok(());
    }
    for line in lines {
        line.reference_prices = line
            .sku_id
            .as_ref()
            .zip(line.sku_revision_id.as_ref())
            .and_then(|(sku, id)| revisions.get(&(sku.clone(), id.clone())).cloned());
        line.original_procurement_supply_price_gross =
            original_price(line.reference_prices.as_ref(), line.procurement_price_basis)
                .map(|price| UnitPrice::try_from(price.to_decimal()))
                .transpose()?;
    }
    Ok(())
}

/// 指定修订行的销售价格及原询价来源。目录价格由消费方按精确修订读取。
#[derive(Default)]
pub struct RevisionPrices {
    lines: Vec<SalesOrderWorkingCopyLineView>,
    inquiries: Vec<SalesOrderInquirySource>,
}

impl RevisionPrices {
    pub fn sku_revision_ids(&self) -> Vec<SkuRevisionId> {
        sku_revision_ids(&self.lines)
    }

    pub fn with_reference_prices(
        mut self,
        prices: &HashMap<(SkuId, SkuRevisionId), SalesReferencePricesView>,
    ) -> Result<HashMap<String, SalesLinePrices>> {
        apply_reference_prices(&mut self.lines, prices)?;
        apply_inquiry_prices(&mut self.lines, &self.inquiries);
        Ok(self.lines.iter().map(|line| (line.id.clone(), SalesLinePrices::from(line))).collect())
    }
}

pub async fn revision_line_prices(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<RevisionPrices> {
    if ids.is_empty() {
        return Ok(RevisionPrices::default());
    }
    let ids = ids.iter().cloned().collect::<HashSet<_>>().into_iter().collect::<Vec<_>>();
    let lines = revision_lines(db, &ids, executor).await?;
    let goods = db
        .sales_order_goods_service_line_revisions()
        .list_by_revision_line_ids(
            &ids.iter().map(SalesOrderRevisionLineId::new).collect::<Vec<_>>(),
            executor,
        )
        .await?;

    let views = lines
        .iter()
        .map(|line| {
            SalesOrderWorkingCopyLineView::from_revision_line(
                line,
                goods.iter().find(|goods| goods.revision_line_id.as_ref() == line.base.id),
                None,
            )
        })
        .collect::<Result<Vec<_>>>()?;

    let revision_ids =
        lines.iter().map(|line| line.sales_order_revision_id.to_string()).collect::<HashSet<_>>();
    let revisions = db
        .sales_order_revisions()
        .find_revisions_by_ids(&revision_ids.into_iter().collect::<Vec<_>>(), executor)
        .await?;
    let order_ids =
        revisions.iter().map(|revision| revision.sales_order_id.to_string()).collect::<HashSet<_>>();
    let inquiries = if views.iter().any(|line| line.procurement_price_basis.is_none()) {
        inquiry_sources_by_orders(db, &order_ids.into_iter().collect::<Vec<_>>(), executor).await?
    } else {
        vec![]
    };
    Ok(RevisionPrices { lines: views, inquiries })
}

// 为已授权销售行补齐询价转单时保存的原报价，价格精度沿用四位。
//
// 调用参数：
// `db`、授权行 `lines`、这些行所属的 `order_ids` 与调用方执行器。
//
// 仅在稳定行及 SKU 修订匹配且没有商品池取价档位时采用原询价快照。
//
// 来源读取失败时返回错误；不匹配的行保持原来的未知值。
pub async fn enrich_inquiry_prices(
    db: &Database,
    lines: &mut [SalesOrderWorkingCopyLineView],
    order_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<()> {
    if order_ids.is_empty() || !lines.iter().any(|line| line.procurement_price_basis.is_none()) {
        return Ok(());
    }

    let sources = inquiry_sources_by_orders(db, order_ids, executor).await?;
    apply_inquiry_prices(lines, &sources);
    Ok(())
}

fn apply_inquiry_prices(lines: &mut [SalesOrderWorkingCopyLineView], sources: &[SalesOrderInquirySource]) {
    for line in lines {
        if let Some(price) = inquiry_price(
            &line.sales_order_line_id,
            line.sku_id.as_ref(),
            line.sku_revision_id.as_ref(),
            line.procurement_price_basis,
            sources,
        ) {
            line.original_procurement_supply_price_gross = Some(price);
        }
    }
}

fn inquiry_price(
    line_id: &str,
    sku_id: Option<&SkuId>,
    revision_id: Option<&SkuRevisionId>,
    basis: Option<SalesProcurementPriceBasis>,
    sources: &[SalesOrderInquirySource],
) -> Option<UnitPrice> {
    if basis.is_some() {
        return None;
    }
    sources
        .iter()
        .flat_map(|source| &source.lines)
        .find(|binding| {
            binding.sales_order_line_id.as_ref() == line_id
                && sku_id == Some(&binding.sku_id)
                && revision_id == Some(&binding.sku_revision_id)
        })
        .and_then(|binding| binding.price.unit_price_gross)
}

fn original_price(
    prices: Option<&SalesReferencePricesView>,
    basis: Option<SalesProcurementPriceBasis>,
) -> Option<Amount> {
    let prices = prices?;
    match basis? {
        SalesProcurementPriceBasis::Bulk => prices.bulk_price_gross,
        SalesProcurementPriceBasis::Dropship => prices.sales_visible_price_gross,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_price_preserves_tier_missing_zero_and_unknown_basis() {
        use SalesProcurementPriceBasis::{Bulk, Dropship};
        let mut prices = SalesReferencePricesView {
            sales_visible_price_gross: Some("10".parse().unwrap()),
            bulk_price_gross: Some("8".parse().unwrap()),
            bulk_min_quantity: None,
            market_price: None,
        };
        assert_eq!(original_price(Some(&prices), Some(Bulk)), prices.bulk_price_gross);
        assert_eq!(original_price(Some(&prices), Some(Dropship)), prices.sales_visible_price_gross);
        assert_eq!(original_price(Some(&prices), None), None);
        assert_eq!(original_price(None, Some(Bulk)), None);

        prices.bulk_price_gross = None;
        assert_eq!(original_price(Some(&prices), Some(Bulk)), None);
        prices.bulk_price_gross = Some("0".parse().unwrap());
        assert_eq!(original_price(Some(&prices), Some(Bulk)), prices.bulk_price_gross);
    }
    #[test]
    fn inquiry_original_price_uses_frozen_binding_and_preserves_four_decimals() {
        use entity_core::BaseModel;
        use erp_core::common::time::Instant;
        use erp_core::ids::{CustomerAccountId, SalesOrderLineId};

        use crate::entity::sales_inquiry::InquirySupplyPrice;
        use crate::entity::sales_order::inquiry_source::InquirySalesLineBinding;

        let sku = SkuId::new("sku");
        let revision = SkuRevisionId::new("locked");
        let other_sku = SkuId::new("other");
        let current_revision = SkuRevisionId::new("current");
        let mut source = SalesOrderInquirySource {
            base: BaseModel::fake(),
            inquiry_id: "inquiry".into(),
            inquiry_no: "IQ-1".into(),
            requirement_version: 1,
            feedback_round: 1,
            customer_id: CustomerAccountId::new("customer"),
            consumed: true,
            released: false,
            fees: Vec::new(),
            lines: vec![InquirySalesLineBinding {
                sales_order_line_id: SalesOrderLineId::new("line"),
                inquiry_line_id: "demand".into(),
                price: InquirySupplyPrice {
                    price_id: "price".into(),
                    unit_price_gross: Some("8.1234".parse().unwrap()),
                    tax_rate: Some("0.13".parse().unwrap()),
                    valid_until: Instant::from_unix_secs(1),
                },
                sku_id: sku.clone(),
                sku_revision_id: revision.clone(),
                fulfillment_due_at: Instant::from_unix_secs(2),
                quantity: "2".parse().unwrap(),
                allocations: Vec::new(),
            }],
        };

        let read = |line, sku, revision, basis, source: &SalesOrderInquirySource| {
            inquiry_price(line, sku, revision, basis, std::slice::from_ref(source))
        };
        assert_eq!(
            read("line", Some(&sku), Some(&revision), None, &source),
            source.lines[0].price.unit_price_gross
        );
        assert_eq!(read("other", Some(&sku), Some(&revision), None, &source), None);
        assert_eq!(read("line", Some(&other_sku), Some(&revision), None, &source), None);
        assert_eq!(read("line", Some(&sku), Some(&current_revision), None, &source), None);
        assert_eq!(
            read("line", Some(&sku), Some(&revision), Some(SalesProcurementPriceBasis::Bulk), &source),
            None
        );

        source.lines[0].price.unit_price_gross = Some("0".parse().unwrap());
        assert_eq!(
            read("line", Some(&sku), Some(&revision), None, &source),
            source.lines[0].price.unit_price_gross
        );

        source.lines[0].price.unit_price_gross = None;
        assert_eq!(read("line", Some(&sku), Some(&revision), None, &source), None);
    }
}
