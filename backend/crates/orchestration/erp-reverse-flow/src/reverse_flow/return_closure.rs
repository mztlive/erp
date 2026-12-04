//! 按退货过账凭据、款票差额和关联待办自动结案。

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, SalesOrderId, SalesReturnCaseId};
use erp_core::money::Amount;
use erp_finance::repository::prelude::*;
use erp_finance::repository::{PayableExt, ReceivableExt};
use erp_read_models::sales_money_progress::SalesMoneyProgressReader;
use erp_read_returns::returns_center::sales_return_disposition::purchase_return_arrange_targets;
use erp_returns::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnStatus, ResolutionMode, ReturnMode, ReturnRoute, SalesReturnCase,
    SalesReturnCaseStatus,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

const SALES_FINANCE_TASKS: [WorkItemType; 2] =
    [WorkItemType::SalesReturnCustomerRefund, WorkItemType::SalesReturnRedInvoice];
const PURCHASE_FINANCE_TASKS: [WorkItemType; 2] =
    [WorkItemType::PurchaseReturnRefund, WorkItemType::PurchaseReturnInvoice];

/// 同事务同步销售退货的款票待办余额，并结案已满足全部条件的售后单。
pub async fn sync_sales_return_finance(
    db: &Database,
    sales_order_id: &SalesOrderId,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let cases = db.sales_return_cases().find_active_by_sales_order(sales_order_id, executor).await?;
    let mut posted_cases = cases.into_iter().filter(is_open_posted_sales_return).peekable();
    if posted_cases.peek().is_none() {
        return Ok(());
    }
    let Some(account) =
        db.receivable_accounts().find_primary_by_sales_order(sales_order_id, executor).await?
    else {
        return Ok(());
    };
    let mut completed = false;
    for mut case in posted_cases {
        for (kind, amount) in
            SALES_FINANCE_TASKS.into_iter().zip([account.over_settled_total, account.over_invoiced_total])
        {
            let mut tasks =
                db.work_items().list_open_by_link(kind, "sales_return_case", &case.base.id, executor).await?;
            for task in &mut tasks {
                if amount == Amount::zero() {
                    task.complete_when_return_settled(Instant::now())?;
                    db.work_items().update(task, executor).await?;
                } else {
                    let summary = sales_finance_summary(kind, &case.return_no, amount);
                    if task.impact_summary.as_deref() != Some(summary.as_str()) {
                        task.update_impact_summary(Some(summary))?;
                        db.work_items().update(task, executor).await?;
                    }
                }
            }
        }
        let has_finance_overage =
            account.over_settled_total > Amount::zero() || account.over_invoiced_total > Amount::zero();
        if has_finance_overage {
            if should_advance_case_to_pending_finance(&case)
                && sales_return_route_complete(db, &case, executor).await?
            {
                case.stable.status = SalesReturnCaseStatus::PendingFinance;
                case.stable.touch(actor.id());
                db.sales_return_cases().update(&mut case, executor).await?;
            }
            continue;
        }
        if !sales_return_route_complete(db, &case, executor).await? {
            continue;
        }

        if !completed {
            guard_sales_order(db, sales_order_id, actor.id(), executor).await?;
        }
        complete_sales_return(db, &mut case, actor, executor).await?;
        completed = true;
    }
    if completed {
        refresh_sales_money_progress(db, sales_order_id, actor, executor).await?;
    }
    Ok(())
}

pub(super) async fn guard_sales_order(
    db: &Database,
    sales_order_id: &SalesOrderId,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut order =
        db.sales_orders().find_by_id(sales_order_id.as_ref(), executor).await?.ok_or_else(
            crate::errors::messages::reverse_flow::guard_sales_order_source_sales_order_not_found,
        )?;
    order.advance_procurement_guard(actor_id)?;
    db.sales_orders().update(&mut order, executor).await?;
    Ok(())
}

