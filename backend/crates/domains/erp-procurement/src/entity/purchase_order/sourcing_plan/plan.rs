use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use erp_core::ids::WarehouseId;
use erp_core::money::Quantity;
use rust_decimal::Decimal;

use super::super::PurchaseDeliveryAllocation;
use super::super::creation_basis::{BasisGroup, BasisLine, RequestedLine, basis_id_for, stable_line_id};
use super::super::types::FulfillmentResponsibility;
use super::assignment::{SourcingAssignment, SourcingAssignmentSet, SupplySourceType};
use super::stock::{RequestedStockLine, StockAllocationPlan, StockBasisGroup, stock_basis_id_for};
use crate::entity::facts::SalesOrderBasisFact;

/// 已归入一张采购单的选源计划。
#[derive(Debug, Clone)]
pub struct SourcingDraftPlan {
    /// 按表头条件合并的逐行选源依据，与请求行同序。
    pub group: BasisGroup,
    /// 仓库履约采购的目标收货仓。
    pub target_warehouse_id: Option<WarehouseId>,
    /// 本单规范化后的逐行数量。
    pub requested_lines: Vec<RequestedLine>,
}

/// 选源计划领域错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourcingPlanError {
    /// 依据、余额或剩余量在计划形成后发生变化，必须以最新事实重新验证。
    #[error("可分配供给数量已更新，请刷新后重试")]
    StaleFacts,
    /// 仓库履约契约违规。
    #[error("{0}")]
    WarehouseContract(String),
    /// 分配数量不符合单位粒度或单位精度缺失。
    #[error("{0}")]
    QuantityContract(String),
}

/// 把采购与库存选源行按精确依据分组并校验总量不变式的计划值对象。
#[derive(Debug, Clone)]
pub struct SourcingPlan {
    /// 按拆分维度稳定排序的采购草稿计划。
    purchase_plans: Vec<SourcingDraftPlan>,
    /// 按库存余额稳定排序的现有库存分配计划。
    stock_plans: Vec<StockAllocationPlan>,
}

impl SourcingPlan {
    /// 由销售单、当前依据事实与规范化选源行形成选源计划。
    ///
    /// 同一拆分维度合并为一张采购单；同一销售行可拆库存与采购依据，但一次命令的合计不得突破同一份最新剩余量；本方法只基于当前快照校验，
    /// 事务内必须由调用方以最新依据再次验证。
    ///
    /// 返回分组完成且通过命令内总量校验的计划。选源行依据失效、仓库履约契约违规或库存与采购合计超过剩余量时返回领域错误。
    ///
    /// - `order`：已加载的销售稳定单。
    /// - `purchase_groups`：当前任务范围内的精确采购依据。
    /// - `stock_groups`：当前任务范围内的现有库存余额依据。
    /// - `work_item_id`：冻结本依据责任范围的开放任务。
    pub fn plan(
        order: &SalesOrderBasisFact,
        purchase_groups: &[BasisGroup],
        stock_groups: &[StockBasisGroup],
        work_item_id: &str,
        assignments: &SourcingAssignmentSet,
    ) -> std::result::Result<Self, SourcingPlanError> {
        let purchase_plans = plan_sourcing_drafts(order, purchase_groups, work_item_id, assignments)?;
        let stock_plans = plan_stock_allocations(order, stock_groups, work_item_id, assignments)?;

        validate_combined_line_totals(&purchase_plans, &stock_plans)?;
        validate_delivery_plans(&purchase_plans)?;
        Ok(Self { purchase_plans, stock_plans })
    }

