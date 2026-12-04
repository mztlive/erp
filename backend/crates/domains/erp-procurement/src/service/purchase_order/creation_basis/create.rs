//! 采购创建依据的请求校验、金额计算和草稿行构造。
use erp_core::common::time::BusinessDate;
use erp_core::ids::{PurchaseOrderSubmissionId, PurchaseOrderSubmissionLineId, SalesOrderId};
use erp_core::money::{Amount, Quantity, UnitPrice, line_amounts};
use erp_core::region::RegionCode;
use id_generator::next_id;

use super::{business_date_of, zero_amount};
use crate::dto::purchase_order::CreatePurchaseOrderFromBasisRequest;
use crate::entity::facts::SalesOrderBasisFact;
use crate::entity::purchase_order::{
    BasisGroup, BasisLine, BasisScope, BulkOrderQuantity, FulfillmentResponsibility,
    PurchaseDeliveryAllocation, PurchaseDeliveryJudgement, PurchaseLineType, PurchaseOrderSubmissionLine,
    PurchaseOrderSubmissionLineData, RequestedLine, SupplyPriceBasis, basis_id_for,
    ensure_bulk_direct_minimum, judge_line_delivery, stable_line_id,
};
use crate::{Error, Result};

/// 已通过事务内最新剩余量校验的采购行。
#[derive(Debug, Clone)]
pub struct SelectedLine {
    /// 当前依据行。
    basis: BasisLine,
    /// 本次采购数量。
    quantity: Quantity,
    /// 采购确认的预计交付日。
    expected_delivery_date: BusinessDate,
    delivery_allocations: Vec<PurchaseDeliveryAllocation>,
}

/// 一组已计算金额的本次采购行。
pub struct ComputedSelection {
    /// 已舍入行金额汇总。
    pub totals: (Amount, Amount, Amount),
    /// 逐行成本与金额。
    pub lines: Vec<ComputedLine>,
}

/// 单条已计算采购行。
pub struct ComputedLine {
    /// 事务内选择行。
    selected: SelectedLine,
    /// 含税成本。
    cost: UnitPrice,
    /// 含税金额。
    gross: Amount,
    /// 不含税金额。
    net: Amount,
    /// 税额。
    tax: Amount,
}

/// 计算选中行金额与表头汇总。
///
/// 表头只汇总逐行舍入后的金额。
///
/// 返回逐行已舍入金额及汇总。选择缺少集采条款的供给时拒绝，不回退另一种采购价。
///
/// `price_basis` 为依据范围的价格依据。
pub fn compute_selected_lines(
    selected_lines: &[SelectedLine],
    price_basis: SupplyPriceBasis,
) -> Result<ComputedSelection> {
    let mut gross_total = zero_amount();
    let mut net_total = zero_amount();
    let mut tax_total = zero_amount();
    let mut lines = Vec::with_capacity(selected_lines.len());
    for selected in selected_lines {
        let cost = selected.basis.unit_cost(price_basis)?;
        let (gross, net, tax) = line_amounts(cost, selected.quantity, selected.basis.tax_rate());
        gross_total = gross_total.checked_add(gross);
        net_total = net_total.checked_add(net);
        tax_total = tax_total.checked_add(tax);
        lines.push(ComputedLine { selected: selected.clone(), cost, gross, net, tax });
    }
    Ok(ComputedSelection { totals: (gross_total, net_total, tax_total), lines })
}