pub(super) async fn complete_sales_return(
    db: &Database,
    case: &mut SalesReturnCase,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    case.mark_completed(actor.id())?;
    db.sales_return_cases().update(case, executor).await?;
    let audit = actor.clone().resource_log(
        "sales_return_case.auto_complete",
        "sales_return_case",
        case.base.id.clone(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

pub(super) async fn refresh_sales_money_progress(
    db: &Database,
    sales_order_id: &SalesOrderId,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    update_sales_order_money_progress(
        db,
        &SalesMoneyProgressReader::new(db.clone()),
        executor,
        sales_order_id,
        actor.id().to_owned(),
        None,
    )
    .await?;
    Ok(())
}

pub(super) fn sales_finance_summary(kind: WorkItemType, return_no: &str, amount: Amount) -> String {
    match kind {
        WorkItemType::SalesReturnCustomerRefund => {
            format!("售后处理单 {return_no} · 销售单超收待退 {amount} 元")
        },
        _ => format!("售后处理单 {return_no} · 销售单超开待红冲 {amount} 元"),
    }
}

fn is_open_posted_sales_return(case: &SalesReturnCase) -> bool {
    case.resolution_mode == ResolutionMode::ReturnRefund
        && case.credit_posted_at.is_some()
        && matches!(
            case.stable.status(),
            SalesReturnCaseStatus::PendingProcurement
                | SalesReturnCaseStatus::PendingFinance
                | SalesReturnCaseStatus::Processing
        )
}

/// 采购退货安排全部闭环且已过账销售红字但仍待客户侧款票结清时，将主售后单从 `PendingProcurement` 推进至 `PendingFinance`。
pub(super) fn should_advance_case_to_pending_finance(case: &SalesReturnCase) -> bool {
    case.resolution_mode == ResolutionMode::ReturnRefund
        && case.credit_posted_at.is_some()
        && case.stable.status() == SalesReturnCaseStatus::PendingProcurement
}

async fn sales_return_route_complete(
    db: &Database,
    case: &SalesReturnCase,
    executor: &mut dyn Executor,
) -> Result<bool> {
    if has_open_sales_task(db, case, WorkItemType::SalesReturnWarehouseInspection, executor).await? {
        return Ok(false);
    }
    let case_id = SalesReturnCaseId::new(&case.base.id);
    match case.return_route {
        ReturnRoute::NoPhysicalReturn => {
            if case.source_purchase_order_id().is_none() {
                return Ok(true);
            }
            if has_open_sales_task(db, case, WorkItemType::PurchaseReturnArrange, executor).await? {
                return Ok(false);
            }
            if case.supplier_recovery_waived_at.is_some() {
                return Ok(true);
            }
            let purchase_returns =
                db.purchase_return_orders().find_by_sales_return_case(&case_id, executor).await?;
            Ok(purchase_returns.iter().any(approved_no_physical_purchase_return))
        },
        ReturnRoute::CompanyWarehouse => {
            if has_open_sales_task(db, case, WorkItemType::PurchaseReturnArrange, executor).await? {
                return Ok(false);
            }
            if case.keep_in_warehouse_confirmed_at.is_some() {
                return Ok(true);
            }
            let purchase_returns =
                db.purchase_return_orders().find_by_sales_return_case(&case_id, executor).await?;
            if purchase_returns.iter().any(approved_warehouse_purchase_return) {
                return Ok(true);
            }
            let lines =
                db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(&case_id), executor).await?;
            Ok(purchase_return_arrange_targets(db, case, &lines, executor).await?.is_empty())
        },
        ReturnRoute::DirectToSupplier => {
            let purchase_returns =
                db.purchase_return_orders().find_by_sales_return_case(&case_id, executor).await?;
            Ok(purchase_returns.iter().any(approved_direct_purchase_return))
        },
    }
}

pub(super) fn approved_warehouse_purchase_return(order: &PurchaseReturnOrder) -> bool {
    matches!(
        order.stable.status(),
        PurchaseReturnStatus::PendingExecution
            | PurchaseReturnStatus::Returned
            | PurchaseReturnStatus::Completed
    )
}

fn approved_direct_purchase_return(order: &PurchaseReturnOrder) -> bool {
    order.return_mode == ReturnMode::DirectToSupplier
        && matches!(order.stable.status(), PurchaseReturnStatus::Returned | PurchaseReturnStatus::Completed)
}

pub(super) fn approved_no_physical_purchase_return(order: &PurchaseReturnOrder) -> bool {
    order.return_mode == ReturnMode::NoPhysicalReturn
        && matches!(
            order.stable.status(),
            PurchaseReturnStatus::PendingExecution
                | PurchaseReturnStatus::Returned
                | PurchaseReturnStatus::Completed
        )
}

async fn has_open_sales_task(
    db: &Database,
    case: &SalesReturnCase,
    kind: WorkItemType,
    executor: &mut dyn Executor,
) -> Result<bool> {
    Ok(!db
        .work_items()
        .list_open_by_link(kind, "sales_return_case", &case.base.id, executor)
        .await?
        .is_empty())
}

/// 在采购单的退货财务待办已同步后，同事务结案已过账且款票差额归零的采购退货单。
pub async fn sync_purchase_return_completion(
    db: &Database,
    purchase_order_id: &PurchaseOrderId,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let orders = db.purchase_return_orders().find_by_purchase_order(purchase_order_id, executor).await?;
    let mut orders = orders.into_iter().filter(is_open_posted_purchase_return).peekable();
    if orders.peek().is_none() {
        return Ok(());
    }
    let Some(account) = db.payable_accounts().find_by_purchase_order(purchase_order_id, executor).await?
    else {
        return Ok(());
    };
    if account.over_settled_total > Amount::zero() || account.over_invoiced_total > Amount::zero() {
        return Ok(());
    }
    if db
        .work_items()
        .list_active_by_object("purchase_order", purchase_order_id.as_ref(), executor)
        .await?
        .iter()
        .any(|task| PURCHASE_FINANCE_TASKS.contains(&task.work_item_type))
    {
        return Ok(());
    }

    for mut order in orders {
        let mut open_task = false;
        for kind in PURCHASE_FINANCE_TASKS {
            if !db
                .work_items()
                .list_open_by_link(kind, "purchase_return_order", &order.base.id, executor)
                .await?
                .is_empty()
            {
                open_task = true;
                break;
            }
        }
        if open_task {
            continue;
        }
        order.mark_completed(actor.id())?;
        db.purchase_return_orders().update(&mut order, executor).await?;
        let audit = actor.clone().resource_log(
            "purchase_return_order.auto_complete",
            "purchase_return_order",
            order.base.id,
        )?;
        persist_log(db, &audit, executor).await?;
    }
    Ok(())
}

fn is_open_posted_purchase_return(order: &PurchaseReturnOrder) -> bool {
    order.stable.status() == PurchaseReturnStatus::Returned && order.debit_posted_at.is_some()
}

#[cfg(test)]
mod tests {
    use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
    use erp_returns::entity::returns::{PurchaseReturnOrderData, PurchaseReturnStatus, ReturnMode};

    use super::*;

    #[test]
    fn company_warehouse_closure_only_accepts_approved_purchase_returns() {
        let make = |status: PurchaseReturnStatus| {
            let mut order = PurchaseReturnOrder::new(
                PurchaseReturnOrderId::new("pro-1"),
                PurchaseReturnOrderData {
                    purchase_return_no: "PR-1".into(),
                    purchase_order_id: PurchaseOrderId::new("po-1"),
                    sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                    return_mode: ReturnMode::CompanyWarehouseToSupplier,
                },
                "buyer-1",
            )
            .unwrap();
            order.stable.status = status;
            order
        };

        for unapproved in [
            PurchaseReturnStatus::Draft,
            PurchaseReturnStatus::InApproval,
            PurchaseReturnStatus::Rejected,
            PurchaseReturnStatus::Voided,
        ] {
            assert!(!approved_warehouse_purchase_return(&make(unapproved)), "{unapproved:?}");
        }
        for approved in [
            PurchaseReturnStatus::PendingExecution,
            PurchaseReturnStatus::Returned,
            PurchaseReturnStatus::Completed,
        ] {
            assert!(approved_warehouse_purchase_return(&make(approved)), "{approved:?}");
        }
    }

    #[test]
    fn no_physical_closure_requires_approved_no_physical_purchase_return() {
        let make = |return_mode: ReturnMode, status: PurchaseReturnStatus| {
            let mut order = PurchaseReturnOrder::new(
                PurchaseReturnOrderId::new("pro-1"),
                PurchaseReturnOrderData {
                    purchase_return_no: "PR-1".into(),
                    purchase_order_id: PurchaseOrderId::new("po-1"),
                    sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                    return_mode,
                },
                "buyer-1",
            )
            .unwrap();
            order.stable.status = status;
            order
        };

        for unapproved in [
            PurchaseReturnStatus::Draft,
            PurchaseReturnStatus::InApproval,
            PurchaseReturnStatus::Rejected,
            PurchaseReturnStatus::Voided,
        ] {
            assert!(
                !approved_no_physical_purchase_return(&make(ReturnMode::NoPhysicalReturn, unapproved)),
                "{unapproved:?}"
            );
        }
        assert!(!approved_no_physical_purchase_return(&make(
            ReturnMode::CompanyWarehouseToSupplier,
            PurchaseReturnStatus::Returned
        )));
        for approved in [
            PurchaseReturnStatus::PendingExecution,
            PurchaseReturnStatus::Returned,
            PurchaseReturnStatus::Completed,
        ] {
            assert!(
                approved_no_physical_purchase_return(&make(ReturnMode::NoPhysicalReturn, approved)),
                "{approved:?}"
            );
        }
    }

    #[test]
    fn pending_procurement_posted_case_advances_to_pending_finance_while_awaiting_finance() {
        use erp_returns::entity::returns::{CaseType, SalesReturnCaseData};

        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Shortage,
                resolution_mode: ResolutionMode::ReturnRefund,
                return_route: ReturnRoute::CompanyWarehouse,
                reason: "客户退货".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                evidence_attachment_ids: vec![],
            },
            "sales-1",
        )
        .unwrap();
        case.stable.status = SalesReturnCaseStatus::PendingProcurement;
        // 未过账销售红字时不得推进
        assert!(!should_advance_case_to_pending_finance(&case));

        // 过账销售红字后处于 PendingProcurement：最后一个采购退货安排关闭且仍有财务超额时应推进为 PendingFinance
        case.credit_posted_at = Some(Instant::from_unix_secs(1_700_000_000));
        assert!(should_advance_case_to_pending_finance(&case));

        // 已处于 PendingFinance / Processing / Completed 时不重复推进
        for other in [
            SalesReturnCaseStatus::PendingFinance,
            SalesReturnCaseStatus::Processing,
            SalesReturnCaseStatus::Completed,
        ] {
            case.stable.status = other;
            assert!(!should_advance_case_to_pending_finance(&case), "{other:?}");
        }
    }
}
