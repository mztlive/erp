//! API 直发售后退款与销售退货处理单 / 采购退货单 / 供应商退款单 / 实际成本冲减的关联及对账同步。

use std::collections::{HashMap, HashSet};

use erp_core::common::time::Instant;
use erp_core::ids::{
    CostAllocationId, CostEntryId, PayableEntryId, PurchaseOrderId, PurchaseReturnOrderId, SalesReturnCaseId,
    SupplierFulfillmentOrderId, SupplierRefundFactId, SupplierRefundId,
};
use erp_core::money::Amount;
use erp_finance::entity::cost::{CostAllocation, CostAllocationData, CostEntry, CostEntryData, CostStage};
use erp_finance::repository::{CostAllocationRepositoryExt, CostExt};
use erp_finance::service::cost::{PreparedCostEntry, persist_cost_entry};
use erp_returns::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnOrderUpdate, PurchaseReturnStatus, SupplierRefundStatus,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_supply::api_order::ApiOrderExecution;
use erp_supply::entity::supplier_fulfillment::{
    AllocationAction, RefundStatus, SupplierFulfillmentOrder, SupplierRefundAllocation, SupplierRefundFact,
};
use id_generator::next_id;
use mongodb::Database;
use mongodb::bson::{doc, serialize_to_document};
use mongodb::options::FindOptions;
use persistence_core::{Executor, mongo_ops};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// API 售后退款与退货/财务单据关联集合。
pub const API_AFTER_SALES_LINKAGES_COLLECTION: &str = "supplier_api_after_sales_linkages";

/// 提交或登记 API 供应商退款时可选传入的退货/退款关联上下文（向后兼容 `#[serde(default)]`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct AfterSalesReturnLinkage {
    /// 关联销售退货/异常处理单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 关联采购退货单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_return_order_id: Option<PurchaseReturnOrderId>,
    /// 关联财务供应商退款单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_refund_id: Option<SupplierRefundId>,
}

impl AfterSalesReturnLinkage {
    /// 判断是否未携带任何关联标识。
    pub fn is_empty(&self) -> bool {
        self.sales_return_case_id.is_none()
            && self.purchase_return_order_id.is_none()
            && self.supplier_refund_id.is_none()
    }
}

/// 持久化在 `supplier_api_after_sales_linkages` 的 API 售后退款关联与对账记录。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApiAfterSalesLinkage {
    /// 与 API 退款动作（`RefundExecution.base.id` / `SupplierOrderAction.base.id`）一对一。
    pub id: String,
    /// 原 API 供应商履约子订单。
    pub supplier_fulfillment_order_id: SupplierFulfillmentOrderId,
    /// 原采购单。
    pub purchase_order_id: PurchaseOrderId,
    /// 关联销售退货/异常处理单（向后兼容缺省为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sales_return_case_id: Option<SalesReturnCaseId>,
    /// 关联采购退货单（向后兼容缺省为空）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purchase_return_order_id: Option<PurchaseReturnOrderId>,
    /// 关联 API 供应商退款事实（登记成功后写入）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_refund_fact_id: Option<SupplierRefundFactId>,
    /// 关联财务供应商退款单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier_refund_id: Option<SupplierRefundId>,
    /// 本次 API 退款生成的实际成本冲减分录 ID 列表（幂等防重复）。
    #[serde(default)]
    pub cost_reduction_entry_ids: Vec<CostEntryId>,
    /// 对账与下游状态同步完成时间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconciled_at: Option<Instant>,
}

impl ApiAfterSalesLinkage {
    /// 构造初始 API 售后关联记录。
    pub fn new(
        action_id: String,
        supplier_fulfillment_order_id: SupplierFulfillmentOrderId,
        purchase_order_id: PurchaseOrderId,
    ) -> Self {
        Self {
            id: action_id,
            supplier_fulfillment_order_id,
            purchase_order_id,
            sales_return_case_id: None,
            purchase_return_order_id: None,
            supplier_refund_fact_id: None,
            supplier_refund_id: None,
            cost_reduction_entry_ids: Vec::new(),
            reconciled_at: None,
        }
    }

