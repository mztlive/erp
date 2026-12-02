//! 采购覆盖领域值对象。
//!
//! 当前销售版本商品/服务数量扣除已确认销售退货后作为采购目标；草稿、旧待财务与审批中采购只读取
//! `current_submission_id`，生效、部分执行与已完成采购只读取
//! `current_revision_id` 及其销售分配，并扣除已确认采购退货；现有库存直接分配形成的预占按
//! `reserved + consumed` 计入。历史提交、历史采购版本与作废采购单均不进入覆盖量。
//! 引用历史销售版本的采购按稳定销售行计入当前覆盖；销售减量后覆盖可超过目标，
//! 超出数量单独表达。
//!
//! Repository 只负责批量返回当前销售目标与全部当前覆盖来源的原始持久化事实
//! （[`ProcurementCoverageFacts`]）；本模块负责行关联、指针选择、覆盖累计、
//! 剩余量、超出量与进度派生的纯业务规则，不依赖任何 I/O、时钟或 ID 生成器。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{
    PurchaseOrderRevisionId, PurchaseOrderRevisionLineId, PurchaseOrderSubmissionId, SalesOrderLineId,
};
use erp_core::money::Quantity;
use erp_core::{Error, Result};
use rust_decimal::Decimal;

use super::allocation::PurchaseLineSalesAllocation;
use super::coverage_summary::ProcurementCoverageSummary;
use super::order::{PurchaseOrder, PurchaseOrderStatus};
use super::purchase_revision::PurchaseOrderRevisionLine;
use super::purchase_submission::PurchaseOrderSubmissionLine;
use super::types::PurchaseLineType;
use crate::entity::facts::{
    ExistingStockReservationFact, ProductFact, ProductKind, SalesGoodsLineFact, SalesLineType,
    SalesRevisionFact, SalesRevisionLineFact, SkuFact,
};

/// 当前销售版本单行的采购覆盖信息。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesProcurementCoverageLine {
    /// 基础单位允许的数量小数位；缺失时禁止提交供给数量。
    pub quantity_scale: Option<u8>,
    /// 销售当前版本公共行。
    pub revision_line: SalesRevisionLineFact,
    /// 销售当前版本商品/服务子类型行。
    pub goods_line: SalesGoodsLineFact,
    /// SKU 所属商品的稳定业务类型。
    pub product_kind: ProductKind,
    /// 单行目标、覆盖、剩余与进度。
    pub summary: ProcurementCoverageSummary,
}

/// 当前销售版本的采购覆盖聚合。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesProcurementCoverage {
    /// 销售当前版本头。
    pub revision: SalesRevisionFact,
    /// 当前版本商品/服务行及逐行覆盖。
    pub lines: Vec<SalesProcurementCoverageLine>,
    /// 当前版本全部商品/服务行汇总。
    pub summary: ProcurementCoverageSummary,
}

/// 采购覆盖计算所需的最小持久化事实集合。
///
/// Repository 一次批量返回当前销售目标与全部当前覆盖来源；本结构不承载任何
/// 计算规则，完整性、指针选择与超覆盖校验由 [`build_procurement_coverage`] 负责。
#[derive(Debug, Clone, Default)]
pub struct ProcurementCoverageFacts {
    /// SKU 基础单位的小数位；按稳定单位身份查询，不以单位名称猜测。
    pub quantity_scales: HashMap<String, u8>,
    /// 销售单当前版本文档；指针缺失或版本文档缺失时为空。
    pub revision: Option<SalesRevisionFact>,
    /// 销售当前版本全部公共行（Repository 已按行号升序返回）。
    pub revision_lines: Vec<SalesRevisionLineFact>,
    /// 销售当前版本商品/服务子类型行。
    pub goods_lines: Vec<SalesGoodsLineFact>,
    /// SKU 稳定 ID 到 SKU 事实的映射。
    pub skus: HashMap<String, SkuFact>,
    /// 商品 ID 到商品事实的映射。
    pub products: HashMap<String, ProductFact>,
    /// 未作废且参与覆盖的采购单。
    pub purchase_orders: Vec<PurchaseOrder>,
    /// 草稿类采购单当前提交行（Repository 已按当前提交指针批量读取）。
    pub submission_lines: Vec<PurchaseOrderSubmissionLine>,
    /// 正式采购单当前版本行（Repository 已按当前版本指针批量读取）。
    pub purchase_revision_lines: Vec<PurchaseOrderRevisionLine>,
    /// 正式采购版本行的销售分配。
    pub allocations: Vec<PurchaseLineSalesAllocation>,
    /// 采购行引用的历史销售版本行，键为历史版本行 ID；当前版本行不在其中。
    pub historical_sales_lines: HashMap<String, HistoricalSalesLineFact>,
    /// 维持登记形成的判定基准：采购单 ID 到维持时的销售版本 ID。
    pub maintained_sales_revisions: HashMap<String, String>,
    /// 现有库存直接分配形成的预占（Repository 已排除采购入库预占）。
    pub reservations: Vec<ExistingStockReservationFact>,
    /// 已确认的销售退货，按销售稳定行归集。
    pub sales_returned: HashMap<SalesOrderLineId, Quantity>,
    /// 已确认的采购退货，按正式采购当前版本行归集。
    pub purchase_returned: HashMap<PurchaseOrderRevisionLineId, Quantity>,
}

/// 采购行引用的历史销售版本行（公共行与商品子行已连接）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalSalesLineFact {
    /// 该行所属销售版本。
    pub sales_order_revision_id: String,
    /// 历史版本公共行。
    pub revision_line: SalesRevisionLineFact,
    /// 历史版本商品/服务子行。
    pub goods_line: SalesGoodsLineFact,
}