    /// 以 guard 推进后重新加载的最新库存余额依据验证计划。
    ///
    /// 必须在 guard 推进且余额重载之后调用；单次快照校验不得替代事务内重验，实际预占仍依赖余额 CAS。
    ///
    /// 全部预占数量未超过最新行剩余量与余额可用量时返回 `Ok(())`。余额失效或逐行、逐余额累计超量时返回
    /// [`SourcingPlanError::StaleFacts`]。
    pub fn validate_against_latest_stock(
        &self,
        latest_groups: &[StockBasisGroup],
    ) -> std::result::Result<(), SourcingPlanError> {
        let mut line_totals = HashMap::new();
        let mut balance_totals = HashMap::new();
        for plan in &self.stock_plans {
            let latest = latest_stock_group(latest_groups, &plan.group.balance.base.id)?;
            for requested in &plan.requested_lines {
                let line =
                    latest.line_for(&requested.sales_order_line_id).ok_or(SourcingPlanError::StaleFacts)?;
                validate_quantity(&line.coverage, requested.quantity)?;

                add_requested_total(
                    &mut line_totals,
                    &requested.sales_order_line_id,
                    requested.quantity,
                    line.coverage.summary.remaining_quantity.to_decimal(),
                );
                add_requested_total(
                    &mut balance_totals,
                    &latest.balance.base.id,
                    requested.quantity,
                    latest.balance.available_quantity.to_decimal(),
                );
            }
        }

        if exceeds_any_cap(&line_totals) || exceeds_any_cap(&balance_totals) {
            return Err(SourcingPlanError::StaleFacts);
        }
        Ok(())
    }

    /// 以 guard 推进后重新加载的最新精确依据验证计划。
    ///
    /// 一条销售行可以拆到多个方案，但一次命令的总量不得突破同一份最新剩余量；同一供应商供给跨销售行或履约责任时仍共享该供给的可用量。
    ///
    /// 全部拆分数量未超过最新销售剩余量且同一供给未被跨方案超量占用时，按采购计划顺序返回重验后的依据。依据失效、
    /// 销售行累计超量或同一供给跨履约责任累计超量时返回[`SourcingPlanError::StaleFacts`]。
    pub fn validate_against_latest_sourcing(
        &self,
        latest_groups: &[BasisGroup],
    ) -> std::result::Result<Vec<BasisGroup>, SourcingPlanError> {
        let mut line_totals = HashMap::new();
        let mut supply_totals = HashMap::new();
        let mut verified_groups = Vec::with_capacity(self.purchase_plans.len());
        for plan in &self.purchase_plans {
            let mut verified = plan.group.clone();
            let mut scope = plan.group.scope.clone();
            for (requested, selected_basis) in plan.requested_lines.iter().zip(&mut verified.lines) {
                scope.inquiry_quote_revision_id =
                    selected_basis.inquiry_quote.as_ref().map(|quote| quote.quote_revision_id.clone());
                let basis = latest_groups
                    .iter()
                    .filter(|group| group.scope == scope)
                    .find_map(|group| {
                        group.lines.iter().find(|line| stable_line_id(line) == requested.sales_order_line_id)
                    })
                    .ok_or(SourcingPlanError::StaleFacts)?;
                validate_quantity(&basis.coverage, requested.quantity)?;

                add_requested_total(
                    &mut line_totals,
                    &requested.sales_order_line_id,
                    requested.quantity,
                    basis.coverage.summary.remaining_quantity.to_decimal(),
                );
                if basis.inquiry_quote.is_none() {
                    add_requested_total(
                        &mut supply_totals,
                        &basis.supply.offering.base.id,
                        requested.quantity,
                        basis
                            .supply
                            .availability
                            .available_quantity
                            .map(Quantity::to_decimal)
                            .unwrap_or(Decimal::MAX),
                    );
                }
                *selected_basis = basis.clone();
            }
            verified_groups.push(verified);
        }

        if exceeds_any_cap(&line_totals) || exceeds_any_cap(&supply_totals) {
            return Err(SourcingPlanError::StaleFacts);
        }
        Ok(verified_groups)
    }

    /// 按固定拆单顺序提供采购草稿计划，使下游逐单写入和分配审计序号使用同一顺序。
    pub fn purchase_plans(&self) -> &[SourcingDraftPlan] {
        &self.purchase_plans
    }

    /// 按库存余额的稳定顺序提供预占计划，供选源编排逐项落实现有库存分配。
    pub fn stock_plans(&self) -> &[StockAllocationPlan] {
        &self.stock_plans
    }
}

