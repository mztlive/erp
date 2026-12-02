//! 采购领域已形成的精确依据到 HTTP 展示视图的映射。
use std::collections::BTreeSet;

use erp_core::ids::SupplierAccountId;
use erp_core::money::{Amount, UnitPrice, line_amounts};
use erp_procurement::entity::facts::SalesOrderBasisFact;
use erp_procurement::entity::purchase_order::{
    BasisGroup, BasisLine, BasisScope, CreationBasisFacts, FulfillmentResponsibility, PurchaseType,
    StockBasisGroup, StockBasisLine, SupplyPriceBasis, basis_id_for, stable_line_id, stock_basis_id_for,
};
use erp_procurement::service::purchase_order::creation_basis::business_date_of;
use erp_procurement::service::purchase_order::shared::zero_amount;

use super::super::dto::{
    CreationBasisDeliveryView, CreationBasisLineView, CreationBasisView, DeliveryRegionTermView,
    WarehouseDeliveryTermView,
};
use super::super::query;
use super::super::repository::WarehouseRegionFact;
use crate::Result;
// 装配采购创建依据视图时，生成一条精确创建依据视图。
//
// 调用参数：
// * `order` - 销售稳定单
// * `group` - 精确依据分组
// * `facts` - 批量供应商结算事实
// * `sales_owner_name` - 销售负责人展示名
// * `work_item_id` - 冻结本依据责任范围的开放供给分配任务
// * `warehouses` - 启用仓库所在地区，用于集采入仓判定
//
// 返回前端可直接选择逐行数量的依据视图。
//
// 履约期限无法转换为业务日期时返回错误。
//
// 业务边界：
// 预计金额按 `max_create_quantity` 逐行舍入后汇总；供应商名称只从批量事实读取。
pub(super) fn build_basis_view(
    order: &SalesOrderBasisFact,
    group: &BasisGroup,
    facts: &CreationBasisFacts,
    sales_owner_name: Option<String>,
    work_item_id: &str,
    warehouses: &[WarehouseRegionFact],
) -> Result<CreationBasisView> {
    let supplier_id = group.scope.supplier_id.as_ref();
    let supplier_name =
        query::supplier_display(supplier_id, facts.supplier_names.get(supplier_id).map(String::as_str));

    let mut estimated = zero_amount();
    let mut lines = Vec::with_capacity(group.lines.len());
    for line in &group.lines {
        let cost = line.unit_cost(group.scope.price_basis)?;
        let (gross, _, _) = line_amounts(cost, line.max_create_quantity, line.tax_rate());
        estimated = estimated.checked_add(gross);
        let delivery = delivery_view(line, &group.scope, warehouses);
        lines
            .push(basis_line_view(line, &group.scope.supplier_id, cost, gross)?.with_delivery_view(delivery));
    }

    Ok(CreationBasisView::new(
        work_item_id.to_string(),
        basis_id_for(order, group, work_item_id, None),
        order.base.id.clone(),
        order.order_no.clone(),
        group.revision.customer_snapshot.customer_name.clone(),
        group.revision.base.id.clone(),
        group.scope.supplier_id.to_string(),
        supplier_name,
        group.scope.purchase_type.as_str().to_string(),
        group.scope.fulfillment_responsibility.as_str().to_string(),
        group.scope.payment_term_code.clone(),
        estimated.to_string(),
    )
    .with_contract_no(group.revision.contract_snapshot.as_ref().map(|snapshot| snapshot.contract_no.clone()))
    .with_sales_owner_name(sales_owner_name)
    .with_business_category(group.business_category.clone())
    .with_price_basis(group.scope.price_basis.as_str())
    .with_inquiry_source(group.lines.first().and_then(|line| line.inquiry_quote.as_ref()))
    .with_source_inquiry(facts.source_inquiry_id.is_some())
    .with_lines(lines))
}