/// 由采购覆盖事实构造逐行与总体采购覆盖结果。
///
/// 沿采购当前指针计算，稳定关联键为 `sales_order_line_id`；作废采购不参与；现有库存预占只按 `reserved + consumed` 计入一次，
/// 采购入库预占由 Repository过滤；覆盖超过目标时剩余为零并单独计量超出数量，不截断覆盖。
///
/// 返回逐行剩余量与总体汇总；结果只依赖输入事实，重复构造结果完全一致。销售当前版本文档缺失、商品公共行缺少子类型行、SKU/商品/商品类型缺失、草稿类或正式状态缺少当前指针、
/// 正式行缺少唯一销售分配、分配既未绑定销售当前版本行也未绑定同一稳定行的历史版本行，或数量精度非法时返回领域错误。
///
/// `facts` 为 Repository 批量返回的当前销售目标与全部当前覆盖来源。
pub fn build_procurement_coverage(facts: ProcurementCoverageFacts) -> Result<SalesProcurementCoverage> {
    let revision = facts.revision.ok_or_else(|| {
        Error::from(crate::error::messages::purchase_order::SALES_ORDER_CURRENT_REVISION_NOT_FOUND)
    })?;
    let mut targets = join_target_lines(facts.revision_lines, facts.goods_lines)?;
    for (line, goods) in &mut targets {
        goods.assigned_delivery_allocations = facts
            .submission_lines
            .iter()
            .filter(|row| row.sales_order_line_id.as_ref() == Some(&line.sales_order_line_id))
            .flat_map(|row| row.delivery_allocations.clone())
            .chain(
                facts
                    .purchase_revision_lines
                    .iter()
                    .filter(|row| row.sales_order_line_id.as_ref() == Some(&line.sales_order_line_id))
                    .flat_map(|row| row.delivery_allocations.clone()),
            )
            .collect();
    }

    let product_kinds = resolve_product_kinds(&targets, &facts.skus, &facts.products)?;
    let mut covered = HashMap::new();
    accumulate_submission_coverage(&targets, &facts.purchase_orders, &facts.submission_lines, &mut covered)?;
    accumulate_revision_coverage(
        &targets,
        &facts.historical_sales_lines,
        RevisionCoverageSources {
            orders: &facts.purchase_orders,
            purchase_lines: &facts.purchase_revision_lines,
            allocations: &facts.allocations,
            returned: &facts.purchase_returned,
        },
        &mut covered,
    )?;
    accumulate_stock_coverage(&facts.reservations, &mut covered)?;

    build_coverage(revision, targets, covered, product_kinds, facts.quantity_scales, &facts.sales_returned)
}

// 将当前版本公共行与商品子类型行一一连接。
//
// 连接键为当前销售版本行 ID，不按 SKU 猜测。
//
// 返回只包含商品/服务行的稳定有序目标集合。任一商品公共行缺少子类型行时返回一致性错误。
fn join_target_lines(
    lines: Vec<SalesRevisionLineFact>,
    goods: Vec<SalesGoodsLineFact>,
) -> Result<Vec<(SalesRevisionLineFact, SalesGoodsLineFact)>> {
    let mut goods_by_line = goods
        .into_iter()
        .map(|goods_line| (goods_line.revision_line_id.to_string(), goods_line))
        .collect::<HashMap<_, _>>();
    lines
        .into_iter()
        .filter(|line| line.line_type == SalesLineType::GoodsService)
        .map(|line| {
            let goods_line = goods_by_line.remove(&line.base.id).ok_or_else(|| {
                Error::from(crate::error::messages::purchase_order::CURRENT_REVISION_PRODUCT_MISSING)
            })?;
            Ok((line, goods_line))
        })
        .collect()
}

// 解析采购目标行 SKU 对应的商品业务类型。
//
// 采购类型只读取商品稳定主表的 `product_kind`，不得从销售字段或分类名称推导。
//
// 返回以 SKU 稳定 ID 为键的商品业务类型。SKU 或商品缺失时返回一致性错误。
//
// - `targets`：当前版本商品目标行。
// - `skus`：SKU 稳定 ID 到 SKU 事实的映射。
fn resolve_product_kinds(
    targets: &[(SalesRevisionLineFact, SalesGoodsLineFact)],
    skus: &HashMap<String, SkuFact>,
    products: &HashMap<String, ProductFact>,
) -> Result<HashMap<String, ProductKind>> {
    targets
        .iter()
        .map(|(_, goods)| {
            let sku = skus.get(goods.sku_id.as_ref()).ok_or_else(|| {
                Error::from(crate::error::messages::purchase_order::SKU_SALES_ORDER_PRODUCT_NOT_FOUND)
            })?;
            let product_kind =
                products.get(sku.product_id.as_ref()).map(|product| product.product_kind).ok_or_else(
                    || Error::from(crate::error::messages::purchase_order::SKU_SALES_ORDER_NOT_FOUND),
                )?;
            Ok((goods.sku_id.to_string(), product_kind))
        })
        .collect()
}

// 汇总草稿、旧待财务与审批中采购的当前提交行。
//
// 禁止读取同一采购单的历史提交行；已从销售当前版本移除的目标行不参与。
//
// 草稿类状态缺少当前提交指针、提交行缺少销售稳定行或分配数量时返回一致性错误。
//
// - `targets`：当前销售版本商品目标行。
// - `lines`：草稿类采购单当前提交行。
// - `covered`：待累加的稳定销售行覆盖映射。
fn accumulate_submission_coverage(
    targets: &[(SalesRevisionLineFact, SalesGoodsLineFact)],
    orders: &[PurchaseOrder],
    lines: &[PurchaseOrderSubmissionLine],
    covered: &mut HashMap<String, Quantity>,
) -> Result<()> {
    let target_ids = target_stable_ids(targets);
    current_submission_ids(orders)?;
    for line in lines.iter().filter(|line| line.line_type == PurchaseLineType::ItemService) {
        let stable_id = line
            .sales_order_line_id
            .as_ref()
            .ok_or_else(|| Error::from(crate::error::messages::purchase_order::ACCUMULATE_SUBMISSION_COVERAGE_PROCUREMENT_SUBMISSION_MISSING))?
            .to_string();
        if !target_ids.contains_key(&stable_id) {
            continue;
        }
        let quantity = line.allocated_quantity.ok_or_else(|| {
            Error::from(crate::error::messages::purchase_order::PROCUREMENT_SUBMISSION_MISSING)
        })?;
        add_covered(covered, &stable_id, quantity)?;
    }
    Ok(())
}

