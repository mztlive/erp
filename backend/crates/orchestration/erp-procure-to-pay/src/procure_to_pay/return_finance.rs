//! 按采购应付子账的超付、超票余额同步退货财务责任。
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, WorkItemId};
use erp_core::money::Amount;
use erp_finance::entity::payable::PayableSourceType;
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_procurement::entity::purchase_order::{PurchaseOrder, ReturnSettlementDecision};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::find_open_for_purchase;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::{
    AssignmentSource, WorkItem, WorkItemData, WorkItemPriority, WorkItemType,
};
use erp_workflow::ports::FinanceResponsibilityPort;
use erp_workflow::repository::work_item::WorkItemRepositoryExt;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::procure_to_pay::sync_payment_arrangement;
use crate::{Error, Result};

/// 在原事务同步采购单下的退货退款、进项红票与付款安排待办。
///
/// 超额为正时复用开放任务，超额归零后完成。绑定有效存量处置方案的开放任务还须核对原方案款票余额。
pub async fn sync_return_finance(
    db: &Database,
    responsibility: &dyn FinanceResponsibilityPort,
    purchase_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(order) = db.purchase_orders().find_by_id(purchase_id, executor).await? else {
        return Ok(());
    };
    let Some(mut account) =
        db.payable_accounts().find_by_purchase_order(&PurchaseOrderId::new(purchase_id), executor).await?
    else {
        return sync_payment_arrangement(db, purchase_id, false, executor).await;
    };
    let active = db.work_items().list_active_by_object("purchase_order", purchase_id, executor).await?;
    let legacy = load_legacy_decision(db, &order, &active, executor).await?;
    let mut updates = Vec::new();
    let mut creations = Vec::new();
    let now = Instant::now();

    for (kind, amount, total) in [
        (WorkItemType::PurchaseReturnRefund, account.over_settled_total, account.settled_total),
        (WorkItemType::PurchaseReturnInvoice, account.over_invoiced_total, account.invoiced_total),
    ] {
        let mut existing = active.iter().filter(|item| item.work_item_type == kind).cloned().peekable();
        if amount > Amount::zero() && existing.peek().is_none() {
            creations.push((kind, amount));
        }
        for mut item in existing {
            let amount = existing_task_amount(amount, total, &item.subject_version, legacy.as_ref());
            if amount == Amount::zero() {
                item.complete_when_return_settled(now).map_err(Error::Logic)?;
            } else {
                let summary = summary(&order, amount);
                if item.impact_summary.as_deref() == Some(summary.as_str()) {
                    continue;
                }
                item.update_impact_summary(Some(summary)).map_err(Error::Logic)?;
            }
            updates.push(item);
        }
    }

    if !updates.is_empty() || !creations.is_empty() {
        // 手工同步与款票过账竞争同一应付版本，防止旧余额上的任务写入后提交。
        db.payable_accounts().update(&mut account, executor).await?;
        for mut item in updates {
            db.work_items().update(&mut item, executor).await?;
        }
        for (kind, amount) in creations {
            create_task(db, responsibility, &order, kind, amount, executor).await?;
        }
    }

    sync_payment_arrangement(db, purchase_id, false, executor).await
}

// 存量款票任务的主体版本为销售修订。当前任务使用采购修订，仅存量任务才查询旧方案。
async fn load_legacy_decision(
    db: &Database,
    order: &PurchaseOrder,
    active: &[WorkItem],
    executor: &mut dyn Executor,
) -> Result<Option<ReturnSettlementDecision>> {
    let has_legacy_candidate = active.iter().any(|item| {
        matches!(
            item.work_item_type,
            WorkItemType::PurchaseReturnRefund | WorkItemType::PurchaseReturnInvoice
        ) && order.stable.current_revision_id.as_deref() != Some(item.subject_version.as_str())
    });
    if !has_legacy_candidate {
        return Ok(None);
    }

    Ok(find_open_for_purchase(db, &order.base.id, executor).await?.and_then(|update| {
        update
            .return_settlement
            .filter(|decision| decision.sales_revision_id == update.sales_order_revision_id)
    }))
}

