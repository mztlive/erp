//! 成本财务服务（页面：W16 实际经营盈亏）。
//!
//! 成本事实查询、金额守恒与分配构建由本模块承担。根流程先校验销售来源，
//! 再将同一个 Executor 传入成本事实和分配写入；本模块不得另开事务或写审计。

pub mod fulfillment_actual;
pub mod purchase_initial;

use std::collections::HashSet;

use erp_core::ids::{CostAllocationId, CostEntryId, SalesOrderId};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;
use validator::Validate;

use self::dto::SortDir;
pub use self::dto::{
    CostAllocationListParams, CostAllocationView, CostEntryListParams, CostEntryView, CreateCostEntryRequest,
    PageView,
};
use crate::dto::cost as dto;
use crate::entity::cost::{
    CostAllocation, CostAllocationData, CostAllocationLineInput, CostAllocationSet, CostEntry, CostEntryData,
    CostScope,
};
use crate::repository::CostExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 成本事实列表筛选条件类型（经 `CostExt` 关联类型跨 crate 可达）。
type CostEntryFilter = <mongodb::Database as CostExt>::CostEntryFilter;
/// 成本事实列表持久化投影类型。
type CostEntryRow = <mongodb::Database as CostExt>::CostEntryRow;

/// 成本服务。
///
/// 提供成本事实与成本分配的查询与手工入账编排。
pub struct CostService {
    db: Database,
}

impl CostService {
    /// 在组装成本入账和分摊用例时绑定本域数据库句柄，实际查询或写入由各用例方法执行。
    ///
    /// 输入约定：
    /// - `db`：数据库实例
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 在已授权命令的原快照中装配成本事实与全部分配行。
    /// 返回原事务可见的登记结果，不追加成本详情功能资格。
    /// 缺少活动快照证明、成本事实缺失或任一事实读取失败时拒绝。
    ///
    /// 输入约定：
    /// - `id`：原命令创建的成本事实身份。
    /// - `executor`：已完成命令授权和写入的活动快照事务执行器。
    pub async fn cost_entry_detail_with_executor(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<CostEntryView> {
        if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
            return Err(Error::ValidationError(crate::error::messages::cost::READ_HANDLE_UNREADABLE.into()));
        }

        let entry = self.db.cost_entries().find_by_id(id, executor).await?.ok_or_else(|| {
            Error::NotFound(
                crate::error::messages::cost::COST_ENTRY_DETAIL_WITH_EXECUTOR_NOT_FOUND.to_string(),
            )
        })?;
        let allocations = self
            .db
            .cost_allocations()
            .find_allocations_by_entries(&[entry.base.id.clone().into()], executor)
            .await?
            .into_iter()
            .map(cost_allocation_entity_view)
            .collect();

        Ok(CostEntryView {
            id: entry.base.id,
            cost_type: entry.cost_type,
            cost_stage: entry.cost_stage,
            cost_scope: entry.cost_scope,
            cost_basis: entry.cost_basis,
            supplier_id: entry.supplier_id.map(|id| id.to_string()),
            gross_amount: entry.gross_amount,
            net_amount: entry.net_amount,
            tax_amount: entry.tax_amount,
            tax_inclusion: entry.tax_inclusion,
            input_tax_rate: entry.input_tax_rate,
            occurred_at: entry.occurred_at,
            source_fact_type: entry.source_fact_type,
            source_document_id: entry.source_document_id,
            source_line_id: entry.source_line_id,
            source_version: entry.source_version,
            created_at: entry.base.created_at,
            allocations,
        })
    }
}

/// 校验并形成成本事实列表仓储筛选条件。
/// 返回白名单排序且分页已归一化的仓储筛选条件。
/// 失败条件：分页参数或排序字段非法时返回验证错误。
///
/// 输入约定：
/// - `params`：HTTP 契约复用的列表查询参数
pub fn cost_entry_filter(params: &CostEntryListParams) -> Result<CostEntryFilter> {
    params.validate()?;
    let query = params.normalized()?;
    Ok(CostEntryFilter {
        cost_type: query.cost_type,
        cost_stage: query.cost_stage,
        cost_scope: query.cost_scope,
        supplier_id: query.supplier_id,
        source_document_id: query.source_document_id,
        page: query.paging.page,
        page_size: query.paging.page_size,
        sort_by: Some(query.paging.sort_by.to_string()),
        sort_ascending: matches!(query.paging.sort_dir, SortDir::Asc),
    })
}