// 汇总生效、部分执行与已完成采购的当前版本销售分配。
//
// 禁止累计历史采购版本或脱离 allocation 直接使用采购行数量；引用历史销售版本的分配按稳定行计入当前覆盖。
//
// 正式状态缺少当前版本指针、分配与采购行未绑定同一销售版本行、销售版本行与采购行稳定行不符、正式行缺少唯一销售分配时返回一致性错误。
//
// - `targets`：当前销售版本商品目标行。
// - `historical`：采购行引用的历史销售版本行。
// - `sources`：参与覆盖的采购单、正式采购当前版本行及其销售分配。
// - `covered`：待累加的稳定销售行覆盖映射。
fn accumulate_revision_coverage(
    targets: &[(SalesRevisionLineFact, SalesGoodsLineFact)],
    historical: &HashMap<String, HistoricalSalesLineFact>,
    sources: RevisionCoverageSources<'_>,
    covered: &mut HashMap<String, Quantity>,
) -> Result<()> {
    let targets = target_stable_ids(targets);
    current_revision_ids(sources.orders)?;
    let lines =
        sources.purchase_lines.iter().map(|line| (line.base.id.as_str(), line)).collect::<HashMap<_, _>>();
    let expected = lines
        .iter()
        .filter(|(_, line)| line.line_type == PurchaseLineType::ItemService)
        .map(|(id, _)| *id)
        .collect::<HashSet<_>>();

    let mut allocated = HashSet::new();
    for allocation in sources.allocations {
        allocated.insert(allocation.purchase_order_revision_line_id.as_ref());
        let stable_id = allocation_stable_line(&targets, historical, &lines, allocation)?;
        if targets.contains_key(&stable_id) {
            let returned = sources.returned.get(&allocation.purchase_order_revision_line_id).copied();
            add_covered(
                covered,
                &stable_id,
                quantity_after_return(allocation.allocated_quantity, returned)?,
            )?;
        }
    }

    if allocated != expected {
        return Err(Error::from(
            crate::error::messages::purchase_order::PROCUREMENT_CURRENT_REVISION_MISSING,
        ));
    }
    Ok(())
}

/// 正式采购覆盖来源。
struct RevisionCoverageSources<'a> {
    /// 参与覆盖的采购单。
    orders: &'a [PurchaseOrder],
    /// 正式采购单当前版本行。
    purchase_lines: &'a [PurchaseOrderRevisionLine],
    /// 正式采购版本行的销售分配。
    allocations: &'a [PurchaseLineSalesAllocation],
    /// 已确认退货按当前采购版本行归集的数量。
    returned: &'a HashMap<PurchaseOrderRevisionLineId, Quantity>,
}

// 校验一条正式采购分配的销售来源并返回其稳定销售行。
//
// 返回分配所属的稳定销售行；该行已不在当前目标中时不校验来源并由调用方忽略。分配对应采购行缺失、采购行缺少销售行引用、分配与采购行引用不同的销售版本行，
// 或引用行既非当前版本行也非同一稳定行的历史版本行时返回一致性错误。
//
// - `targets`：稳定销售行到当前销售版本行的映射。
// - `historical`：采购行引用的历史销售版本行。
// - `purchase_lines`：当前采购版本行映射。
fn allocation_stable_line(
    targets: &HashMap<String, String>,
    historical: &HashMap<String, HistoricalSalesLineFact>,
    purchase_lines: &HashMap<&str, &PurchaseOrderRevisionLine>,
    allocation: &PurchaseLineSalesAllocation,
) -> Result<String> {
    let purchase_line = purchase_lines
        .get(allocation.purchase_order_revision_line_id.as_ref())
        .ok_or_else(|| Error::from(crate::error::messages::purchase_order::PROCUREMENT_REVISION_MISSING))?;
    let stable_id = purchase_line
        .sales_order_line_id
        .as_ref()
        .ok_or_else(|| {
            Error::from(
                crate::error::messages::purchase_order::PURCHASE_ORDER_PROCUREMENT_CURRENT_REVISION_MISSING,
            )
        })?
        .to_string();
    let recorded = purchase_line
        .sales_order_revision_line_id
        .as_ref()
        .ok_or_else(|| Error::from(crate::error::messages::purchase_order::ALLOCATION_STABLE_LINE_PROCUREMENT_CURRENT_REVISION_MISSING))?;

    let Some(current) = targets.get(&stable_id) else {
        return Ok(stable_id);
    };

    let bound_to_current = current == recorded.as_ref();
    let bound_to_history = historical
        .get(recorded.as_ref())
        .is_some_and(|line| line.revision_line.sales_order_line_id.as_ref() == stable_id);
    if allocation.sales_order_revision_line_id != *recorded || !(bound_to_current || bound_to_history) {
        return Err(Error::from(crate::error::messages::purchase_order::PROCUREMENT_BINDING_NOT_BOUND));
    }
    Ok(stable_id)
}

// 将现有库存直接分配形成的预占计入供给覆盖。
//
// 采购入库形成的预占已经由采购单覆盖量承载，必须排除以免重复累计；现有库存预占按 `reserved + consumed` 计入：仍锁定和已经仓发的数量都已满足供给；
// 释放数量不再覆盖，释放后任务同步会重新出现缺口。
//
// 预占数量精度非法时返回一致性错误。
//
// - `reservations`：现有库存预占（Repository 已排除采购入库预占）。
// - `covered`：待累加的稳定销售行覆盖映射。
fn accumulate_stock_coverage(
    reservations: &[ExistingStockReservationFact],
    covered: &mut HashMap<String, Quantity>,
) -> Result<()> {
    for reservation in reservations {
        add_covered(
            covered,
            reservation.sales_order_line_id.as_ref(),
            reservation_covered_quantity(reservation)?,
        )?;
    }
    Ok(())
}

// 返回一条现有库存预占仍然满足销售供给的数量。
fn reservation_covered_quantity(reservation: &ExistingStockReservationFact) -> Result<Quantity> {
    quantity_of(reservation.reserved_quantity.to_decimal() + reservation.consumed_quantity.to_decimal())
}

// 提取草稿类采购单的当前提交指针。
//
// 其他状态不进入本集合。
//
// 返回草稿、旧待财务与审批中采购的当前提交 ID。草稿类状态缺少当前提交指针时返回一致性错误。
fn current_submission_ids(orders: &[PurchaseOrder]) -> Result<Vec<PurchaseOrderSubmissionId>> {
    orders
        .iter()
        .filter(|order| {
            matches!(
                order.stable.status,
                PurchaseOrderStatus::Draft
                    | PurchaseOrderStatus::Rejected
                    | PurchaseOrderStatus::PendingFinanceReview
                    | PurchaseOrderStatus::InApproval
            )
        })
        .map(|order| {
            order
                .current_submission_id
                .as_ref()
                .map(|id| PurchaseOrderSubmissionId::new(id.clone()))
                .ok_or_else(|| Error::from(crate::error::messages::purchase_order::PROCUREMENT_DRAFT_MISSING))
        })
        .collect()
}