/// 构造单条采购草稿行。
///
/// `quantity` 与 `allocated_quantity` 均等于本次事务内校验数量。
///
/// 返回带稳定销售行和销售当前版本行的采购提交行。实体不变式失败时返回错误。
pub fn build_submission_line(
    submission_id: &PurchaseOrderSubmissionId,
    line_no: u32,
    line: &ComputedLine,
) -> Result<PurchaseOrderSubmissionLine> {
    let basis = &line.selected.basis;
    if basis.supply.offering.sku_id != basis.coverage.goods_line.sku_id {
        return Err(crate::error::messages::purchase_order::sku_procurement_mismatch());
    }
    PurchaseOrderSubmissionLine::new(
        PurchaseOrderSubmissionLineId::new(next_id()),
        PurchaseOrderSubmissionLineData {
            purchase_order_submission_id: submission_id.clone(),
            line_no,
            line_type: PurchaseLineType::ItemService,
            procurement_confirmation_line_id: Some(erp_core::ids::ProcurementConfirmationLineId::new(
                stable_line_id(basis).to_string(),
            )),
            sku_id: Some(basis.coverage.goods_line.sku_id.clone()),
            sku_revision_id: Some(basis.coverage.goods_line.sku_revision_id.clone()),
            supplier_offering_source: Some(basis.offering_source()?),
            delivery_allocations: line.selected.delivery_allocations.clone(),
            product_name_snapshot: Some(basis.coverage.revision_line.item_name_snapshot.clone()),
            specification_snapshot: basis.coverage.revision_line.spec_snapshot.clone(),
            quantity: Some(line.selected.quantity),
            base_unit_code: Some(basis.coverage.goods_line.base_unit_code.clone()),
            unit_cost_gross: Some(line.cost),
            gross_amount: line.gross,
            net_amount: line.net,
            tax_amount: line.tax,
            input_tax_rate: Some(basis.tax_rate()),
            expected_delivery_date: Some(line.selected.expected_delivery_date),
            sales_order_line_id: Some(basis.coverage.revision_line.sales_order_line_id.clone()),
            sales_order_revision_line_id: Some(erp_core::ids::SalesOrderRevisionLineId::new(
                basis.coverage.revision_line.base.id.clone(),
            )),
            sales_order_submission_line_id: None,
            allocated_quantity: Some(line.selected.quantity),
            expense: None,
        },
    )
    .map_err(Into::into)
}

/// 查找客户端选择的精确依据。
///
/// 不接受旧 guard 或旧销售版本生成的依据 ID。
///
/// 返回与当前 guard、当前版本及精确范围完全匹配的依据。依据不存在或已失效时返回统一的剩余数量变化冲突。
///
/// - `order`：销售稳定单。
/// - `groups`：当前可用依据集合。
/// - `work_item_id`：当前开放供给分配任务。
pub fn find_requested_group<'a>(
    order: &SalesOrderBasisFact,
    groups: &'a [BasisGroup],
    basis_id: &str,
    work_item_id: &str,
) -> Result<&'a BasisGroup> {
    groups
        .iter()
        .find(|group| basis_id_for(order, group, work_item_id, None) == basis_id)
        .ok_or_else(procurement_quantity_changed)
}

/// 校验请求表头与依据精确范围一致。
///
/// 客户端不能把一个依据改造成另一拆分范围。
///
/// 一致时返回 `Ok(())`。采购类型或付款条件不一致时返回校验错误。
pub fn ensure_request_scope(req: &CreatePurchaseOrderFromBasisRequest, scope: &BasisScope) -> Result<()> {
    if req.purchase_type != scope.purchase_type {
        return Err(crate::error::basis_purchase_type_mismatch());
    }
    if req.payment_term_code.trim() != scope.payment_term_code {
        return Err(crate::error::basis_payment_term_mismatch());
    }
    Ok(())
}