/// 将成本事实投影与已批量加载的分配事实装配为列表视图。
///
/// 金额字段均直接复制持久化金额（`erp_core::money::Amount`）；分配缺失时保持
/// 既有空列表语义。
/// 返回完整成本事实列表视图。
///
/// 输入约定：
/// - `row`：当前页成本事实持久化投影
/// - `allocations`：属于该成本事实的持久化分配事实
pub fn cost_entry_row_view(row: CostEntryRow, allocations: Vec<CostAllocation>) -> CostEntryView {
    CostEntryView {
        id: row.id,
        cost_type: row.cost_type,
        cost_stage: row.cost_stage,
        cost_scope: row.cost_scope,
        cost_basis: row.cost_basis,
        supplier_id: row.supplier_id,
        gross_amount: row.gross_amount,
        net_amount: row.net_amount,
        tax_amount: row.tax_amount,
        tax_inclusion: row.tax_inclusion,
        input_tax_rate: row.input_tax_rate,
        occurred_at: row.occurred_at,
        source_fact_type: row.source_fact_type,
        source_document_id: row.source_document_id,
        source_line_id: row.source_line_id,
        source_version: row.source_version,
        created_at: row.created_at,
        allocations: allocations.into_iter().map(cost_allocation_entity_view).collect(),
    }
}

// 将持久化成本分配事实无损映射为服务响应视图。
//
// 金额字段直接复制原始金额（`erp_core::money::Amount`），不得在读取路径归一化、
// 重算或改变小数位。
// 返回字段一一对应的成本分配响应视图。
//
// 输入约定：
// - `allocation`：仓储读取的成本分配事实
fn cost_allocation_entity_view(allocation: CostAllocation) -> CostAllocationView {
    CostAllocationView {
        id: allocation.base.id,
        cost_entry_id: allocation.cost_entry_id.to_string(),
        sales_order_id: allocation.sales_order_id.map(|id| id.to_string()),
        sales_order_line_id: allocation.sales_order_line_id.map(|id| id.to_string()),
        allocated_gross_amount: allocation.allocated_gross_amount,
        allocated_net_amount: allocation.allocated_net_amount,
        rounding_residual_flag: allocation.rounding_residual_flag,
    }
}

/// 去重销售单 ID（保持首次出现顺序）。
///
/// 批量存在性读取前先去重，保证同一销售订单只查询一次。
/// 返回去重后的销售单 ID，顺序与首次出现一致。
///
/// 输入约定：
/// - `ids`：分配行销售单 ID 列表，可能包含重复
pub fn dedupe_order_ids(ids: &[SalesOrderId]) -> Vec<SalesOrderId> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.iter().filter(|&id| seen.insert(id)).cloned().collect()
}

/// 按输入顺序返回第一个缺失的销售单 ID。
/// 结果：全部存在时返回 `None`；否则返回输入顺序中第一个缺失的 ID。
///
/// 输入约定：
/// - `requested`：去重后的请求销售单 ID（保持输入顺序）
/// - `existing`：仓储批量返回的已存在销售单 ID
pub fn missing_order_id(requested: &[SalesOrderId], existing: &[SalesOrderId]) -> Option<SalesOrderId> {
    let existing = existing.iter().collect::<HashSet<_>>();
    for id in requested {
        if !existing.contains(id) {
            return Some(id.clone());
        }
    }
    None
}