// 把采购来源行按表头条件合并。同一张采购单的销售明细须唯一，拆到多个来源的同一明细分入不同采购单。
//
// 同一拆分维度的选源行合并为一张采购单；不同目标仓必须拆分。
//
// 返回按拆分维度稳定排序的草稿计划。销售行不属于当前任务或依据失效时返回 [`SourcingPlanError::StaleFacts`]；仓库履约契约违规时返回
// [`SourcingPlanError::WarehouseContract`]。
//
// `groups` 为当前任务范围内的精确依据。
fn plan_sourcing_drafts(
    order: &SalesOrderBasisFact,
    groups: &[BasisGroup],
    work_item_id: &str,
    assignments: &SourcingAssignmentSet,
) -> std::result::Result<Vec<SourcingDraftPlan>, SourcingPlanError> {
    let mut plans: BTreeMap<String, Vec<SourcingDraftPlan>> = BTreeMap::new();
    for assignment in assignments
        .assignments()
        .iter()
        .filter(|assignment| assignment.source_type == SupplySourceType::Purchase)
    {
        let (group, basis) = find_assignment_basis(order, groups, work_item_id, assignment)?;
        let target_warehouse_id = target_warehouse_for_assignment(group, assignment)?;
        let key = format!(
            "{}|{}",
            group.scope.purchase_order_key(),
            target_warehouse_id.as_ref().map(ToString::to_string).unwrap_or_default()
        );

        let requested = RequestedLine {
            sales_order_line_id: assignment.sales_order_line_id.clone(),
            quantity: assignment.quantity,
            expected_delivery_date: assignment.expected_delivery_date,
            delivery_allocations: assignment.delivery_allocations.clone(),
        };
        let plans_for_header = plans.entry(key).or_default();
        if let Some(plan) = plans_for_header.iter_mut().find(|plan| {
            plan.requested_lines
                .last()
                .is_none_or(|last| last.sales_order_line_id != requested.sales_order_line_id)
        }) {
            if plan.group.scope.inquiry_quote_revision_id != group.scope.inquiry_quote_revision_id {
                plan.group.scope.inquiry_quote_revision_id = None;
            }
            plan.group.lines.push(basis.clone());
            plan.requested_lines.push(requested);
        } else {
            plans_for_header.push(SourcingDraftPlan {
                group: BasisGroup {
                    revision: group.revision.clone(),
                    scope: group.scope.clone(),
                    business_category: group.business_category.clone(),
                    lines: vec![basis.clone()],
                },
                target_warehouse_id,
                requested_lines: vec![requested],
            });
        }
    }
    Ok(plans.into_values().flatten().collect())
}

// 校验采购选源行的目标仓库契约。
//
// 目标仓只在仓库履约下参与依据身份与建单，其他履约不得携带。
//
// 仓库履约返回目标仓库，其他履约返回空。仓库履约缺少目标仓，或非仓库履约携带目标仓时返回[`SourcingPlanError::WarehouseContract`]。
fn target_warehouse_for_assignment(
    group: &BasisGroup,
    assignment: &SourcingAssignment,
) -> std::result::Result<Option<WarehouseId>, SourcingPlanError> {
    match group.scope.fulfillment_responsibility {
        FulfillmentResponsibility::Warehouse => assignment
            .target_warehouse_id
            .as_ref()
            .map(|value| Some(WarehouseId::new(value.clone())))
            .ok_or_else(|| {
                SourcingPlanError::WarehouseContract(
                    crate::error::messages::purchase_order::WAREHOUSE_FULFILLMENT_REQUIRED.to_string(),
                )
            }),
        _ if assignment.target_warehouse_id.is_some() => Err(SourcingPlanError::WarehouseContract(
            crate::error::messages::purchase_order::WAREHOUSE_FULFILLMENT_RECEIVING_DISALLOWED.to_string(),
        )),
        _ => Ok(None),
    }
}