    /// 合并新的退货/退款关联；相同字段幂等，冲突的既有绑定返回 `ConflictError`。
    pub fn merge(&mut self, incoming: &AfterSalesReturnLinkage) -> Result<()> {
        merge_opt(&mut self.sales_return_case_id, &incoming.sales_return_case_id, "销售退货处理单")?;
        merge_opt(&mut self.purchase_return_order_id, &incoming.purchase_return_order_id, "采购退货单")?;
        merge_opt(&mut self.supplier_refund_id, &incoming.supplier_refund_id, "供应商退款单")?;
        Ok(())
    }
}

fn merge_opt<T: PartialEq + Clone>(target: &mut Option<T>, incoming: &Option<T>, label: &str) -> Result<()> {
    let Some(value) = incoming else {
        return Ok(());
    };
    if let Some(existing) = target.as_ref() {
        if existing != value {
            return Err(Error::ConflictError(crate::errors::formatting::supplier_after_sales!(
                api_refund_disallowed,
                label = label
            )));
        }
        return Ok(());
    }
    *target = Some(value.clone());
    Ok(())
}

/// 通过财务核验后的原成本事实与归属，用于直接生成 API 退款实际成本冲减分录。
#[derive(Debug, Clone)]
pub(super) struct ValidatedRefundLine {
    pub original_cost: CostEntry,
    pub original_allocation: CostAllocation,
}

/// 按单个 `APPLY` 退款分配构造对应的 `CostStage::Reduction` 成本事实与分配；
/// 若关联退货单已对同一销售行记录过成本冲减，仅补齐未冲减差额，避免重复冲减。
pub(super) fn build_api_refund_cost_reductions(
    fact: &SupplierRefundFact,
    allocations: &[SupplierRefundAllocation],
    validated: &[ValidatedRefundLine],
    already_reduced_by_sales_line: &HashMap<String, (Decimal, Decimal)>,
) -> Result<Vec<PreparedCostEntry>> {
    let mut consumed_prior: HashMap<String, (Decimal, Decimal)> = already_reduced_by_sales_line.clone();
    let mut entries = Vec::new();

    for (alloc, lineage) in allocations.iter().zip(validated.iter()) {
        if alloc.allocation_action != AllocationAction::Apply {
            continue;
        }
        let line_key = lineage
            .original_allocation
            .sales_order_line_id
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();

        let (prior_gross, prior_net) = consumed_prior.get(&line_key).copied().unwrap_or_default();
        let covered_gross = prior_gross.min(alloc.gross_amount.to_decimal());
        let covered_net = prior_net.min(alloc.net_amount.to_decimal());
        if let Some(rem) = consumed_prior.get_mut(&line_key) {
            rem.0 = (rem.0 - covered_gross).max(Decimal::ZERO);
            rem.1 = (rem.1 - covered_net).max(Decimal::ZERO);
        }

        let remaining_gross = (alloc.gross_amount.to_decimal() - covered_gross).max(Decimal::ZERO);
        let remaining_net =
            (alloc.net_amount.to_decimal() - covered_net).max(Decimal::ZERO).min(remaining_gross);
        if remaining_gross.is_zero() || remaining_net.is_zero() {
            continue;
        }
        let remaining_tax = remaining_gross - remaining_net;
        let gross_amount = Amount::try_from(remaining_gross)?;
        let net_amount = Amount::try_from(remaining_net)?;
        let tax_amount = Amount::try_from(remaining_tax)?;

        let entry_id = CostEntryId::new(next_id());
        let entry = CostEntry::new(
            entry_id.clone(),
            CostEntryData {
                cost_type: lineage.original_cost.cost_type,
                cost_stage: CostStage::Reduction,
                cost_scope: lineage.original_cost.cost_scope,
                cost_basis: lineage.original_cost.cost_basis,
                supplier_id: Some(fact.supplier_id.clone()),
                gross_amount,
                net_amount,
                tax_amount,
                tax_inclusion: lineage.original_cost.tax_inclusion,
                input_tax_rate: lineage.original_cost.input_tax_rate,
                occurred_at: fact.refunded_at,
                source_fact_type: "supplier_api_refund".to_string(),
                source_document_id: fact.base.id.clone(),
                source_line_id: alloc.base.id.clone(),
                source_version: fact.external_refund_version.clone(),
                adjusts_cost_entry_id: Some(alloc.original_cost_entry_id.clone()),
                evidence_attachment_id: None,
                description: Some(format!("API供应商退款冲减（{}）", fact.external_refund_no)),
            },
        )?;
        let allocation = CostAllocation::new(
            CostAllocationId::new(next_id()),
            CostAllocationData {
                cost_entry_id: entry_id,
                sales_order_id: lineage.original_allocation.sales_order_id.clone(),
                sales_order_line_id: lineage.original_allocation.sales_order_line_id.clone(),
                allocated_gross_amount: gross_amount,
                allocated_net_amount: net_amount,
                rounding_residual_flag: true,
            },
        )?;
        entries.push(PreparedCostEntry { entry, allocations: vec![allocation] });
    }
    Ok(entries)
}