/// 财务成本准备结果；构建完成后才能开始包含审计的根事务。
pub struct PreparedCostEntry {
    /// 已校验的成本事实。
    pub entry: CostEntry,
    /// 已校验的成本分配行，保持输入顺序。
    pub allocations: Vec<CostAllocation>,
}
/// 校验请求和已停用的商城范围；必须在外域存在性查询之前调用。
/// 结果：校验通过时无返回值。
/// 失败条件：请求字段校验失败时返回 `ValidationError`；`cost_scope` 为 `MallConsumption` 时返回 `BusinessLogicError`。
///
/// 输入约定：
/// - `req`：待创建的成本事实请求。
pub fn validate_create_cost_entry(req: &CreateCostEntryRequest) -> Result<()> {
    req.validate()?;
    // 商城已移除：拒绝商城消费范围的新增写入口；历史数据仅可读。
    if req.cost_scope == CostScope::MallConsumption {
        return Err(Error::BusinessLogicError(crate::error::messages::cost::SCOPE_BLOCKED.to_string()));
    }
    Ok(())
}
/// 在销售存在事实确认后构建金额守恒的成本事实与分配，不开始事务。
/// 返回尚未持久化的成本事实与分配。
/// 失败条件：分配金额不守恒或成本实体构造失败时返回对应错误。
///
/// 输入约定：
/// - `req`：已通过前置校验的创建请求。
pub fn prepare_cost_entry(mut req: CreateCostEntryRequest) -> Result<PreparedCostEntry> {
    // 金额守恒与尾差归属由计划 VO 一次性验证与解析，失败不产生部分计划；
    // Service 只注入已确认的销售事实并编排事务。
    let plan = CostAllocationSet::new(
        req.gross_amount,
        req.net_amount,
        std::mem::take(&mut req.allocations)
            .into_iter()
            .map(|line| CostAllocationLineInput {
                sales_order_id: line.sales_order_id,
                sales_order_line_id: line.sales_order_line_id,
                allocated_gross_amount: line.allocated_gross_amount,
                allocated_net_amount: line.allocated_net_amount,
                rounding_residual_flag: line.rounding_residual_flag,
            })
            .collect(),
    )?;

    let entry_id = CostEntryId::new(next_id());
    let entry = CostEntry::new(entry_id.clone(), entry_data(req))?;
    let mut allocations = Vec::with_capacity(plan.lines().len());
    for line in plan.into_lines() {
        allocations.push(CostAllocation::new(
            CostAllocationId::new(next_id()),
            CostAllocationData {
                cost_entry_id: entry_id.clone(),
                sales_order_id: Some(line.sales_order_id),
                sales_order_line_id: line.sales_order_line_id,
                allocated_gross_amount: line.allocated_gross_amount,
                allocated_net_amount: line.allocated_net_amount,
                rounding_residual_flag: line.rounding_residual_flag,
            },
        )?);
    }
    Ok(PreparedCostEntry { entry, allocations })
}
// 分配行已由成本计划消费后，从剩余登记字段装配待写入的成本事实数据。
fn entry_data(req: CreateCostEntryRequest) -> CostEntryData {
    CostEntryData {
        cost_type: req.cost_type,
        cost_stage: req.cost_stage,
        cost_scope: req.cost_scope,
        cost_basis: req.cost_basis,
        supplier_id: req.supplier_id,
        gross_amount: req.gross_amount,
        net_amount: req.net_amount,
        tax_amount: req.tax_amount,
        tax_inclusion: req.tax_inclusion,
        input_tax_rate: req.input_tax_rate,
        occurred_at: req.occurred_at,
        source_fact_type: req.source_fact_type,
        source_document_id: req.source_document_id,
        source_line_id: req.source_line_id,
        source_version: req.source_version,
        adjusts_cost_entry_id: None,
        evidence_attachment_id: req.evidence_attachment_id,
        description: req.description,
    }
}