// 依据依据范围计算一条依据行的配送判定视图。
//
// 调用参数：
// * `line` - 依据行
// * `scope` - 依据范围
// * `warehouses` - 启用仓库所在地区
//
// 直发返回逐销售收货地区判定，集采入仓返回逐仓库判定，集采直发附带起订量。
fn delivery_view(
    line: &BasisLine,
    scope: &BasisScope,
    warehouses: &[WarehouseRegionFact],
) -> CreationBasisDeliveryView {
    if line.inquiry_quote.is_some() {
        return CreationBasisDeliveryView {
            supplier_offering_id: Some(line.supply.offering.base.id.clone()),
            ..CreationBasisDeliveryView::default()
        };
    }
    let delivery = &line.supply.delivery;
    let mode = scope.price_basis.delivery_mode();
    let mut view = CreationBasisDeliveryView {
        delivery_template_name: delivery.template_name.clone(),
        supplier_offering_id: Some(line.supply.offering.base.id.clone()),
        ..CreationBasisDeliveryView::default()
    };

    match scope.fulfillment_responsibility {
        FulfillmentResponsibility::SupplierDirect => {
            let regions = line
                .coverage
                .goods_line
                .delivery_allocations
                .iter()
                .map(|allocation| allocation.region_code.clone())
                .collect::<BTreeSet<_>>();
            view.delivery_terms = regions
                .into_iter()
                .map(|region| DeliveryRegionTermView {
                    term: delivery.policy.judge(mode, &region),
                    region_code: region.to_string(),
                })
                .collect();
        },
        FulfillmentResponsibility::Warehouse => {
            view.warehouse_delivery_terms = warehouses
                .iter()
                .map(|warehouse| WarehouseDeliveryTermView {
                    warehouse_id: warehouse.warehouse_id.clone(),
                    region_name: warehouse.region_code.full_name(),
                    term: delivery.policy.judge(mode, &warehouse.region_code),
                })
                .collect();
        },
        _ => {},
    }

    if scope.fulfillment_responsibility == FulfillmentResponsibility::SupplierDirect
        && scope.price_basis == SupplyPriceBasis::Bulk
        && line.inquiry_quote.is_none()
    {
        view.bulk_minimum_order_quantity =
            line.supply.revision.bulk_minimum_order_quantity.map(|value| value.to_string());
    }
    view
}

// 装配采购创建依据视图时，生成一个现有库存供给依据视图。
//
// 调用参数：
// * `order` - 销售稳定单。
// * `group` - 现有库存供给分组。
// * `sales_owner_name` - 销售负责人展示名。
// * `work_item_id` - 冻结本依据责任范围的开放任务。
//
// 履约期限无法转换为业务日期时返回错误。
pub(super) fn build_stock_basis_view(
    order: &SalesOrderBasisFact,
    group: &StockBasisGroup,
    sales_owner_name: Option<String>,
    work_item_id: &str,
) -> Result<CreationBasisView> {
    let lines = group.lines.iter().map(stock_basis_line_view).collect::<Result<Vec<_>>>()?;
    Ok(CreationBasisView::new(
        work_item_id.to_string(),
        stock_basis_id_for(order, group, work_item_id),
        order.base.id.clone(),
        order.order_no.clone(),
        group.revision.customer_snapshot.customer_name.clone(),
        group.revision.base.id.clone(),
        String::new(),
        format!("现有库存 · {}", group.warehouse_name),
        PurchaseType::Physical.as_str().to_string(),
        FulfillmentResponsibility::Warehouse.as_str().to_string(),
        String::new(),
        "0".to_string(),
    )
    .with_contract_no(group.revision.contract_snapshot.as_ref().map(|snapshot| snapshot.contract_no.clone()))
    .with_sales_owner_name(sales_owner_name)
    .with_stock_source(
        Some(group.balance.base.id.clone()),
        Some(group.balance.warehouse_id.to_string()),
        Some(group.warehouse_name.clone()),
        Some(group.balance.available_quantity.to_string()),
    )
    .with_lines(lines))
}

// 装配采购创建依据视图时，生成单条依据行视图。
fn basis_line_view(
    line: &BasisLine,
    supplier_id: &SupplierAccountId,
    cost: UnitPrice,
    gross: Amount,
) -> Result<CreationBasisLineView> {
    let sales_delivery_deadline = business_date_of(line.coverage.goods_line.fulfillment_due_at)?.to_string();
    Ok(CreationBasisLineView::new(
        stable_line_id(line).to_string(),
        line.coverage.revision_line.base.id.clone(),
        supplier_id.to_string(),
        line.coverage.summary.total_quantity.to_string(),
        line.coverage.summary.covered_quantity.to_string(),
        line.coverage.summary.remaining_quantity.to_string(),
        line.max_create_quantity.to_string(),
        line.max_create_quantity.to_string(),
        cost.to_string(),
        line.tax_rate().to_string(),
        sales_delivery_deadline.clone(),
        sales_delivery_deadline,
        gross.to_string(),
    )
    .with_delivery(
        line.coverage.goods_line.delivery_allocations.clone(),
        line.coverage.goods_line.assigned_delivery_allocations.clone(),
    )
    .with_quantity_scale(line.coverage.quantity_scale)
    .with_sales_line_no(line.coverage.revision_line.line_no)
    .with_product_name(Some(line.coverage.revision_line.item_name_snapshot.clone()))
    .with_specification(line.coverage.revision_line.spec_snapshot.clone())
    .with_unit(line.coverage.revision_line.unit_snapshot.clone()))
}