// 提取正式采购单的当前版本指针。
//
// 其他状态不进入本集合。
//
// 返回生效、部分执行与已完成采购的当前版本 ID。正式状态缺少当前版本指针时返回一致性错误。
fn current_revision_ids(orders: &[PurchaseOrder]) -> Result<Vec<PurchaseOrderRevisionId>> {
    orders
        .iter()
        .filter(|order| {
            matches!(
                order.stable.status,
                PurchaseOrderStatus::Effective
                    | PurchaseOrderStatus::PartiallyExecuted
                    | PurchaseOrderStatus::Completed
            )
        })
        .map(|order| {
            order
                .stable
                .current_revision_id
                .as_ref()
                .map(|id| PurchaseOrderRevisionId::new(id.clone()))
                .ok_or_else(|| {
                    Error::from(crate::error::messages::purchase_order::PROCUREMENT_STATUS_MISSING)
                })
        })
        .collect()
}

// 构造稳定销售行到当前销售版本行的映射。
//
// 稳定销售行是跨销售版本关联采购覆盖的唯一键。
//
// 返回稳定销售行 ID 到当前版本行 ID 的映射。
//
// `targets` 为当前销售版本商品目标行。
fn target_stable_ids(targets: &[(SalesRevisionLineFact, SalesGoodsLineFact)]) -> HashMap<String, String> {
    targets.iter().map(|(line, _)| (line.sales_order_line_id.to_string(), line.base.id.clone())).collect()
}

// 向稳定销售行累加覆盖数量。
//
// 使用十进制定点数精确相加，不做舍入。
//
// 数量和超过 [`Quantity`] 精度约束时返回一致性错误。
fn add_covered(
    covered: &mut HashMap<String, Quantity>,
    sales_order_line_id: &str,
    quantity: Quantity,
) -> Result<()> {
    let current = covered.get(sales_order_line_id).copied().unwrap_or_else(zero_quantity);
    let value = Quantity::try_from(current.to_decimal() + quantity.to_decimal()).map_err(|error| {
        tracing::warn!(%error, "采购覆盖数量精度非法");
        Error::from(crate::error::messages::purchase_order::PROCUREMENT_QUANTITY_OUT_OF_RANGE)
    })?;
    covered.insert(sales_order_line_id.to_string(), value);
    Ok(())
}

// 构造逐行与总体采购覆盖结果。
//
// 逐行派生剩余与超出数量；整单汇总逐行累计，一行超出不冲抵另一行缺口。
//
// 返回逐行剩余量与总体汇总。数量精度非法或进度无法构造时返回一致性错误。
//
// - `revision`：销售当前版本头。
// - `targets`：当前版本商品目标行。
// - `covered`：稳定销售行覆盖数量。
fn build_coverage(
    revision: SalesRevisionFact,
    targets: Vec<(SalesRevisionLineFact, SalesGoodsLineFact)>,
    covered: HashMap<String, Quantity>,
    product_kinds: HashMap<String, ProductKind>,
    quantity_scales: HashMap<String, u8>,
    returned: &HashMap<SalesOrderLineId, Quantity>,
) -> Result<SalesProcurementCoverage> {
    let mut lines = Vec::with_capacity(targets.len());
    for (revision_line, goods_line) in targets {
        let product_kind = product_kinds.get(goods_line.sku_id.as_ref()).copied().ok_or_else(|| {
            Error::from(crate::error::messages::purchase_order::SALES_ORDER_PRODUCT_MISSING)
        })?;
        let covered_quantity = covered
            .get(&revision_line.sales_order_line_id.to_string())
            .copied()
            .unwrap_or_else(zero_quantity);
        let returned = returned.get(&revision_line.sales_order_line_id).copied();
        let summary =
            coverage_summary(quantity_after_return(goods_line.quantity, returned)?, covered_quantity)?;
        lines.push(SalesProcurementCoverageLine {
            quantity_scale: quantity_scales.get(goods_line.sku_id.as_ref()).copied(),
            revision_line,
            goods_line,
            product_kind,
            summary,
        });
    }

    let summary =
        ProcurementCoverageSummary::aggregate(lines.iter().map(|line| &line.summary)).map_err(|error| {
            tracing::warn!(%error, "采购数量一致性错误");
            Error::from(crate::error::messages::purchase_order::PROCUREMENT_QUANTITY_UNAVAILABLE)
        })?;
    Ok(SalesProcurementCoverage { revision, lines, summary })
}

// 构造覆盖值对象并统一映射为一致性错误。
//
// 所有查询入口共享同一错误语义。
//
// 返回采购覆盖值对象。目标或覆盖数量为负，或剩余数量、超出数量与进度无法构造时返回领域错误。
fn coverage_summary(total: Quantity, covered: Quantity) -> Result<ProcurementCoverageSummary> {
    ProcurementCoverageSummary::new(total, covered).map_err(|error| {
        tracing::warn!(%error, "采购数量一致性错误");
        Error::from(crate::error::messages::purchase_order::PROCUREMENT_QUANTITY_UNAVAILABLE)
    })
}

// 从十进制构造数量并统一映射错误。
//
// 不做隐式舍入。
//
// 返回符合六位小数约束的数量。有效小数位超过六位时返回一致性错误。
fn quantity_of(value: Decimal) -> Result<Quantity> {
    Quantity::try_from(value).map_err(|error| {
        tracing::warn!(%error, "采购数量精度非法");
        Error::from(crate::error::messages::purchase_order::PROCUREMENT_QUANTITY_SCOPE_OUT_OF_RANGE_PRECISION)
    })
}

pub(super) fn quantity_after_return(gross: Quantity, returned: Option<Quantity>) -> Result<Quantity> {
    match returned {
        Some(returned) => quantity_of((gross.to_decimal() - returned.to_decimal()).max(Decimal::ZERO)),
        None => Ok(gross),
    }
}