// 把现有库存选源行按库存余额归组。
//
// 同一余额的选源行合并为一次预占；同一依据不得被重复分配。
//
// 返回按余额主键稳定排序的现有库存分配计划。选源行依据失效时返回 [`SourcingPlanError::StaleFacts`]。
//
// - `order`：已加载的销售稳定单。
// - `groups`：当前任务范围内的库存余额依据。
// - `work_item_id`：冻结本依据责任范围的开放任务。
fn plan_stock_allocations(
    order: &SalesOrderBasisFact,
    groups: &[StockBasisGroup],
    work_item_id: &str,
    assignments: &SourcingAssignmentSet,
) -> std::result::Result<Vec<StockAllocationPlan>, SourcingPlanError> {
    let mut plans = BTreeMap::<String, StockAllocationPlan>::new();
    for assignment in assignments
        .assignments()
        .iter()
        .filter(|assignment| assignment.source_type == SupplySourceType::ExistingStock)
    {
        let group = groups
            .iter()
            .find(|group| {
                stock_basis_id_for(order, group, work_item_id) == assignment.basis_id
                    && group.line_for(&assignment.sales_order_line_id).is_some()
            })
            .ok_or(SourcingPlanError::StaleFacts)?;

        let requested = RequestedStockLine {
            sales_order_line_id: assignment.sales_order_line_id.clone(),
            quantity: assignment.quantity,
        };
        plans
            .entry(group.balance.base.id.clone())
            .or_insert_with(|| StockAllocationPlan { group: group.clone(), requested_lines: Vec::new() })
            .requested_lines
            .push(requested);
    }
    Ok(plans.into_values().collect())
}

// 校验同一命令内库存和采购拆分合计不超过当前销售缺口。
//
// 库存与采购按同一份剩余量共享上限；本校验基于计划形成时的快照，事务内必须再次以最新依据验证。
//
// 全部销售行合计未超过当前剩余量时返回 `Ok(())`。计划行依据失效或任一销售行合计超量时返回[`SourcingPlanError::StaleFacts`]。
fn validate_combined_line_totals(
    purchase_plans: &[SourcingDraftPlan],
    stock_plans: &[StockAllocationPlan],
) -> std::result::Result<(), SourcingPlanError> {
    let mut totals = HashMap::new();
    for plan in purchase_plans {
        for requested in &plan.requested_lines {
            let line = plan
                .group
                .lines
                .iter()
                .find(|line| stable_line_id(line) == requested.sales_order_line_id)
                .ok_or(SourcingPlanError::StaleFacts)?;
            validate_quantity(&line.coverage, requested.quantity)?;
            add_requested_total(
                &mut totals,
                &requested.sales_order_line_id,
                requested.quantity,
                line.coverage.summary.remaining_quantity.to_decimal(),
            );
        }
    }

    for plan in stock_plans {
        for requested in &plan.requested_lines {
            let line =
                plan.group.line_for(&requested.sales_order_line_id).ok_or(SourcingPlanError::StaleFacts)?;
            validate_quantity(&line.coverage, requested.quantity)?;
            add_requested_total(
                &mut totals,
                &requested.sales_order_line_id,
                requested.quantity,
                line.coverage.summary.remaining_quantity.to_decimal(),
            );
        }
    }

    if exceeds_any_cap(&totals) {
        return Err(SourcingPlanError::StaleFacts);
    }
    Ok(())
}

/// 同一稳定身份的累计数量与最新上限。
struct QuantityTotal {
    total: Decimal,
    cap: Decimal,
}

// 累加一条请求数量并登记该稳定身份的统一上限。
//
// 同一身份跨方案累计，上限取最后登记值；累计数量与上限始终成对存储。
//
// - `totals`：稳定身份到累计数量与上限的映射。
// - `line_id`：稳定销售行、库存余额或供给身份。
// - `cap`：该行最新剩余量上限。
fn add_requested_total(
    totals: &mut HashMap<String, QuantityTotal>,
    line_id: &str,
    quantity: Quantity,
    cap: Decimal,
) {
    let entry = totals.entry(line_id.to_string()).or_insert(QuantityTotal { total: Decimal::ZERO, cap });
    entry.total += quantity.to_decimal();
    entry.cap = cap;
}

