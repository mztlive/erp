use erp_core::money::Amount;
use erp_finance::entity::cost::CostEntry;
use erp_finance::entity::payable::AllocationAction;
use erp_finance::repository::{CostExt, PayableExt};
use erp_procurement::repository::PurchaseOrderExt;
use erp_supply::after_sales::RefundExecution;
use erp_supply::api_order::{ApiOrderExecution, ApiOrderExt, ApiOrderSourceLine};
use erp_supply::dto::supplier_fulfillment::{RecordRefundResultRequest, RefundAllocationRequest};
use mongodb::Database;
use persistence_core::Executor;

use super::linkage::ValidatedRefundLine;
use crate::Result;

pub(super) async fn validate_finance(
    db: &Database,
    row: &RefundExecution,
    request: &RecordRefundResultRequest,
    executor: &mut dyn Executor,
) -> Result<(ApiOrderExecution, Vec<ValidatedRefundLine>)> {
    let execution = db
        .supplier_api_order_executions()
        .find_by_id(&row.request.order.merchant_order_no, executor)
        .await?
        .ok_or_else(crate::errors::messages::shared::procurement_not_found)?;

    let mut validated = Vec::with_capacity(request.allocations.len());
    for allocation in &request.allocations {
        validated.push(validate_line(db, &execution, allocation, executor).await?);
    }
    Ok((execution, validated))
}

async fn validate_line(
    db: &Database,
    execution: &ApiOrderExecution,
    line: &RefundAllocationRequest,
    executor: &mut dyn Executor,
) -> Result<ValidatedRefundLine> {
    let source = execution
        .source_lines
        .iter()
        .find(|source| source.fulfillment_item_id == line.supplier_fulfillment_item_id.as_ref())
        .ok_or_else(crate::errors::messages::supplier_after_sales::refund_procurement_missing)?;
    let cost = db
        .cost_entries()
        .find_by_id(line.original_cost_entry_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::supplier_after_sales::validate_line_not_found)?;
    validate_cost_line(db, source, &cost, executor).await?;

    let allocation = db
        .cost_allocations()
        .find_by_id(line.original_cost_allocation_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::supplier_after_sales::refund_validation_not_found)?;
    let payable = db
        .payable_entries()
        .find_by_id(line.original_payable_entry_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::supplier_after_sales::payable_not_found)?;
    let account = db
        .payable_accounts()
        .find_by_id(payable.payable_account_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::supplier_after_sales::payable_account_not_found)?;

    if cost.supplier_id.as_ref().map(|id| id.as_ref()) != Some(execution.supplier_id.as_str())
        || ![execution.base.id.as_str(), execution.purchase_order_id.as_str()]
            .contains(&cost.source_document_id.as_str())
        || allocation.cost_entry_id != line.original_cost_entry_id
        || allocation.sales_order_line_id.as_ref().map(|id| id.as_ref())
            != source.sales_order_line_id.as_deref()
        || account.supplier_id.as_ref() != execution.supplier_id
        || account.source_document_id != execution.purchase_order_id
        || line.gross_amount > allocation.allocated_gross_amount
        || line.net_amount > allocation.allocated_net_amount
        || line.gross_amount > payable.amount
    {
        return Err(crate::errors::messages::supplier_after_sales::refund_procurement_owner_mismatch());
    }

    validate_payment(db, line, executor).await?;
    Ok(ValidatedRefundLine { original_cost: cost, original_allocation: allocation })
}

async fn validate_payment(
    db: &Database,
    line: &RefundAllocationRequest,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(payment_id) = &line.original_payment_allocation_id {
        let payment = db
            .payment_allocations()
            .find_by_id(payment_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_after_sales::payment_not_found)?;
        if payment.allocation_action != AllocationAction::Apply
            || payment.source.supplier_payment_id().is_none()
        {
            return Err(
                crate::errors::messages::supplier_after_sales::validate_payment_refund_payment_required(),
            );
        }
        if payment.payable_entry_id != line.original_payable_entry_id
            || line.cash_refund_amount > payment.allocated_amount
        {
            return Err(crate::errors::messages::supplier_after_sales::refund_payable_conflict());
        }
    } else if line.cash_refund_amount != Amount::zero() {
        return Err(crate::errors::messages::supplier_after_sales::refund_payment_required());
    }
    Ok(())
}

async fn validate_cost_line(
    db: &Database,
    source: &ApiOrderSourceLine,
    cost: &CostEntry,
    executor: &mut dyn Executor,
) -> Result<()> {
    if [source.fulfillment_item_id.as_str(), source.purchase_order_revision_line_id.as_str()]
        .contains(&cost.source_line_id.as_str())
    {
        return Ok(());
    }
    if cost.source_fact_type == "purchase_fulfillment" {
        let allocation = db
            .purchase_line_sales_allocations()
            .find_by_id(&cost.source_line_id, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_after_sales::fulfillment_procurement_not_found)?;
        if allocation.purchase_order_revision_line_id.as_ref() == source.purchase_order_revision_line_id {
            return Ok(());
        }
    }
    Err(crate::errors::messages::supplier_after_sales::refund_purchase_line_owner_mismatch())
}