/// 按事务内最新依据校验逐行本次数量。
///
/// 同时校验 `quantity <= remaining` 与 `quantity <= min(remaining, available)`。
///
/// 返回按请求稳定行排序的已选择采购行。行不属于依据，或数量超过剩余量/可供上限时返回 `ConflictError`。数量精度不合法，或预计交付日晚于销售期限时返回
/// `ValidationError`。履约期限无法转成上海业务日时返回 `Internal`。
pub fn validate_requested_quantities(
    requested: &[RequestedLine],
    group: &BasisGroup,
) -> Result<Vec<SelectedLine>> {
    let mut selected = Vec::with_capacity(requested.len());
    for requested_line in requested {
        let basis = group
            .lines
            .iter()
            .find(|line| stable_line_id(line) == requested_line.sales_order_line_id)
            .ok_or_else(procurement_quantity_changed)?;
        crate::entity::purchase_order::ensure_sourcing_quantity(
            requested_line.quantity,
            basis.coverage.quantity_scale,
            &basis.coverage.goods_line.base_unit_code,
        )?;
        if requested_line.quantity > basis.coverage.summary.remaining_quantity
            || requested_line.quantity > basis.max_create_quantity
        {
            return Err(procurement_quantity_changed());
        }

        let sales_due = business_date_of(basis.coverage.goods_line.fulfillment_due_at)?;
        ensure_expected_delivery_within_sales_due(requested_line.expected_delivery_date, sales_due)?;
        let goods = &basis.coverage.goods_line;
        PurchaseDeliveryAllocation::validate_source(
            &requested_line.delivery_allocations,
            &goods.delivery_allocations,
            &goods.assigned_delivery_allocations,
            requested_line.quantity,
            group.scope.fulfillment_responsibility,
            basis.coverage.quantity_scale,
            &goods.base_unit_code,
        )?;

        selected.push(SelectedLine {
            basis: basis.clone(),
            quantity: requested_line.quantity,
            expected_delivery_date: requested_line.expected_delivery_date,
            delivery_allocations: requested_line.delivery_allocations.clone(),
        });
    }
    Ok(selected)
}