fn stock_basis_line_view(line: &StockBasisLine) -> Result<CreationBasisLineView> {
    let sales_delivery_deadline = business_date_of(line.coverage.goods_line.fulfillment_due_at)?.to_string();
    Ok(CreationBasisLineView::new(
        line.coverage.revision_line.sales_order_line_id.to_string(),
        line.coverage.revision_line.base.id.clone(),
        String::new(),
        line.coverage.summary.total_quantity.to_string(),
        line.coverage.summary.covered_quantity.to_string(),
        line.coverage.summary.remaining_quantity.to_string(),
        line.max_create_quantity.to_string(),
        line.max_create_quantity.to_string(),
        "0".to_string(),
        "0".to_string(),
        sales_delivery_deadline.clone(),
        sales_delivery_deadline,
        "0".to_string(),
    )
    .with_delivery(
        line.coverage.goods_line.delivery_allocations.clone(),
        line.coverage.goods_line.assigned_delivery_allocations.clone(),
    )
    .with_quantity_scale(line.coverage.quantity_scale)
    .with_sales_line_no(line.coverage.revision_line.line_no)
    .with_product_name(Some(line.coverage.revision_line.item_name_snapshot.clone()))
    .with_specification(line.coverage.revision_line.spec_snapshot.clone())
    .with_unit(line.coverage.revision_line.unit_snapshot.clone()))
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRegionRule, DeliveryRuleSet, DeliveryTerm};
    use erp_core::ids::{
        SalesOrderLineId, SalesOrderRevisionLineId, SkuId, SkuRevisionId, SupplierAccountId,
        SupplierOfferingId,
    };
    use erp_core::region::RegionCode;
    use erp_procurement::entity::facts::{
        AvailabilityFact, AvailabilityStatus, CurrentRevisionFact, FactIdentity, OfferingFact,
        OfferingRevisionFact, ProductKind, SalesCustomerSnapshotFact, SalesGoodsLineFact, SalesLineType,
        SalesOrderBasisFact, SalesRevisionFact, SalesRevisionLineFact, VersionedFactIdentity,
    };
    use erp_procurement::entity::purchase_order::{
        LineSupply, OfferingDeliveryFact, ProcurementCoverageSummary, PurchaseDeliveryAllocation,
        PurchaseInquiryQuoteSource, PurchaseType, SalesProcurementCoverageLine,
    };

    use super::*;

    #[test]
    fn inquiry_delivery_view_omits_general_delivery_template_and_bulk_moq() {
        let policy = DeliveryPolicy::new(
            DeliveryRuleSet {
                default_term: DeliveryTerm::FreightIncluded,
                rules: vec![DeliveryRegionRule {
                    region_code: RegionCode::parse("650000").unwrap(),
                    term: DeliveryTerm::NotDeliverable,
                }],
            },
            DeliveryRuleSet {
                default_term: DeliveryTerm::FreightExtra,
                rules: vec![],
            },
        )
        .unwrap();
        let region = RegionCode::parse("650102").unwrap();
        let coverage = SalesProcurementCoverageLine {
            quantity_scale: Some(0),
            revision_line: SalesRevisionLineFact {
                base: FactIdentity { id: "rev-line-1".into() },
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                line_no: 1,
                line_type: SalesLineType::GoodsService,
                item_name_snapshot: "商品".into(),
                spec_snapshot: None,
                unit_snapshot: Some("件".into()),
            },
            goods_line: SalesGoodsLineFact {
                revision_line_id: SalesOrderRevisionLineId::new("rev-line-1"),
                sku_id: SkuId::new("sku-1"),
                sku_revision_id: SkuRevisionId::new("skur-1"),
                fulfillment_due_at: Instant::from_unix_secs(4_102_444_800),
                quantity: "5".parse().unwrap(),
                base_unit_code: "件".into(),
                delivery_allocations: vec![PurchaseDeliveryAllocation {
                    recipient: "张三".into(),
                    phone: "13800000000".into(),
                    region_code: region.clone(),
                    region_name: "乌鲁木齐".into(),
                    address: "测试路".into(),
                    quantity: "5".parse().unwrap(),
                }],
                assigned_delivery_allocations: vec![],
            },
            product_kind: ProductKind::Physical,
            summary: ProcurementCoverageSummary::new("5".parse().unwrap(), "0".parse().unwrap()).unwrap(),
        };
        let supply = LineSupply {
            offering: OfferingFact {
                base: FactIdentity { id: "off-1".into() },
                version: 1,
                stable: CurrentRevisionFact { current_revision_id: Some("offrev-1".into()) },
                sku_id: SkuId::new("sku-1"),
                supplier_id: SupplierAccountId::new("sup-1"),
            },
            revision: OfferingRevisionFact {
                base: FactIdentity { id: "offrev-1".into() },
                version: 1,
                supplier_offering_id: SupplierOfferingId::new("off-1"),
                valid_from: "2026-01-01".parse().unwrap(),
                valid_to: None,
                bulk_supply_price_gross: Some("10".parse().unwrap()),
                dropship_supply_price_gross: "12".parse().unwrap(),
                input_tax_rate: "0.13".parse().unwrap(),
                bulk_minimum_order_quantity: Some("20".parse().unwrap()),
            },
            availability: AvailabilityFact {
                base: VersionedFactIdentity { id: "avail-1".into(), version: 1 },
                supplier_offering_id: SupplierOfferingId::new("off-1"),
                availability_status: AvailabilityStatus::Available,
                available_quantity: Some("10".parse().unwrap()),
                source_revision_token: None,
            },
            delivery: OfferingDeliveryFact {
                template_name: Some("西北不配送".into()),
                template_revision_no: Some(1),
                policy,
            },
        };
        let quote = PurchaseInquiryQuoteSource {
            inquiry_id: "iq-1".into(),
            requirement_version: 1,
            feedback_round: 1,
            inquiry_line_id: "demand-1".into(),
            quote_id: "q-1".into(),
            quote_revision_id: "qr-1".into(),
            quote_revision_no: 1,
            quote_version: 1,
            unit_cost_gross: "9".parse().unwrap(),
            input_tax_rate: "0.06".parse().unwrap(),
            available_quantity: "5".parse().unwrap(),
            address_limits: vec![],
            expected_delivery_date: "2026-09-01".parse().unwrap(),
            valid_to: None,
        };
        let order = SalesOrderBasisFact {
            is_effective: true,
            base: FactIdentity { id: "so-1".into() },
            order_no: "XS001".into(),
            procurement_guard_version: 1,
        };
        let revision = SalesRevisionFact {
            base: FactIdentity { id: "rev-1".into() },
            customer_snapshot: SalesCustomerSnapshotFact { customer_name: "客户".into() },
            contract_snapshot: None,
        };
        let scope = BasisScope {
            inquiry_quote_revision_id: Some("qr-1".into()),
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            payment_term_code: "NET-30".into(),
            fulfillment_responsibility: FulfillmentResponsibility::SupplierDirect,
            price_basis: SupplyPriceBasis::Dropship,
        };
        let facts = CreationBasisFacts::default();
        let warehouses = vec![WarehouseRegionFact {
            warehouse_id: "wh-1".into(),
            region_code: region,
        }];

        let inquiry_group = BasisGroup {
            revision: revision.clone(),
            scope: scope.clone(),
            business_category: None,
            lines: vec![BasisLine {
                inquiry_quote: Some(quote),
                coverage: coverage.clone(),
                supply: supply.clone(),
                max_create_quantity: "5".parse().unwrap(),
            }],
        };
        let inquiry_view =
            build_basis_view(&order, &inquiry_group, &facts, None, "wi-1", &warehouses).unwrap();
        assert_eq!(inquiry_view.lines[0].delivery.delivery_template_name, None);
        assert!(inquiry_view.lines[0].delivery.delivery_terms.is_empty());
        assert!(inquiry_view.lines[0].delivery.warehouse_delivery_terms.is_empty());
        assert_eq!(inquiry_view.lines[0].delivery.bulk_minimum_order_quantity, None);
        assert_eq!(inquiry_view.lines[0].delivery.supplier_offering_id.as_deref(), Some("off-1"));

        let general_group = BasisGroup {
            revision,
            scope: BasisScope { inquiry_quote_revision_id: None, ..scope },
            business_category: None,
            lines: vec![BasisLine {
                inquiry_quote: None,
                coverage,
                supply,
                max_create_quantity: "5".parse().unwrap(),
            }],
        };
        let general_view =
            build_basis_view(&order, &general_group, &facts, None, "wi-1", &warehouses).unwrap();
        assert_eq!(general_view.lines[0].delivery.delivery_template_name.as_deref(), Some("西北不配送"));
        assert_eq!(general_view.lines[0].delivery.delivery_terms.len(), 1);
        assert_eq!(general_view.lines[0].delivery.delivery_terms[0].term, DeliveryTerm::NotDeliverable);
    }
}