// 查找最新库存余额依据。
//
// 余额依据在 guard 推进后可能被作废释放，必须以最新集合查找。
//
// 命中时返回该余额依据。余额已失效时返回 [`SourcingPlanError::StaleFacts`]。
fn latest_stock_group<'a>(
    groups: &'a [StockBasisGroup],
    balance_id: &str,
) -> std::result::Result<&'a StockBasisGroup, SourcingPlanError> {
    groups.iter().find(|group| group.balance.base.id == balance_id).ok_or(SourcingPlanError::StaleFacts)
}

// 查找一条选源行命中的精确依据。
//
// 不以供应商或 SKU 猜测路线，只接受当前开放任务生成的精确依据。
//
// 返回同时包含该销售行且 ID 与客户端选择一致的依据分组。销售行不存在或依据已失效时返回 [`SourcingPlanError::StaleFacts`]。
//
// `groups` 为当前任务范围内的精确依据。
fn find_assignment_basis<'a>(
    order: &SalesOrderBasisFact,
    groups: &'a [BasisGroup],
    work_item_id: &str,
    assignment: &SourcingAssignment,
) -> std::result::Result<(&'a BasisGroup, &'a BasisLine), SourcingPlanError> {
    groups
        .iter()
        .filter(|group| basis_id_for(order, group, work_item_id, None) == assignment.basis_id)
        .find_map(|group| {
            let line =
                group.lines.iter().find(|line| stable_line_id(line) == assignment.sales_order_line_id)?;
            Some((group, line))
        })
        .ok_or(SourcingPlanError::StaleFacts)
}

// 判断任一累计数量是否超过其对应上限。任一累计数量超过上限时返回 `true`。
//
// `totals` 为稳定身份到累计数量与上限的映射。
fn exceeds_any_cap(totals: &HashMap<String, QuantityTotal>) -> bool {
    totals.values().any(|entry| entry.total > entry.cap)
}

// 返回合法分配数量零值。
//
// 只用于边界比较，不代表缺失业务数量。
//
// 返回六位精度数量零值。
//
// 数量文本 `"0"` 无法解析时 panic；零数量是合法数量，panic 只表示数量类型不变量被破坏。
pub(super) fn zero_quantity() -> Quantity {
    Quantity::from_str("0").expect("零数量合法")
}

// 用当前依据单位精度校验采购与库存分配；缺失或不符统一返回数量合同错误。
fn validate_quantity(
    coverage: &crate::entity::purchase_order::SalesProcurementCoverageLine,
    quantity: Quantity,
) -> std::result::Result<(), SourcingPlanError> {
    crate::entity::purchase_order::ensure_sourcing_quantity(
        quantity,
        coverage.quantity_scale,
        &coverage.goods_line.base_unit_code,
    )
    .map_err(|error| SourcingPlanError::QuantityContract(error.to_string()))
}

// 按销售稳定行累计本批拆单，地址上限只扣一次历史已承担数量。
fn validate_delivery_plans(plans: &[SourcingDraftPlan]) -> Result<(), SourcingPlanError> {
    let mut assigned = HashMap::new();
    for plan in plans {
        for requested in &plan.requested_lines {
            let basis = plan
                .group
                .lines
                .iter()
                .find(|line| stable_line_id(line) == requested.sales_order_line_id)
                .ok_or(SourcingPlanError::StaleFacts)?;
            let goods = &basis.coverage.goods_line;
            let prior = assigned
                .entry(requested.sales_order_line_id.clone())
                .or_insert_with(|| goods.assigned_delivery_allocations.clone());

            PurchaseDeliveryAllocation::validate_source(
                &requested.delivery_allocations,
                &goods.delivery_allocations,
                prior,
                requested.quantity,
                plan.group.scope.fulfillment_responsibility,
                basis.coverage.quantity_scale,
                &goods.base_unit_code,
            )
            .map_err(|error| SourcingPlanError::QuantityContract(error.to_string()))?;
            prior.extend(requested.delivery_allocations.clone());
        }
    }
    Ok(())
}