/// 判定已关联的采购退货单是否随 API 全额退款完成而同步结案。
pub(super) fn should_complete_linked_purchase_return(
    order: &PurchaseReturnOrder,
    api_refund_status: RefundStatus,
) -> bool {
    order.stable.status() == PurchaseReturnStatus::Returned && api_refund_status == RefundStatus::Refunded
}

pub(super) async fn load_linkage(
    db: &Database,
    action_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<ApiAfterSalesLinkage>> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    Ok(mongo_ops::find_one(&collection, doc! { "id": action_id }, executor).await?)
}

pub(super) async fn save_linkage(
    db: &Database,
    linkage: &ApiAfterSalesLinkage,
    executor: &mut dyn Executor,
) -> Result<()> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    let doc_value = serialize_to_document(linkage).map_err(|e| {
        Error::Internal(crate::errors::formatting::supplier_after_sales!(serialization_failed, e = e))
    })?;
    mongo_ops::update_one(
        &collection,
        doc! { "id": &linkage.id },
        doc! { "$set": doc_value },
        true,
        executor,
    )
    .await?;
    Ok(())
}

pub(super) async fn find_linkages_by_purchase_return(
    db: &Database,
    purchase_return_order_id: &PurchaseReturnOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<ApiAfterSalesLinkage>> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    Ok(mongo_ops::find_many(
        &collection,
        doc! { "purchase_return_order_id": purchase_return_order_id.as_ref() },
        FindOptions::builder().sort(doc! { "id": 1 }).build(),
        executor,
    )
    .await?)
}

pub(super) async fn find_linkages_by_sales_return(
    db: &Database,
    sales_return_case_id: &SalesReturnCaseId,
    executor: &mut dyn Executor,
) -> Result<Vec<ApiAfterSalesLinkage>> {
    let collection = db.collection::<ApiAfterSalesLinkage>(API_AFTER_SALES_LINKAGES_COLLECTION);
    Ok(mongo_ops::find_many(
        &collection,
        doc! { "sales_return_case_id": sales_return_case_id.as_ref() },
        FindOptions::builder().sort(doc! { "id": 1 }).build(),
        executor,
    )
    .await?)
}

// 在退款提交或外部挂接阶段解析/校验关联退货单，并将结果持久化到 `supplier_api_after_sales_linkages`。
pub(super) async fn upsert_submit_linkage(
    db: &Database,
    action_id: &str,
    execution: &ApiOrderExecution,
    incoming: Option<&AfterSalesReturnLinkage>,
    executor: &mut dyn Executor,
) -> Result<Option<ApiAfterSalesLinkage>> {
    let existing = load_linkage(db, action_id, executor).await?;
    let mut linkage = existing.unwrap_or_else(|| {
        ApiAfterSalesLinkage::new(
            action_id.to_string(),
            SupplierFulfillmentOrderId::new(&execution.base.id),
            PurchaseOrderId::new(&execution.purchase_order_id),
        )
    });
    if let Some(explicit) = incoming {
        linkage.merge(explicit)?;
    }
    let linked_pro = resolve_purchase_return_order(db, execution, &mut linkage, executor).await?;
    if linked_pro.is_none()
        && incoming.is_none_or(AfterSalesReturnLinkage::is_empty)
        && linkage.sales_return_case_id.is_none()
        && linkage.purchase_return_order_id.is_none()
        && linkage.supplier_refund_id.is_none()
    {
        return Ok(None);
    }
    validate_sales_return_case(db, &linkage, executor).await?;
    save_linkage(db, &linkage, executor).await?;
    Ok(Some(linkage))
}