// 返回采购数量零值。
//
// 零值只用于缺省覆盖，不代表缺失采购指针。
//
// 返回合法的零数量。
//
// 数量类型拒绝零值时 panic；零数量是合法数量，panic 只表示数量类型不变量被破坏。
fn zero_quantity() -> Quantity {
    Quantity::try_from(Decimal::ZERO).expect("零数量合法")
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{
        ProductId, PurchaseLineSalesAllocationId, PurchaseOrderId, PurchaseOrderRevisionId,
        PurchaseOrderRevisionLineId, PurchaseOrderSubmissionId, PurchaseOrderSubmissionLineId, SalesOrderId,
        SalesOrderLineId, SalesOrderRevisionId, SalesOrderRevisionLineId, SkuId, SupplierAccountId,
        WarehouseId,
    };
    use erp_core::money::{Amount, Quantity, Rate};

    use super::{
        HistoricalSalesLineFact, ProcurementCoverageFacts, add_covered, build_procurement_coverage,
        coverage_summary, current_revision_ids, current_submission_ids, reservation_covered_quantity,
        zero_quantity,
    };
    use crate::entity::facts::{
        CurrentRevisionFact, ExistingStockReservationFact, FactIdentity, ProductFact, ProductKind,
        SalesCustomerSnapshotFact, SalesGoodsLineFact, SalesLineType, SalesRevisionFact,
        SalesRevisionLineFact, SkuFact,
    };
    use crate::entity::purchase_order::allocation::{
        PurchaseLineSalesAllocation, PurchaseLineSalesAllocationData,
    };
    use crate::entity::purchase_order::order::{PurchaseOrder, PurchaseOrderData, PurchaseOrderStatus};
    use crate::entity::purchase_order::purchase_revision::{
        PurchaseOrderRevisionLine, PurchaseOrderRevisionLineData,
    };
    use crate::entity::purchase_order::purchase_submission::{
        PurchaseOrderSubmissionLine, PurchaseOrderSubmissionLineData,
    };
    use crate::entity::purchase_order::{
        FulfillmentResponsibility, ProcurementCoverageSummary, PurchaseLineType, PurchaseType,
    };

    /// 构造指定状态和当前指针的采购单。
    fn purchase_order(
        id: &str,
        status: PurchaseOrderStatus,
        submission_id: Option<&str>,
        revision_id: Option<&str>,
    ) -> PurchaseOrder {
        let mut order = PurchaseOrder::new(
            PurchaseOrderId::new(id),
            PurchaseOrderData {
                business_org_unit_id: "org-procurement".to_string(),
                purchase_no: String::new(),
                sales_order_id: SalesOrderId::new("so-1"),
                sales_order_revision_id: SalesOrderRevisionId::new("sor-1"),
                creation_basis_id: format!("basis-{id}"),
                supplier_id: SupplierAccountId::new("sup-1"),
                purchase_type: PurchaseType::Physical,
                payment_term_code: "NET-30".to_string(),
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                owner_user_id: "buyer-1".to_string(),
                target_warehouse_id: Some(WarehouseId::new("warehouse-1")),
            },
            "buyer-1",
            crate::entity::test_support::payment_term,
        )
        .unwrap();
        order.stable.status = status;
        order.current_submission_id = submission_id.map(str::to_string);
        order.stable.current_revision_id = revision_id.map(str::to_string);
        order
    }

    /// 构造销售当前版本头。
    fn revision(id: &str) -> SalesRevisionFact {
        SalesRevisionFact {
            base: FactIdentity { id: format!("rev-{id}") },
            customer_snapshot: SalesCustomerSnapshotFact { customer_name: "客户".to_string() },
            contract_snapshot: None,
        }
    }

    /// 构造销售当前版本公共行。
    fn revision_line(id: &str, stable_line_id: &str, line_no: u32) -> SalesRevisionLineFact {
        SalesRevisionLineFact {
            base: FactIdentity { id: id.to_string() },
            sales_order_line_id: erp_core::ids::SalesOrderLineId::new(stable_line_id),
            line_no,
            line_type: SalesLineType::GoodsService,
            item_name_snapshot: "商品".to_string(),
            spec_snapshot: Some("规格".to_string()),
            unit_snapshot: Some("件".to_string()),
        }
    }

    /// 构造销售当前版本商品/服务子类型行。
    fn goods_line(revision_line_id: &str, sku_id: &str, quantity: &str) -> SalesGoodsLineFact {
        SalesGoodsLineFact {
            assigned_delivery_allocations: Vec::new(),
            delivery_allocations: Vec::new(),
            revision_line_id: SalesOrderRevisionLineId::new(revision_line_id),
            sku_id: SkuId::new(sku_id),
            sku_revision_id: erp_core::ids::SkuRevisionId::new(format!("skur-{sku_id}")),
            fulfillment_due_at: Instant::from_unix_secs(1_800_000_000),
            quantity: Quantity::from_str(quantity).unwrap(),
            base_unit_code: "件".to_string(),
        }
    }

    /// 构造 SKU 事实。
    fn sku(id: &str) -> SkuFact {
        SkuFact {
            base: FactIdentity { id: id.to_string() },
            product_id: ProductId::new(format!("product-{id}")),
        }
    }

    /// 构造商品事实。
    fn product(id: &str) -> ProductFact {
        ProductFact {
            base: FactIdentity { id: id.to_string() },
            stable: CurrentRevisionFact::default(),
            product_kind: ProductKind::Physical,
        }
    }

    /// 构造草稿类采购提交行。
    fn submission_line(
        id: &str,
        submission_id: &str,
        stable_line_id: Option<&str>,
        quantity: Option<&str>,
    ) -> PurchaseOrderSubmissionLine {
        PurchaseOrderSubmissionLine::new(
            PurchaseOrderSubmissionLineId::new(id),
            PurchaseOrderSubmissionLineData {
                purchase_order_submission_id: PurchaseOrderSubmissionId::new(submission_id),
                line_no: 1,
                line_type: PurchaseLineType::ItemService,
                procurement_confirmation_line_id: Some(erp_core::ids::ProcurementConfirmationLineId::new(
                    "pcl-1",
                )),
                sku_id: Some(SkuId::new("sku-1")),
                sku_revision_id: Some(erp_core::ids::SkuRevisionId::new("skur-1")),
                supplier_offering_source: None,
                delivery_allocations: Vec::new(),
                product_name_snapshot: Some("商品".to_string()),
                specification_snapshot: Some("规格".to_string()),
                quantity: Some(Quantity::from_str("2").unwrap()),
                base_unit_code: Some("件".to_string()),
                unit_cost_gross: Some(erp_core::money::UnitPrice::from_str("5").unwrap()),
                gross_amount: Amount::from_str("10").unwrap(),
                net_amount: Amount::from_str("10").unwrap(),
                tax_amount: Amount::from_str("0").unwrap(),
                input_tax_rate: Some(Rate::from_str("0").unwrap()),
                expected_delivery_date: None,
                sales_order_line_id: stable_line_id.map(SalesOrderLineId::new),
                sales_order_revision_line_id: Some(SalesOrderRevisionLineId::new("sorl-1")),
                sales_order_submission_line_id: None,
                allocated_quantity: quantity.map(|q| Quantity::from_str(q).unwrap()),
                expense: None,
            },
        )
        .unwrap()
    }

    /// 构造正式采购版本行。
    fn purchase_revision_line(
        id: &str,
        revision_id: &str,
        stable_line_id: Option<&str>,
        current_line_id: Option<&str>,
    ) -> PurchaseOrderRevisionLine {
        PurchaseOrderRevisionLine::new(
            PurchaseOrderRevisionLineId::new(id),
            PurchaseOrderRevisionLineData {
                purchase_order_revision_id: PurchaseOrderRevisionId::new(revision_id),
                line_no: 1,
                line_type: PurchaseLineType::ItemService,
                procurement_confirmation_line_id: Some(erp_core::ids::ProcurementConfirmationLineId::new(
                    "pcl-1",
                )),
                sku_id: Some(SkuId::new("sku-1")),
                sku_revision_id: Some(erp_core::ids::SkuRevisionId::new("skur-1")),
                supplier_offering_source: None,
                delivery_allocations: Vec::new(),
                product_name_snapshot: Some("商品".to_string()),
                specification_snapshot: Some("规格".to_string()),
                quantity: Some(Quantity::from_str("2").unwrap()),
                base_unit_code: Some("件".to_string()),
                unit_cost_gross: Some(erp_core::money::UnitPrice::from_str("5").unwrap()),
                gross_amount: Amount::from_str("10").unwrap(),
                net_amount: Amount::from_str("10").unwrap(),
                tax_amount: Amount::from_str("0").unwrap(),
                input_tax_rate: Some(Rate::from_str("0").unwrap()),
                expected_delivery_date: None,
                sales_order_line_id: stable_line_id.map(SalesOrderLineId::new),
                sales_order_revision_line_id: current_line_id.map(SalesOrderRevisionLineId::new),
                allocated_quantity: Some(Quantity::from_str("2").unwrap()),
                expense: None,
            },
        )
        .unwrap()
    }

    /// 构造正式采购分配。
    fn allocation(
        id: &str,
        purchase_line_id: &str,
        current_line_id: &str,
        quantity: &str,
    ) -> PurchaseLineSalesAllocation {
        PurchaseLineSalesAllocation::new(
            PurchaseLineSalesAllocationId::new(id),
            PurchaseLineSalesAllocationData {
                purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new(purchase_line_id),
                sales_order_revision_line_id: SalesOrderRevisionLineId::new(current_line_id),
                allocated_quantity: Quantity::from_str(quantity).unwrap(),
                allocated_cost_gross: Amount::from_str("10").unwrap(),
                allocated_cost_net: Amount::from_str("10").unwrap(),
            },
        )
        .unwrap()
    }

    /// 构造一条现有库存预占。
    fn reservation(
        _id: &str,
        stable_line_id: &str,
        reserved: &str,
        consumed: &str,
    ) -> ExistingStockReservationFact {
        ExistingStockReservationFact {
            sales_order_line_id: SalesOrderLineId::new(stable_line_id),
            reserved_quantity: Quantity::from_str(reserved).unwrap(),
            consumed_quantity: Quantity::from_str(consumed).unwrap(),
        }
    }

    /// 构造覆盖事实：一行目标、一个草稿提交、一个正式版本及现有库存预占。
    fn facts_with_two_coverage_sources() -> ProcurementCoverageFacts {
        ProcurementCoverageFacts {
            quantity_scales: Default::default(),
            revision: Some(revision("1")),
            revision_lines: vec![revision_line("sorl-1", "sol-1", 1)],
            goods_lines: vec![goods_line("sorl-1", "sku-1", "10")],
            skus: std::iter::once(("sku-1".to_string(), sku("sku-1"))).collect(),
            products: std::iter::once(("product-sku-1".to_string(), product("product-sku-1"))).collect(),
            purchase_orders: vec![
                purchase_order("po-draft", PurchaseOrderStatus::Draft, Some("sub-1"), None),
                purchase_order("po-effective", PurchaseOrderStatus::Effective, None, Some("rev-1")),
            ],
            submission_lines: vec![submission_line("subl-1", "sub-1", Some("sol-1"), Some("2"))],
            purchase_revision_lines: vec![purchase_revision_line(
                "porl-1",
                "rev-1",
                Some("sol-1"),
                Some("sorl-1"),
            )],
            allocations: vec![allocation("alloc-1", "porl-1", "sorl-1", "3")],
            historical_sales_lines: Default::default(),
            maintained_sales_revisions: Default::default(),
            reservations: vec![reservation("rsv-1", "sol-1", "1", "1")],
            ..Default::default()
        }
    }

    // 覆盖累加使用稳定销售行键且保持定点精度。
    #[test]
    fn covered_quantities_accumulate_by_stable_line() {
        let mut covered = std::collections::HashMap::new();
        add_covered(&mut covered, "sol-1", Quantity::from_str("1.25").unwrap()).unwrap();
        add_covered(&mut covered, "sol-1", Quantity::from_str("0.75").unwrap()).unwrap();

        assert_eq!(covered["sol-1"], Quantity::from_str("2").unwrap());
        assert_eq!(zero_quantity(), Quantity::from_str("0").unwrap());
    }

    #[test]
    fn net_demand_and_supply_deduct_their_own_confirmed_returns() {
        let mut facts = facts_with_two_coverage_sources();
        facts.sales_returned.insert(SalesOrderLineId::new("sol-1"), "4".parse().unwrap());
        facts.purchase_returned.insert(PurchaseOrderRevisionLineId::new("porl-1"), "2".parse().unwrap());

        let coverage = build_procurement_coverage(facts).unwrap();
        assert_eq!(coverage.lines[0].goods_line.quantity, "10".parse().unwrap());
        assert_eq!(coverage.summary.total_quantity, "6".parse().unwrap());
        assert_eq!(coverage.summary.covered_quantity, "5".parse().unwrap());
        assert_eq!(coverage.summary.remaining_quantity, "1".parse().unwrap());
    }

    // 现有库存覆盖保留已仓发数量，并排除已经释放的剩余部分。
    #[test]
    fn existing_stock_coverage_is_reserved_plus_consumed() {
        let reservation = reservation("rsv-direct-1", "line-1", "6", "4");
        assert_eq!(reservation_covered_quantity(&reservation).unwrap(), Quantity::from_str("10").unwrap());
    }

    // 覆盖超过销售当前版本数量时剩余为零并单独计量超出。
    #[test]
    fn over_coverage_reports_excess() {
        let summary =
            coverage_summary(Quantity::from_str("1").unwrap(), Quantity::from_str("1.000001").unwrap())
                .unwrap();
        assert_eq!(summary.remaining_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(summary.excess_quantity, Quantity::from_str("0.000001").unwrap());
    }

    // 状态分流只提取草稿类当前提交和正式类当前版本指针。
    #[test]
    fn coverage_pointer_selection_uses_current_status_pointer_only() {
        let orders = vec![
            purchase_order("po-draft", PurchaseOrderStatus::Draft, Some("sub-current"), None),
            purchase_order("po-rejected", PurchaseOrderStatus::Rejected, Some("sub-rejected"), None),
            purchase_order(
                "po-finance",
                PurchaseOrderStatus::PendingFinanceReview,
                Some("sub-finance"),
                None,
            ),
            purchase_order("po-approval", PurchaseOrderStatus::InApproval, Some("sub-approval"), None),
            purchase_order(
                "po-effective",
                PurchaseOrderStatus::Effective,
                Some("sub-history"),
                Some("rev-current"),
            ),
            purchase_order("po-partial", PurchaseOrderStatus::PartiallyExecuted, None, Some("rev-partial")),
            purchase_order("po-completed", PurchaseOrderStatus::Completed, None, Some("rev-completed")),
            purchase_order("po-voided", PurchaseOrderStatus::Voided, Some("sub-voided"), Some("rev-voided")),
        ];

        let submission_ids =
            current_submission_ids(&orders).unwrap().into_iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let revision_ids =
            current_revision_ids(&orders).unwrap().into_iter().map(|id| id.to_string()).collect::<Vec<_>>();

        assert_eq!(submission_ids, vec!["sub-current", "sub-rejected", "sub-finance", "sub-approval"]);
        assert_eq!(revision_ids, vec!["rev-current", "rev-partial", "rev-completed"]);
    }

    // 当前销售版本文档缺失时按一致性错误失败。
    #[test]
    fn missing_current_revision_is_consistency_error() {
        let facts = ProcurementCoverageFacts::default();
        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert_eq!(error, "销售单当前版本不存在，无法计算采购剩余量");
    }

    // 草稿类状态缺少当前提交指针时按一致性错误失败。
    #[test]
    fn missing_submission_pointer_is_consistency_error() {
        let mut facts = facts_with_two_coverage_sources();
        facts.purchase_orders = vec![purchase_order("po-draft", PurchaseOrderStatus::Draft, None, None)];
        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert_eq!(error, "采购草稿类状态缺少当前提交指针");
    }

    // 正式状态缺少当前版本指针时按一致性错误失败。
    #[test]
    fn missing_revision_pointer_is_consistency_error() {
        let mut facts = facts_with_two_coverage_sources();
        facts.purchase_orders =
            vec![purchase_order("po-effective", PurchaseOrderStatus::Effective, None, None)];
        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert_eq!(error, "采购正式状态缺少当前版本指针");
    }

    // 零覆盖、部分覆盖与完整覆盖均正确派生剩余量与进度。
    #[test]
    fn coverage_build_handles_zero_partial_and_full() {
        let mut facts = facts_with_two_coverage_sources();
        facts.purchase_orders =
            vec![purchase_order("po-draft", PurchaseOrderStatus::Draft, Some("sub-1"), None)];
        facts.submission_lines = vec![submission_line("subl-1", "sub-1", Some("sol-1"), Some("2"))];
        facts.purchase_revision_lines.clear();
        facts.allocations.clear();
        facts.reservations.clear();

        let coverage = build_procurement_coverage(facts).unwrap();
        assert_eq!(coverage.lines.len(), 1);
        assert_eq!(coverage.lines[0].summary.total_quantity, Quantity::from_str("10").unwrap());
        assert_eq!(coverage.lines[0].summary.covered_quantity, Quantity::from_str("2").unwrap());
        assert_eq!(coverage.lines[0].summary.remaining_quantity, Quantity::from_str("8").unwrap());
        assert_eq!(coverage.summary.covered_quantity, Quantity::from_str("2").unwrap());

        let mut full = facts_with_two_coverage_sources();
        full.submission_lines = vec![submission_line("subl-1", "sub-1", Some("sol-1"), Some("10"))];
        full.purchase_revision_lines.clear();
        full.allocations.clear();
        full.reservations.clear();
        let full = build_procurement_coverage(full).unwrap();
        assert_eq!(full.lines[0].summary.remaining_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(full.lines[0].summary.progress, Rate::from_str("1").unwrap());

        let mut zero = facts_with_two_coverage_sources();
        zero.submission_lines.clear();
        zero.purchase_revision_lines.clear();
        zero.allocations.clear();
        zero.reservations.clear();
        let zero = build_procurement_coverage(zero).unwrap();
        assert_eq!(zero.lines[0].summary.covered_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(zero.lines[0].summary.progress, Rate::from_str("0").unwrap());
    }

    // 已驳回采购仍按独立编辑副本持有来源数量。
    #[test]
    fn rejected_order_preserves_draft_source_coverage() {
        let mut facts = facts_with_two_coverage_sources();
        facts.purchase_orders =
            vec![purchase_order("po-rejected", PurchaseOrderStatus::Rejected, Some("sub-current"), None)];
        facts.submission_lines =
            vec![submission_line("subl-current", "sub-current", Some("sol-1"), Some("2"))];
        facts.purchase_revision_lines.clear();
        facts.allocations.clear();
        facts.reservations.clear();

        let coverage = build_procurement_coverage(facts).unwrap();
        assert_eq!(coverage.summary.covered_quantity, Quantity::from_str("2").unwrap());
        assert_eq!(coverage.lines[0].summary.remaining_quantity, Quantity::from_str("8").unwrap());
    }

    // 销售减量后覆盖超过目标：保留全部覆盖、剩余为零并计量超出。
    #[test]
    fn coverage_build_reports_excess_after_sales_reduction() {
        let mut facts = facts_with_two_coverage_sources();
        facts.submission_lines = vec![submission_line("subl-1", "sub-1", Some("sol-1"), Some("11"))];
        facts.purchase_revision_lines.clear();
        facts.allocations.clear();
        facts.reservations.clear();

        let coverage = build_procurement_coverage(facts).unwrap();
        assert_eq!(coverage.lines[0].summary.covered_quantity, Quantity::from_str("11").unwrap());
        assert_eq!(coverage.lines[0].summary.remaining_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(coverage.summary.excess_quantity, Quantity::from_str("1").unwrap());
    }

    // 引用历史销售版本的正式分配按稳定行计入当前覆盖。
    #[test]
    fn historical_source_allocation_counts_by_stable_line() {
        let mut facts = facts_with_two_coverage_sources();
        facts.purchase_revision_lines =
            vec![purchase_revision_line("porl-1", "rev-1", Some("sol-1"), Some("sorl-old"))];
        facts.allocations = vec![allocation("alloc-1", "porl-1", "sorl-old", "3")];
        facts.historical_sales_lines = std::iter::once((
            "sorl-old".to_string(),
            HistoricalSalesLineFact {
                sales_order_revision_id: "sor-1".to_string(),
                revision_line: revision_line("sorl-old", "sol-1", 1),
                goods_line: goods_line("sorl-old", "sku-1", "12"),
            },
        ))
        .collect();

        let coverage = build_procurement_coverage(facts).unwrap();
        assert_eq!(coverage.lines[0].summary.covered_quantity, Quantity::from_str("7").unwrap());
    }

    // 历史版本行属于其他稳定行时拒绝，不得借用历史行跨行计入。
    #[test]
    fn historical_line_of_another_stable_line_is_rejected() {
        let mut facts = facts_with_two_coverage_sources();
        facts.purchase_revision_lines =
            vec![purchase_revision_line("porl-1", "rev-1", Some("sol-1"), Some("sorl-old"))];
        facts.allocations = vec![allocation("alloc-1", "porl-1", "sorl-old", "3")];
        facts.historical_sales_lines = std::iter::once((
            "sorl-old".to_string(),
            HistoricalSalesLineFact {
                sales_order_revision_id: "sor-1".to_string(),
                revision_line: revision_line("sorl-old", "sol-other", 1),
                goods_line: goods_line("sorl-old", "sku-1", "12"),
            },
        ))
        .collect();

        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert_eq!(error, "采购正式分配未绑定来源销售版本行");
    }

    // 已从销售当前版本移除的稳定行：提交行与分配不再累计且不报错。
    #[test]
    fn removed_sales_line_is_ignored() {
        let mut facts = facts_with_two_coverage_sources();
        facts.submission_lines = vec![submission_line("subl-1", "sub-1", Some("sol-removed"), Some("2"))];
        facts.purchase_revision_lines =
            vec![purchase_revision_line("porl-1", "rev-1", Some("sol-removed"), Some("sorl-other"))];
        facts.allocations = vec![allocation("alloc-1", "porl-1", "sorl-other", "3")];
        facts.reservations.clear();

        let coverage = build_procurement_coverage(facts).unwrap();
        assert_eq!(coverage.lines.len(), 1);
        assert_eq!(coverage.lines[0].summary.covered_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(coverage.summary.remaining_quantity, Quantity::from_str("10").unwrap());
    }

    // 正式分配绑定到错误的销售当前版本行时按一致性错误失败。
    #[test]
    fn wrong_version_allocation_is_rejected() {
        let mut facts = facts_with_two_coverage_sources();
        facts.allocations = vec![allocation("alloc-1", "porl-1", "sorl-stale", "3")];
        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert_eq!(error, "采购正式分配未绑定来源销售版本行");
    }

    // 正式商品行缺少唯一销售分配时按一致性错误失败。
    #[test]
    fn missing_unique_allocation_is_rejected() {
        let mut facts = facts_with_two_coverage_sources();
        facts.allocations.clear();
        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert_eq!(error, "采购当前版本商品行缺少唯一销售分配");
    }

    // 现有库存预占按 reserved + consumed 计入且与采购覆盖互不重复累计。
    #[test]
    fn stock_coverage_counts_reserved_plus_consumed_once() {
        let facts = facts_with_two_coverage_sources();
        let coverage = build_procurement_coverage(facts).unwrap();
        // 提交行 2 + 正式分配 3 + 现有库存预占 2 = 7。
        assert_eq!(coverage.lines[0].summary.covered_quantity, Quantity::from_str("7").unwrap());
        assert_eq!(coverage.lines[0].summary.remaining_quantity, Quantity::from_str("3").unwrap());
    }

    // 相同事实重复构造产生完全一致的结果（确定性）。
    #[test]
    fn coverage_build_is_deterministic() {
        let first = build_procurement_coverage(facts_with_two_coverage_sources()).unwrap();
        let second = build_procurement_coverage(facts_with_two_coverage_sources()).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.lines[0].summary.remaining_quantity, Quantity::from_str("3").unwrap());
    }

    // 商品类型缺失时按一致性错误失败。
    #[test]
    fn missing_product_kind_is_rejected() {
        let mut facts = facts_with_two_coverage_sources();
        facts.products.clear();
        let error = build_procurement_coverage(facts).unwrap_err().to_string();
        assert!(error.contains("商品 SKU 所属商品不存在"));
    }

    // 测试构造确保当前版本目标模型以稳定行和版本行双重定位。
    #[test]
    fn target_line_model_keeps_stable_and_revision_identity() {
        let revision_line = revision_line("sorl-1", "sol-1", 1);
        let goods = goods_line("sorl-1", "sku-1", "2");
        let summary =
            ProcurementCoverageSummary::new(goods.quantity, Quantity::from_str("1").unwrap()).unwrap();
        assert_eq!(revision_line.sales_order_line_id.to_string(), "sol-1");
        assert_eq!(summary.remaining_quantity, Quantity::from_str("1").unwrap());
    }
}