fn existing_task_amount(
    overage: Amount,
    current_total: Amount,
    subject_version: &str,
    legacy: Option<&ReturnSettlementDecision>,
) -> Amount {
    let Some(legacy) = legacy.filter(|decision| decision.sales_revision_id == subject_version) else {
        return overage;
    };
    overage.max(ReturnSettlementDecision::excess(current_total, legacy.target_gross))
}

fn summary(order: &PurchaseOrder, amount: Amount) -> String {
    format!("{} · 供应商已确认退货 · 尚需处理 ¥{}", order.purchase_no, amount)
}

async fn create_task(
    db: &Database,
    responsibility: &dyn FinanceResponsibilityPort,
    order: &PurchaseOrder,
    kind: WorkItemType,
    amount: Amount,
    executor: &mut dyn Executor,
) -> Result<()> {
    let revision = order.stable.current_revision_id.as_ref().ok_or_else(
        crate::errors::messages::procure_to_pay::arrangement_task_procurement_effective_revision_missing,
    )?;
    let counterparty = if kind == WorkItemType::PurchaseReturnRefund {
        order.supplier_id.to_string()
    } else {
        db.sales_orders()
            .find_by_id(order.sales_order_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::messages::procure_to_pay::enrich_change_lines_with_current_sales_revision_source_sales_order_not_found)?
            .customer_id
            .to_string()
    };
    let owner = responsibility.resolve_return_finance_responsibility(kind, &counterparty, executor).await?;

    let item = WorkItem::new_with_responsibility_key(
        WorkItemId::new(next_id()),
        WorkItemData {
            work_item_type: kind,
            business_object_type: "purchase_order".into(),
            business_object_id: order.base.id.clone(),
            subject_version: revision.clone(),
            owner_role: if kind == WorkItemType::PurchaseReturnRefund {
                "role-cashier"
            } else {
                "role-invoice-clerk"
            }
            .into(),
            owner_organization_id: order.business_org_unit_id.clone(),
            owner_user_id: owner.owner_user_id,
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::High,
            due_at: None,
            reason_code: Some("PURCHASE_RETURN_FINANCE_REQUIRED".into()),
            impact_summary: Some(summary(order, amount)),
        },
        owner.responsibility_key,
    )
    .and_then(|task| task.with_link("sales_order", order.sales_order_id.to_string()))
    .map_err(Error::Logic)?;
    db.work_items().create(&item, executor).await?;
    Ok(())
}

/// 同步财务分配涉及的采购应付子账。供应商结算子账不创建采购待办。
pub async fn sync_return_accounts(
    db: &Database,
    responsibility: &dyn FinanceResponsibilityPort,
    account_ids: Vec<String>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut ids = account_ids;
    ids.sort();
    ids.dedup();

    for id in ids {
        if let Some(account) = db.payable_accounts().find_by_id(&id, executor).await?
            && account.source_type == PayableSourceType::PurchaseOrder
        {
            sync_return_finance(db, responsibility, &account.source_document_id, executor).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    fn amount(value: &str) -> Amount {
        Amount::from_str(value).unwrap()
    }

    #[test]
    fn open_task_bound_to_legacy_sales_revision_waits_until_original_target_is_covered() {
        let legacy = ReturnSettlementDecision {
            idempotency_key: "legacy".into(),
            sales_revision_id: "sales-revision".into(),
            target_gross: amount("100"),
            refund_amount: amount("20"),
            credit_amount: amount("10"),
            supplier_confirmation: "供应商已确认".into(),
        };

        assert_eq!(
            existing_task_amount(amount("0"), amount("130"), "sales-revision", Some(&legacy)),
            amount("30")
        );
        assert_eq!(
            existing_task_amount(amount("0"), amount("100"), "sales-revision", Some(&legacy)),
            amount("0")
        );
        assert_eq!(
            existing_task_amount(amount("40"), amount("130"), "sales-revision", Some(&legacy)),
            amount("40")
        );
        assert_eq!(
            existing_task_amount(amount("0"), amount("130"), "purchase-revision", Some(&legacy)),
            amount("0")
        );
    }
}
