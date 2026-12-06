//! Restore one historical credit after a real approved short warehouse return.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use erp_core::common::time::Instant;
use erp_core::ids::{CustomerReceiptId, ReceivableAccountId, SalesReturnCaseId};
use erp_core::money::{Amount, Quantity};
use erp_finance::entity::receivable::{AllocationAction, CustomerReceiptStatus, ReceivableEntryType};
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::receivable::{
    ReceiptAllocationRepositoryExt, ReceivableAccountRepositoryExt, ReceivableEntryRepositoryExt,
};
use erp_finance::service::receivable::sales_return_reduction::{
    SalesReturnReductionInput, post_sales_return_reduction,
};
use erp_returns::entity::returns::{ResolutionMode, ReturnRoute, SalesReturnCaseStatus};
use erp_returns::repository::{
    CustomerRefundPostedTotalsExt, CustomerRefundRepositoryExt, ReceiptReversalPostedTotalsExt, ReturnsExt,
    SalesReturnLineRepositoryExt,
};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{HostState, Result, json_response};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SeedRequest {
    case_id: String,
    receipt_id: String,
}

pub(super) async fn seed(
    State(state): State<Arc<HostState>>,
    headers: HeaderMap,
    Path(lease_id): Path<String>,
    Json(request): Json<SeedRequest>,
) -> Response {
    let db = match state.fixture_db_name(&headers, &lease_id) {
        Ok(database) => state.client.database(&database),
        Err(response) => return response,
    };
    let result = db
        .client()
        .clone()
        .with_transaction(move |executor| Box::pin(async move { apply(&db, request, executor).await }))
        .await;
    match result {
        Ok(data) => json_response(StatusCode::OK, json!({"ok": true, "data": data})),
        Err(error) => {
            json_response(StatusCode::UNPROCESSABLE_ENTITY, json!({"ok": false, "error": error.to_string()}))
        },
    }
}

async fn apply(db: &Database, request: SeedRequest, executor: &mut dyn Executor) -> Result<Value> {
    let case_id = SalesReturnCaseId::new(&request.case_id);
    let receipt_id = CustomerReceiptId::new(&request.receipt_id);
    let one: Amount = "1.00".parse()?;
    let two: Amount = "2.00".parse()?;
    let nine: Amount = "9.00".parse()?;
    let ten: Amount = "10.00".parse()?;
    let one_unit: Quantity = "1".parse()?;
    let two_units: Quantity = "2".parse()?;
    let zero = Amount::zero();
    let cases = db.sales_return_cases();
    let mut case = cases
        .find_by_id(case_id.as_ref(), executor)
        .await?
        .ok_or("the return case does not exist in this lease")?;
    if case.stable.status() != SalesReturnCaseStatus::Processing
        || case.approval_subject_version == 0
        || case.return_route != ReturnRoute::CompanyWarehouse
        || case.resolution_mode != ResolutionMode::ReturnRefund
        || case.credit_amount != Some(two)
        || case.credit_posted_at.is_some()
        || case.credit_posted_amount.is_some()
        || case.stable.created_by.is_empty()
    {
        return Err("expected an approved 2.00 return in short-receipt processing without credit".into());
    }
    let lines = db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(&case_id), executor).await?;
    let [line] = lines.as_slice() else {
        return Err("expected one approved return line".into());
    };
    if line.requested_quantity != two_units
        || line.received_quantity != Some(one_unit)
        || line.restockable_quantity != Some(one_unit)
        || line.inspection_count != 1
        || line.warehouse_id.is_none()
        || line.source_delivery_id.is_none()
    {
        return Err(
            "expected the actual final warehouse receipt for one of two requested physical units".into()
        );
    }

    let account = db
        .receivable_accounts()
        .find_primary_by_sales_order(&case.sales_order_id, executor)
        .await?
        .ok_or("the return's original sale has no primary receivable account")?;
    let account_id = ReceivableAccountId::new(&account.base.id);
    let receipt = db
        .customer_receipts()
        .find_by_id(receipt_id.as_ref(), executor)
        .await?
        .ok_or("the original customer receipt does not exist in this lease")?;
    if account.gross_total != ten
        || account.settled_total != ten
        || account.over_settled_total != zero
        || receipt.status != CustomerReceiptStatus::Posted
        || receipt.amount != ten
        || receipt.counterparty_party_id != account.counterparty_party_id
        || receipt.customer_id.as_ref().is_some_and(|id| id != &account.customer_id)
    {
        return Err("expected the original 10.00 posted receipt and fully paid 10.00 receivable".into());
    }
    let allocations = db
        .receipt_allocations()
        .find_allocations_by_receipts(std::slice::from_ref(&receipt_id), executor)
        .await?;
    let [allocation] = allocations.as_slice() else {
        return Err("expected exactly one allocation on the original receipt".into());
    };
    let entries = db.receivable_entries();
    let original = entries
        .find_by_id(allocation.receivable_entry_id.as_ref(), executor)
        .await?
        .ok_or("the original receipt allocation has no receivable entry")?;
    if allocation.allocation_action != AllocationAction::Apply
        || allocation.allocated_amount != ten
        || original.receivable_account_id != account_id
        || original.entry_type != ReceivableEntryType::Original
        || original.amount != ten
    {
        return Err("the original 10.00 receipt must pay the return's own original receivable entry".into());
    }
    let refunds = db.customer_refunds();
    if entries.find_sales_return_reduction(&account_id, &case_id, executor).await?.is_some()
        || refunds.posted_refund_total_by_receipt(&receipt_id, "", executor).await? != zero
        || db.receipt_reversals().posted_reversal_total_by_receipt(&receipt_id, "", executor).await? != zero
        || !refunds
            .pending_for_sales_order_or_receipts(
                std::slice::from_ref(&case_id),
                std::slice::from_ref(&receipt_id),
                executor,
            )
            .await?
            .is_empty()
    {
        return Err(
            "the historical return and receipt must be free of credits, refunds, and reversals".into()
        );
    }

    let posted_at = Instant::now();
    let actor = case.stable.created_by.clone();
    let case_version = case.base.version;
    case.record_credit_posting(one, posted_at)?;
    case.record_credit_posting_adjustment(Some("仓储终收一件，核定红字 1.00".to_owned()))?;
    case.stable.touch(&actor);
    let updated = post_sales_return_reduction(
        db,
        SalesReturnReductionInput {
            sales_order_id: case.sales_order_id.clone(),
            sales_return_case_id: case_id,
            reduction_amount: one,
            posted_at,
            updated_by: actor,
        },
        executor,
    )
    .await?;
    cases.update(&mut case, executor).await?;
    if updated.base.id != account.base.id
        || updated.base.version != account.base.version + 1
        || updated.gross_total != nine
        || updated.settled_total != ten
        || updated.over_settled_total != one
        || case.base.version != case_version + 1
    {
        return Err(
            "historical red-letter entry must yield gross 9.00, paid 10.00 and overpayment 1.00".into()
        );
    }
    Ok(json!({
        "account_id": updated.base.id,
        "case_id": case.base.id,
        "case_version": case.base.version.to_string(),
        "account_version": updated.base.version.to_string(),
    }))
}