/// 判定本次采购行的配送范围，并校验集采直发起订量。
///
/// 判定使用事务内读取的供给生效配送政策，不信任客户端的推荐结果。
///
/// 返回逐行冻结的配送判定。收货地址或目标仓库不配送、入仓目标仓库未设置地区，或集采直发数量合计不足起订量时返回校验错误。
///
/// `scope` 为依据精确范围。
pub fn judge_selected_delivery(
    selected: &[SelectedLine],
    scope: &BasisScope,
    warehouse_region: Option<&RegionCode>,
) -> Result<Vec<PurchaseDeliveryJudgement>> {
    let mut judgements = Vec::with_capacity(selected.len());
    for line in selected {
        if line.basis.inquiry_quote.is_some() {
            judgements.push(PurchaseDeliveryJudgement {
                sales_order_line_id: line.basis.coverage.revision_line.sales_order_line_id.clone(),
                template_name: None,
                template_revision_no: None,
                freight_extra: false,
            });
            continue;
        }
        let delivery = &line.basis.supply.delivery;
        let freight_extra = judge_line_delivery(
            delivery,
            scope.price_basis,
            scope.fulfillment_responsibility,
            &line.delivery_allocations,
            warehouse_region,
        )
        .map_err(|error| Error::ValidationError(error.to_string()))?;
        judgements.push(PurchaseDeliveryJudgement {
            sales_order_line_id: line.basis.coverage.revision_line.sales_order_line_id.clone(),
            template_name: delivery.template_name.clone(),
            template_revision_no: delivery.template_revision_no,
            freight_extra,
        });
    }

    if scope.fulfillment_responsibility == FulfillmentResponsibility::SupplierDirect
        && scope.price_basis == SupplyPriceBasis::Bulk
    {
        let quantities = selected
            .iter()
            .filter(|line| line.basis.inquiry_quote.is_none())
            .map(|line| {
                Ok(BulkOrderQuantity {
                    offering_id: line.basis.supply.offering.base.id.as_str(),
                    quantity: line.quantity,
                    minimum: line
                        .basis
                        .supply
                        .revision
                        .bulk_minimum_order_quantity
                        .ok_or_else(crate::error::messages::purchase_order::procurement_disallowed)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        ensure_bulk_direct_minimum(&quantities).map_err(|error| Error::ValidationError(error.to_string()))?;
    }
    Ok(judgements)
}

/// 校验采购预计交付日不突破销售对客户的承诺期限。
///
/// 预计交付日不晚于销售承诺期限时返回 `Ok(())`。预计交付日晚于销售承诺期限时返回校验错误。
pub fn ensure_expected_delivery_within_sales_due(
    expected_delivery_date: BusinessDate,
    sales_due: BusinessDate,
) -> Result<()> {
    if expected_delivery_date > sales_due {
        return Err(crate::error::delivery_beyond_sales_due(sales_due));
    }
    Ok(())
}

/// 从依据 ID 提取销售单稳定身份。
///
/// 不兼容旧 `{sales_order_id}:{supplier_id}` 依据 ID。
///
/// 返回销售单 ID。依据 ID 形态非法时返回 `NotFound`。
///
/// `basis_id` 为`{sales_order_id}:{sha256}` 形式的依据 ID。
pub fn parse_basis_sales_order_id(basis_id: &str) -> Result<SalesOrderId> {
    let (sales_order_id, digest) = basis_id
        .trim()
        .split_once(':')
        .ok_or_else(crate::error::messages::purchase_order::procurement_source_not_found)?;
    if sales_order_id.is_empty()
        || digest.len() != 64
        || !digest.bytes().all(|value| value.is_ascii_hexdigit())
    {
        return Err(crate::error::messages::purchase_order::procurement_source_not_found());
    }
    Ok(SalesOrderId::new(sales_order_id.to_string()))
}

/// 将采购剩余量或供给条件变化映射为稳定冲突，供接口以 HTTP 409 提示刷新后重试。
pub fn procurement_quantity_changed() -> Error {
    crate::error::messages::purchase_order::quantity_update_conflict()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::delivery_policy::{DeliveryPolicy, DeliveryRegionRule, DeliveryRuleSet, DeliveryTerm};
    use erp_core::ids::{
        SalesOrderLineId, SalesOrderRevisionLineId, SkuId, SkuRevisionId, SupplierAccountId,
        SupplierOfferingId,
    };
    use erp_core::money::{Quantity, Rate, UnitPrice};
    use erp_core::region::RegionCode;

    use super::*;
    use crate::entity::facts::{
        AvailabilityFact, AvailabilityStatus, CurrentRevisionFact, FactIdentity, OfferingFact,
        OfferingRevisionFact, ProductKind, SalesGoodsLineFact, SalesLineType, SalesRevisionLineFact,
        VersionedFactIdentity,
    };
    use crate::entity::purchase_order::{
        LineSupply, OfferingDeliveryFact, ProcurementCoverageSummary, PurchaseInquiryQuoteSource,
        PurchaseType, SalesProcurementCoverageLine,
    };

    fn test_selected_line(inquiry_quote: Option<PurchaseInquiryQuoteSource>) -> SelectedLine {
        let region = RegionCode::parse("650102").unwrap();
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
                rules: vec![DeliveryRegionRule {
                    region_code: RegionCode::parse("650000").unwrap(),
                    term: DeliveryTerm::NotDeliverable,
                }],
            },
        )
        .unwrap();
        let allocation = PurchaseDeliveryAllocation {
            recipient: "收件人".into(),
            phone: "13800000000".into(),
            region_code: region,
            region_name: "新疆维吾尔自治区乌鲁木齐市天山区".into(),
            address: "测试路 1 号".into(),
            quantity: "2".parse().unwrap(),
        };
        SelectedLine {
            basis: BasisLine {
                inquiry_quote,
                coverage: SalesProcurementCoverageLine {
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
                        quantity: "2".parse().unwrap(),
                        base_unit_code: "件".into(),
                        delivery_allocations: vec![allocation.clone()],
                        assigned_delivery_allocations: vec![],
                    },
                    product_kind: ProductKind::Physical,
                    summary: ProcurementCoverageSummary::new("2".parse().unwrap(), "0".parse().unwrap())
                        .unwrap(),
                },
                supply: LineSupply {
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
                        bulk_supply_price_gross: None,
                        dropship_supply_price_gross: UnitPrice::from_str("10").unwrap(),
                        input_tax_rate: Rate::from_str("0.13").unwrap(),
                        bulk_minimum_order_quantity: None,
                    },
                    availability: AvailabilityFact {
                        base: VersionedFactIdentity { id: "avail-1".into(), version: 1 },
                        supplier_offering_id: SupplierOfferingId::new("off-1"),
                        availability_status: AvailabilityStatus::Available,
                        available_quantity: Some(Quantity::from_str("2").unwrap()),
                        source_revision_token: None,
                    },
                    delivery: OfferingDeliveryFact {
                        template_name: Some("西北不配送".into()),
                        template_revision_no: Some(1),
                        policy,
                    },
                },
                max_create_quantity: "2".parse().unwrap(),
            },
            quantity: "2".parse().unwrap(),
            expected_delivery_date: "2026-09-01".parse().unwrap(),
            delivery_allocations: vec![allocation],
        }
    }

    fn test_quote() -> PurchaseInquiryQuoteSource {
        PurchaseInquiryQuoteSource {
            inquiry_id: "iq-1".into(),
            requirement_version: 1,
            feedback_round: 1,
            inquiry_line_id: "demand-1".into(),
            quote_id: "q-1".into(),
            quote_revision_id: "qr-1".into(),
            quote_revision_no: 1,
            quote_version: 1,
            unit_cost_gross: "8".parse().unwrap(),
            input_tax_rate: "0.06".parse().unwrap(),
            available_quantity: "2".parse().unwrap(),
            address_limits: vec![],
            expected_delivery_date: "2026-09-01".parse().unwrap(),
            valid_to: None,
        }
    }

    #[test]
    fn inquiry_quote_bypasses_general_delivery_template_judgement() {
        let direct_scope = BasisScope {
            inquiry_quote_revision_id: Some("qr-1".into()),
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            payment_term_code: "NET-30".into(),
            fulfillment_responsibility: FulfillmentResponsibility::SupplierDirect,
            price_basis: SupplyPriceBasis::Dropship,
        };
        let judgements =
            judge_selected_delivery(&[test_selected_line(Some(test_quote()))], &direct_scope, None).unwrap();
        assert_eq!(judgements[0].template_name, None);
        assert_eq!(judgements[0].template_revision_no, None);
        assert!(!judgements[0].freight_extra);

        let warehouse_scope = BasisScope {
            fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
            price_basis: SupplyPriceBasis::Bulk,
            ..direct_scope
        };
        let mut wh_line = test_selected_line(Some(test_quote()));
        wh_line.delivery_allocations.clear();
        let judgements = judge_selected_delivery(&[wh_line], &warehouse_scope, None).unwrap();
        assert_eq!(judgements[0].template_name, None);
        assert!(!judgements[0].freight_extra);
    }

    #[test]
    fn general_supply_still_enforces_delivery_template_judgement() {
        let direct_scope = BasisScope {
            inquiry_quote_revision_id: None,
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            payment_term_code: "NET-30".into(),
            fulfillment_responsibility: FulfillmentResponsibility::SupplierDirect,
            price_basis: SupplyPriceBasis::Dropship,
        };
        assert!(judge_selected_delivery(&[test_selected_line(None)], &direct_scope, None).is_err());

        let mut extra_line = test_selected_line(None);
        extra_line.delivery_allocations[0].region_code = RegionCode::parse("310115").unwrap();
        let bulk_scope = BasisScope {
            fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
            price_basis: SupplyPriceBasis::Bulk,
            ..direct_scope
        };
        let shanghai = RegionCode::parse("310115").unwrap();
        let judgements = judge_selected_delivery(&[extra_line], &bulk_scope, Some(&shanghai)).unwrap();
        assert_eq!(judgements[0].template_name.as_deref(), Some("西北不配送"));
        assert!(judgements[0].freight_extra);
    }
}