// 在 API 退款事实落库后的同一事务内：
// 1) 解析并绑定关联的销售退货处理单 / 采购退货单 / 供应商退款单；
// 2) 幂等写入实际成本冲减（`CostStage::Reduction`），并扣减已由退货单记账的既有冲减防止双冲；
// 3) 退款完成时同步推进已退货的关联采购退货单至 `Completed`；
// 4) 持久化最新对账关联记录。
#[allow(clippy::too_many_arguments)]
pub(super) async fn reconcile_after_refund(
    db: &Database,
    action_id: &str,
    execution: &ApiOrderExecution,
    order: &SupplierFulfillmentOrder,
    fact: &SupplierRefundFact,
    allocations: &[SupplierRefundAllocation],
    validated: &[ValidatedRefundLine],
    explicit_linkage: Option<&AfterSalesReturnLinkage>,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<ApiAfterSalesLinkage> {
    let mut linkage = load_linkage(db, action_id, executor).await?.unwrap_or_else(|| {
        ApiAfterSalesLinkage::new(
            action_id.to_string(),
            SupplierFulfillmentOrderId::new(&execution.base.id),
            PurchaseOrderId::new(&execution.purchase_order_id),
        )
    });
    if let Some(explicit) = explicit_linkage {
        linkage.merge(explicit)?;
    }

    let mut linked_pro = resolve_purchase_return_order(db, execution, &mut linkage, executor).await?;
    validate_sales_return_case(db, &linkage, executor).await?;
    resolve_supplier_refund(db, fact, allocations, &mut linkage, executor).await?;

    let prior_reductions = load_prior_return_cost_reductions(db, &linkage, executor).await?;
    let prepared_reductions =
        build_api_refund_cost_reductions(fact, allocations, validated, &prior_reductions)?;
    let reduction_ids = persist_cost_reductions_idempotently(db, prepared_reductions, executor).await?;

    for id in reduction_ids {
        if !linkage.cost_reduction_entry_ids.contains(&id) {
            linkage.cost_reduction_entry_ids.push(id);
        }
    }
    linkage.supplier_refund_fact_id = Some(SupplierRefundFactId::new(&fact.base.id));
    linkage.reconciled_at = Some(fact.refunded_at);

    if let Some(mut pro) = linked_pro.take()
        && should_complete_linked_purchase_return(&pro, order.refund_status)
    {
        pro.update(
            PurchaseReturnOrderUpdate { status: Some(PurchaseReturnStatus::Completed), ..Default::default() },
            actor_id,
        )
        .map_err(Error::Logic)?;
        db.purchase_return_orders().update(&mut pro, executor).await?;
    }

    save_linkage(db, &linkage, executor).await?;
    Ok(linkage)
}

async fn resolve_purchase_return_order(
    db: &Database,
    execution: &ApiOrderExecution,
    linkage: &mut ApiAfterSalesLinkage,
    executor: &mut dyn Executor,
) -> Result<Option<PurchaseReturnOrder>> {
    if let Some(pro_id) = linkage.purchase_return_order_id.as_ref() {
        let pro = db
            .purchase_return_orders()
            .find_by_id(pro_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_after_sales::purchase_return_not_found)?;
        if pro.purchase_order_id.as_ref() != execution.purchase_order_id {
            return Err(crate::errors::messages::supplier_after_sales::api_purchase_return_conflict());
        }
        if pro.stable.status() == PurchaseReturnStatus::Voided {
            return Err(crate::errors::messages::supplier_after_sales::api_purchase_return_already_voided());
        }
        if let Some(case_id) = &pro.sales_return_case_id {
            merge_opt(&mut linkage.sales_return_case_id, &Some(case_id.clone()), "销售退货处理单")?;
        }
        return Ok(Some(pro));
    }

    if let Some(case_id) = linkage.sales_return_case_id.as_ref() {
        let mut matches: Vec<PurchaseReturnOrder> = db
            .purchase_return_orders()
            .find_by_sales_return_case(case_id, executor)
            .await?
            .into_iter()
            .filter(|pro| {
                pro.purchase_order_id.as_ref() == execution.purchase_order_id
                    && pro.stable.status() != PurchaseReturnStatus::Voided
            })
            .collect();
        if matches.len() == 1 {
            let pro = matches.remove(0);
            linkage.purchase_return_order_id = Some(PurchaseReturnOrderId::new(&pro.base.id));
            return Ok(Some(pro));
        }
        return Ok(None);
    }

    // 未显式指定关联时，仅在原采购单存在唯一未结案非作废采购退货单时自动关联，多单时不猜测。
    let mut candidates = db
        .purchase_return_orders()
        .find_many(
            doc! {
                "purchase_order_id": &execution.purchase_order_id,
                "status": { "$nin": [PurchaseReturnStatus::Voided.as_str(), PurchaseReturnStatus::Completed.as_str()] },
            },
            executor,
        )
        .await?;
    if candidates.len() == 1 {
        let pro = candidates.remove(0);
        linkage.purchase_return_order_id = Some(PurchaseReturnOrderId::new(&pro.base.id));
        if let Some(case_id) = &pro.sales_return_case_id {
            linkage.sales_return_case_id = Some(case_id.clone());
        }
        return Ok(Some(pro));
    }
    Ok(None)
}

async fn validate_sales_return_case(
    db: &Database,
    linkage: &ApiAfterSalesLinkage,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(case_id) = linkage.sales_return_case_id.as_ref() else {
        return Ok(());
    };
    let case = db
        .sales_return_cases()
        .find_by_id(case_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::supplier_after_sales::sales_return_handle_not_found)?;
    if case.stable.status() == erp_returns::entity::returns::SalesReturnCaseStatus::Voided {
        return Err(crate::errors::messages::supplier_after_sales::api_sales_return_already_voided());
    }
    Ok(())
}

async fn resolve_supplier_refund(
    db: &Database,
    fact: &SupplierRefundFact,
    allocations: &[SupplierRefundAllocation],
    linkage: &mut ApiAfterSalesLinkage,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(refund_id) = linkage.supplier_refund_id.as_ref() {
        let refund = db
            .supplier_refunds()
            .find_by_id(refund_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_after_sales::supplier_refund_not_found)?;
        if refund.supplier_id != fact.supplier_id {
            return Err(crate::errors::messages::supplier_after_sales::api_supplier_mismatch());
        }
        return Ok(());
    }

    let payable_ids: Vec<PayableEntryId> = allocations
        .iter()
        .map(|alloc| alloc.original_payable_entry_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if payable_ids.is_empty() {
        return Ok(());
    }
    let mut matches: Vec<_> = db
        .supplier_refunds()
        .find_refunds_by_originals(&[], &payable_ids, executor)
        .await?
        .into_iter()
        .filter(|refund| {
            refund.supplier_id == fact.supplier_id
                && refund.status != SupplierRefundStatus::Reversed
                && linkage
                    .purchase_return_order_id
                    .as_ref()
                    .is_none_or(|pro_id| refund.purchase_return_order_id.as_ref() == Some(pro_id))
        })
        .collect();
    if matches.len() == 1 {
        linkage.supplier_refund_id = Some(SupplierRefundId::new(matches.remove(0).base.id));
    }
    Ok(())
}

// 读取已绑定退货单（销售退货单或采购退货单）此前写入的 `CostStage::Reduction`，防止 API 退款重复冲减盈亏。
async fn load_prior_return_cost_reductions(
    db: &Database,
    linkage: &ApiAfterSalesLinkage,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, (Decimal, Decimal)>> {
    let mut doc_ids = Vec::new();
    if let Some(pro_id) = &linkage.purchase_return_order_id {
        doc_ids.push(pro_id.to_string());
    }
    if let Some(case_id) = &linkage.sales_return_case_id {
        doc_ids.push(case_id.to_string());
    }
    if doc_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let entries = db
        .cost_entries()
        .find_many(
            doc! {
                "cost_stage": CostStage::Reduction.as_str(),
                "source_document_id": { "$in": doc_ids },
                "source_fact_type": {
                    "$in": [
                        "sales_return_direct",
                        "purchase_direct_return",
                        "sales_return_in",
                        "purchase_return_out",
                        "sales_return_no_physical",
                    ]
                },
            },
            executor,
        )
        .await?;
    if entries.is_empty() {
        return Ok(HashMap::new());
    }
    let entry_ids: Vec<CostEntryId> = entries.iter().map(|e| CostEntryId::new(&e.base.id)).collect();
    let allocs = db.cost_allocations().find_allocations_by_entries(&entry_ids, executor).await?;
    let mut totals: HashMap<String, (Decimal, Decimal)> = HashMap::new();
    for alloc in allocs {
        let key = alloc.sales_order_line_id.as_ref().map(ToString::to_string).unwrap_or_default();
        let sum = totals.entry(key).or_default();
        sum.0 += alloc.allocated_gross_amount.to_decimal();
        sum.1 += alloc.allocated_net_amount.to_decimal();
    }
    Ok(totals)
}

// 幂等持久化 API 退款生成的实际成本冲减分录；若同业务身份已存在则直接复用原分录 ID。
async fn persist_cost_reductions_idempotently(
    db: &Database,
    prepared: Vec<PreparedCostEntry>,
    executor: &mut dyn Executor,
) -> Result<Vec<CostEntryId>> {
    let mut ids = Vec::with_capacity(prepared.len());
    for item in prepared {
        let existing = db
            .cost_entries()
            .find_one(
                doc! {
                    "source_fact_type": &item.entry.source_fact_type,
                    "source_document_id": &item.entry.source_document_id,
                    "source_line_id": &item.entry.source_line_id,
                    "source_version": &item.entry.source_version,
                    "cost_stage": item.entry.cost_stage.as_str(),
                    "cost_type": item.entry.cost_type.as_str(),
                },
                executor,
            )
            .await?;
        if let Some(found) = existing {
            ids.push(CostEntryId::new(found.base.id));
            continue;
        }
        let id = CostEntryId::new(&item.entry.base.id);
        persist_cost_entry(db, item, executor).await?;
        ids.push(id);
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{
        InboxMessageId, PurchaseOrderId, SalesOrderId, SalesOrderLineId, SupplierAccountId,
        SupplierApiConnectionId, SupplierFulfillmentItemId, SupplierRefundAllocationId,
    };
    use erp_core::money::{Quantity, Rate};
    use erp_finance::entity::cost::{CostScope, CostType};
    use erp_returns::entity::returns::{PurchaseReturnOrderData, ReturnMode};
    use erp_supply::entity::supplier_fulfillment::{SupplierRefundAllocationData, SupplierRefundFactData};

    use super::*;

    fn amt(v: &str) -> Amount {
        Amount::from_str(v).unwrap()
    }

    fn sample_fact() -> SupplierRefundFact {
        SupplierRefundFact::new(
            SupplierRefundFactId::new("fact-1"),
            SupplierRefundFactData {
                supplier_id: SupplierAccountId::new("sup-1"),
                connection_id: SupplierApiConnectionId::new("conn-1"),
                supplier_fulfillment_order_id: SupplierFulfillmentOrderId::new("sfo-1"),
                external_refund_no: "EXT-RF-1".into(),
                external_refund_version: "v1".into(),
                refund_amount: amt("113.00"),
                refunded_at: Instant::from_unix_secs(1_700_000_500),
                source_event_id: "action-1".into(),
                inbox_message_id: InboxMessageId::new("inbox-1"),
            },
        )
        .unwrap()
    }

    fn sample_alloc() -> SupplierRefundAllocation {
        SupplierRefundAllocation::new(
            SupplierRefundAllocationId::new("sra-1"),
            SupplierRefundAllocationData {
                supplier_refund_fact_id: SupplierRefundFactId::new("fact-1"),
                allocation_no: 1,
                supplier_fulfillment_item_id: SupplierFulfillmentItemId::new("item-1"),
                original_cost_entry_id: CostEntryId::new("cost-orig-1"),
                original_cost_allocation_id: CostAllocationId::new("alloc-orig-1"),
                original_payable_entry_id: PayableEntryId::new("pay-orig-1"),
                original_payment_allocation_id: None,
                refund_quantity: Quantity::from_str("2").unwrap(),
                gross_amount: amt("113.00"),
                net_amount: amt("100.00"),
                tax_amount: amt("13.00"),
                payable_reduction_amount: amt("113.00"),
                cash_refund_amount: Amount::zero(),
                cash_supplier_refund_id: None,
                allocation_action: AllocationAction::Apply,
                reverses_allocation_id: None,
            },
        )
        .unwrap()
    }

    fn sample_validated_line() -> ValidatedRefundLine {
        let original_cost = CostEntry::new(
            CostEntryId::new("cost-orig-1"),
            CostEntryData {
                cost_type: CostType::Product,
                cost_stage: CostStage::Actual,
                cost_scope: CostScope::NonVoucherFulfillment,
                cost_basis: None,
                supplier_id: Some(SupplierAccountId::new("sup-1")),
                gross_amount: amt("113.00"),
                net_amount: amt("100.00"),
                tax_amount: amt("13.00"),
                tax_inclusion: true,
                input_tax_rate: Rate::from_str("0.13").unwrap(),
                occurred_at: Instant::from_unix_secs(1_700_000_000),
                source_fact_type: "purchase_fulfillment".into(),
                source_document_id: "po-1".into(),
                source_line_id: "alloc-po-1".into(),
                source_version: "dv:dvl-1".into(),
                adjusts_cost_entry_id: None,
                evidence_attachment_id: None,
                description: None,
            },
        )
        .unwrap();
        let original_allocation = CostAllocation::new(
            CostAllocationId::new("alloc-orig-1"),
            CostAllocationData {
                cost_entry_id: CostEntryId::new("cost-orig-1"),
                sales_order_id: Some(SalesOrderId::new("so-1")),
                sales_order_line_id: Some(SalesOrderLineId::new("sol-1")),
                allocated_gross_amount: amt("113.00"),
                allocated_net_amount: amt("100.00"),
                rounding_residual_flag: true,
            },
        )
        .unwrap();
        ValidatedRefundLine { original_cost, original_allocation }
    }

    #[test]
    fn linkage_deserializes_with_backward_compatible_defaults_and_rejects_conflicts() {
        let empty: AfterSalesReturnLinkage = serde_json::from_str("{}").unwrap();
        assert!(empty.is_empty());

        let legacy_stored: ApiAfterSalesLinkage = serde_json::from_str(
            r#"{"id":"act-1","supplier_fulfillment_order_id":"sfo-1","purchase_order_id":"po-1"}"#,
        )
        .unwrap();
        assert!(legacy_stored.sales_return_case_id.is_none());
        assert!(legacy_stored.purchase_return_order_id.is_none());
        assert!(legacy_stored.cost_reduction_entry_ids.is_empty());

        let mut linkage = legacy_stored;
        let first = AfterSalesReturnLinkage {
            sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
            purchase_return_order_id: Some(PurchaseReturnOrderId::new("pro-1")),
            supplier_refund_id: None,
        };
        linkage.merge(&first).unwrap();
        // 幂等重放相同关联应成功
        linkage.merge(&first).unwrap();
        assert_eq!(linkage.sales_return_case_id, Some(SalesReturnCaseId::new("src-1")));
        assert_eq!(linkage.purchase_return_order_id, Some(PurchaseReturnOrderId::new("pro-1")));

        // 冲突的既有绑定必须拒绝
        let conflicting = AfterSalesReturnLinkage {
            sales_return_case_id: Some(SalesReturnCaseId::new("src-other")),
            ..Default::default()
        };
        assert!(matches!(linkage.merge(&conflicting), Err(Error::ConflictError(_))));
    }

    #[test]
    fn api_refund_builds_exact_cost_reduction_and_avoids_double_reduction() {
        let fact = sample_fact();
        let alloc = sample_alloc();
        let lineage = sample_validated_line();

        // 无既往退货冲减：生成完整 CostStage::Reduction
        let built = build_api_refund_cost_reductions(
            &fact,
            std::slice::from_ref(&alloc),
            std::slice::from_ref(&lineage),
            &HashMap::new(),
        )
        .unwrap();
        assert_eq!(built.len(), 1);
        let prepared = &built[0];
        assert_eq!(prepared.entry.cost_stage, CostStage::Reduction);
        assert_eq!(prepared.entry.cost_type, CostType::Product);
        assert_eq!(prepared.entry.source_fact_type, "supplier_api_refund");
        assert_eq!(prepared.entry.source_document_id, "fact-1");
        assert_eq!(prepared.entry.source_line_id, "sra-1");
        assert_eq!(prepared.entry.source_version, "v1");
        assert_eq!(prepared.entry.adjusts_cost_entry_id, Some(CostEntryId::new("cost-orig-1")));
        assert_eq!(prepared.entry.gross_amount, amt("113.00"));
        assert_eq!(prepared.entry.net_amount, amt("100.00"));
        assert_eq!(prepared.entry.tax_amount, amt("13.00"));
        assert_eq!(prepared.entry.input_tax_rate, Rate::from_str("0.13").unwrap());
        assert_eq!(prepared.allocations.len(), 1);
        assert_eq!(prepared.allocations[0].sales_order_id, Some(SalesOrderId::new("so-1")));
        assert_eq!(prepared.allocations[0].sales_order_line_id, Some(SalesOrderLineId::new("sol-1")));

        // 若关联退货单已写满相同冲减金额，跳过写入，避免双冲减触发 EXCESS_REDUCTION
        let full_prior =
            HashMap::from([("sol-1".to_string(), (amt("113.00").to_decimal(), amt("100.00").to_decimal()))]);
        let skipped = build_api_refund_cost_reductions(
            &fact,
            std::slice::from_ref(&alloc),
            std::slice::from_ref(&lineage),
            &full_prior,
        )
        .unwrap();
        assert!(skipped.is_empty());

        // 若关联退货单只冲减了一部分，仅补写剩余差额
        let partial_prior =
            HashMap::from([("sol-1".to_string(), (amt("56.50").to_decimal(), amt("50.00").to_decimal()))]);
        let delta = build_api_refund_cost_reductions(
            &fact,
            std::slice::from_ref(&alloc),
            std::slice::from_ref(&lineage),
            &partial_prior,
        )
        .unwrap();
        assert_eq!(delta.len(), 1);
        assert_eq!(delta[0].entry.gross_amount, amt("56.50"));
        assert_eq!(delta[0].entry.net_amount, amt("50.00"));
        assert_eq!(delta[0].entry.tax_amount, amt("6.50"));
    }

    #[test]
    fn linked_purchase_return_completes_only_when_returned_and_api_fully_refunded() {
        let mut pro = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::DirectToSupplier,
            },
            "buyer-1",
        )
        .unwrap();
        assert!(!should_complete_linked_purchase_return(&pro, RefundStatus::Refunded));

        pro.update(
            PurchaseReturnOrderUpdate { status: Some(PurchaseReturnStatus::Returned), ..Default::default() },
            "buyer-1",
        )
        .unwrap();
        assert!(!should_complete_linked_purchase_return(&pro, RefundStatus::Partial));
        assert!(should_complete_linked_purchase_return(&pro, RefundStatus::Refunded));
    }
}