/// 用调用方的 Executor 原子写入成本与分配；审计由组合层随后执行。
/// 结果：写入成功时无返回值。
/// 失败条件：仓储写入失败时返回对应错误。
///
/// 输入约定：
/// - `db`：财务领域数据库。
/// - `prepared`：已构建的成本事实与分配。
/// - `executor`：调用方事务执行器；本函数不另开事务。
pub async fn persist_cost_entry(
    db: &Database,
    prepared: PreparedCostEntry,
    executor: &mut dyn Executor,
) -> Result<()> {
    db.cost().create_cost_entry_with_allocations(&prepared.entry, prepared.allocations, executor).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{CostAllocationId, CostEntryId, SalesOrderId};
    use erp_core::money::Amount;
    use mongodb::Client;
    use persistence_core::{Executor, NoTransaction, ReadExecutor};
    use serde_json::json;

    use super::{
        CostAllocation, CostAllocationData, CostEntryRow, CostService, cost_allocation_entity_view,
        cost_entry_row_view,
    };
    use crate::Error;

    #[tokio::test]
    async fn command_result_rejects_non_snapshot_executors_before_reading_cost_facts() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("cost-command-result-unit");
        let service = CostService::new(db);
        for mut executor in [
            Box::new(NoTransaction) as Box<dyn Executor>,
            Box::new(ReadExecutor::default()) as Box<dyn Executor>,
        ] {
            let result = service.cost_entry_detail_with_executor("entry-1", executor.as_mut()).await;
            assert!(matches!(
                result,
                Err(Error::ValidationError(message)) if message == "当前无法读取一致的成本处理结果，请刷新后重试"
            ));
        }
    }

    #[test]
    fn entry_view_copies_zero_amount_scale_and_keeps_missing_allocations_empty() {
        let row: CostEntryRow = serde_json::from_value(json!({
            "id": "entry-1",
            "cost_type": "other",
            "cost_stage": "actual",
            "cost_scope": "non_voucher_fulfillment",
            "cost_basis": null,
            "supplier_id": null,
            "gross_amount": "0.00",
            "net_amount": "0.00",
            "tax_amount": "0.00",
            "tax_inclusion": true,
            "input_tax_rate": "0.000000",
            "occurred_at": 1_700_000_000,
            "source_fact_type": "manual",
            "source_document_id": "document-1",
            "source_line_id": "line-1",
            "source_version": "1",
            "version": 1,
            "created_at": 1_700_000_000,
        }))
        .unwrap();

        let view = cost_entry_row_view(row, Vec::new());
        assert_eq!(view.gross_amount.to_string(), "0.00");
        assert_eq!(view.net_amount.to_string(), "0.00");
        assert_eq!(view.tax_amount.to_string(), "0.00");
        assert!(view.allocations.is_empty());
    }

    #[test]
    fn allocation_view_copies_persisted_amount_scale_without_recalculation() {
        let allocation = CostAllocation::new(
            CostAllocationId::new("allocation-1"),
            CostAllocationData {
                cost_entry_id: CostEntryId::new("entry-1"),
                sales_order_id: Some(SalesOrderId::new("sales-order-1")),
                sales_order_line_id: None,
                allocated_gross_amount: Amount::from_str("1.00").unwrap(),
                allocated_net_amount: Amount::from_str("0.10").unwrap(),
                rounding_residual_flag: true,
            },
        )
        .unwrap();

        let view = cost_allocation_entity_view(allocation);
        assert_eq!(view.allocated_gross_amount.to_string(), "1.00");
        assert_eq!(view.allocated_net_amount.to_string(), "0.10");
    }

    #[test]
    fn dedupe_order_ids_keeps_first_occurrence_order() {
        let ids = vec![
            SalesOrderId::new("so-1"),
            SalesOrderId::new("so-2"),
            SalesOrderId::new("so-1"),
            SalesOrderId::new("so-3"),
        ];
        let unique = super::dedupe_order_ids(&ids);
        let strings = unique.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(strings, vec!["so-1", "so-2", "so-3"]);
    }

    #[test]
    fn missing_order_id_returns_none_when_all_exist() {
        let requested = vec![SalesOrderId::new("so-1"), SalesOrderId::new("so-2")];
        let existing = vec![SalesOrderId::new("so-2"), SalesOrderId::new("so-1")];
        assert!(super::missing_order_id(&requested, &existing).is_none());
    }

    #[test]
    fn missing_order_id_reports_first_missing_in_input_order() {
        let requested = vec![SalesOrderId::new("so-1"), SalesOrderId::new("so-2")];
        let existing = vec![SalesOrderId::new("so-1")];
        assert_eq!(super::missing_order_id(&requested, &existing).unwrap(), SalesOrderId::new("so-2"));

        let empty_existing = Vec::<SalesOrderId>::new();
        assert_eq!(super::missing_order_id(&requested, &empty_existing).unwrap(), SalesOrderId::new("so-1"));
    }

    #[test]
    fn missing_order_id_empty_request_is_none() {
        assert!(super::missing_order_id(&[], &[SalesOrderId::new("so-1")]).is_none());
    }
}

pub mod supplier_settlement;

/// 处理销售附加费用时，读取归属销售单的全部成本事实及分配。
///
/// # 参数
/// * `sales_order_id` - 销售单
///
/// # 返回
/// 返回成本事实及其分配。
///
/// # 错误
/// 仓储读取失败时返回对应错误。
pub async fn order_costs(
    db: &Database,
    sales_order_id: &str,
    executor: &mut dyn Executor,
) -> Result<(Vec<CostEntry>, Vec<CostAllocation>)> {
    let allocations =
        db.cost_allocations().profit_loss_allocations(&[sales_order_id.to_string()], executor).await?;
    let ids = allocations.iter().map(|line| line.cost_entry_id.to_string()).collect::<Vec<_>>();
    let entries = db.cost_entries().profit_loss_entries(&ids, executor).await?;
    Ok((entries, allocations))
}
