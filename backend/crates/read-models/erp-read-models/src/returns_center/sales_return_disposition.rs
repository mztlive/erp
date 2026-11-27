//! 仓储退货处置资格、验收与采购来源事实。

use std::collections::{BTreeSet, HashSet};

use application_core::AuditActor;
use erp_core::ids::SalesReturnCaseId;
use erp_identity::{AccessTarget, AuthorizationService, Permission};
use erp_permissions::{purchase_order, returns, sales_order};
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_returns::entity::returns::{PurchaseReturnStatus, SalesReturnCase, SalesReturnLine};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use super::ReturnsReadService;
use super::dto::SalesReturnDispositionView;
use crate::Result;

const CASE: &str = "sales_return_case";

impl ReturnsReadService {
    pub(super) async fn sales_return_disposition(
        &self,
        case: &SalesReturnCase,
        lines: &[SalesReturnLine],
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnDispositionView> {
        let mut view = SalesReturnDispositionView::default();
        let confirm_credit = case.credit_amount.is_some() && case.has_unposted_warehouse_short_receipt(lines);
        let keep_in_warehouse = case.can_record_keep_in_warehouse();
        if !confirm_credit && !keep_in_warehouse {
            return Ok(view);
        }

        let can_confirm = confirm_credit
            && allows(
                &self.authorization,
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_COMPLETE,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        let can_keep = keep_in_warehouse
            && allows(
                &self.authorization,
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_KEEP_IN_WAREHOUSE,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        if (!can_confirm && !can_keep)
            || !warehouse_inspection_complete(&self.db, &case.base.id, lines, executor).await?
        {
            return Ok(view);
        }

        if can_confirm && self.can_view_disposition_sales_order(case, actor, executor).await? {
            view.can_confirm_credit = true;
            view.default_credit_amount = case.short_receipt_credit_amount(lines, None, None).ok();
        }
        if can_keep && !has_active_linked_purchase_return(&self.db, &case.base.id, executor).await? {
            let purchase_ids =
                purchase_return_disposition_purchase_ids(&self.db, case, lines, executor).await?;
            if purchase_ids.is_empty() {
                view.can_keep_in_warehouse =
                    self.can_view_disposition_sales_order(case, actor, executor).await?;
            } else {
                view.can_keep_in_warehouse = true;
                for purchase_id in purchase_ids {
                    if !allows(
                        &self.authorization,
                        actor,
                        &purchase_order::DETAIL,
                        AccessTarget::record(&purchase_id)?,
                        executor,
                    )
                    .await?
                    {
                        view.can_keep_in_warehouse = false;
                        break;
                    }
                }
            }
        }
        Ok(view)
    }

    async fn can_view_disposition_sales_order(
        &self,
        case: &SalesReturnCase,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        allows(
            &self.authorization,
            actor,
            &sales_order::DETAIL,
            AccessTarget::record(case.sales_order_id.as_ref())?,
            executor,
        )
        .await
    }
}

async fn allows(
    authorization: &AuthorizationService,
    actor: &AuditActor,
    permission: &Permission,
    target: AccessTarget,
    executor: &mut dyn Executor,
) -> Result<bool> {
    match authorization.require(actor, permission, target, executor).await {
        Ok(()) => Ok(true),
        Err(erp_identity::Error::Forbidden(_) | erp_identity::Error::NotFound(_)) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// 检查全部明细已验收且没有尚未完成的仓储验收待办。
pub async fn warehouse_inspection_complete(
    db: &Database,
    id: &str,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<bool> {
    Ok(!lines.is_empty()
        && lines.iter().all(SalesReturnLine::is_warehouse_inspected)
        && db
            .work_items()
            .list_open_by_link(WorkItemType::SalesReturnWarehouseInspection, CASE, id, executor)
            .await?
            .is_empty())
}

/// 非作废采购退货单占用其关联售后单的采购处置。
pub async fn has_active_linked_purchase_return(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    Ok(db
        .purchase_return_orders()
        .find_by_sales_return_case(&SalesReturnCaseId::new(id), executor)
        .await?
        .iter()
        .any(|order| order.stable.status() != PurchaseReturnStatus::Voided))
}

/// 汇总留仓处置需逐单授权的采购来源，保留已派发待办的来源。
pub async fn purchase_return_disposition_purchase_ids(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<BTreeSet<String>> {
    let tasks = db
        .work_items()
        .list_open_by_link(WorkItemType::PurchaseReturnArrange, CASE, &case.base.id, executor)
        .await?;
    let targets = purchase_return_arrange_targets(db, case, lines, executor).await?;
    Ok(targets
        .into_iter()
        .map(|order| order.base.id)
        .chain(tasks.into_iter().map(|task| task.business_object_id))
        .collect())
}

/// 找出受已验收退货明细影响的采购单。
pub async fn purchase_return_arrange_targets(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseOrder>> {
    let return_so_lines: HashSet<&str> = lines
        .iter()
        .filter(|line| line.received_quantity.is_some_and(|qty| !qty.to_decimal().is_zero()))
        .map(|line| line.sales_order_line_id.as_ref())
        .collect();
    if return_so_lines.is_empty() {
        return Ok(Vec::new());
    }

    let sources = db.purchase_order().coverage_sources(&case.sales_order_id, executor).await?;
    let sales_revision_line_ids: Vec<String> =
        sources.allocations.iter().map(|row| row.sales_order_revision_line_id.to_string()).collect();
    let related_sales_revisions: HashSet<String> = db
        .sales_order_revision_lines()
        .list_active_by_ids(&sales_revision_line_ids, executor)
        .await?
        .into_iter()
        .filter(|row| return_so_lines.contains(row.sales_order_line_id.as_ref()))
        .map(|row| row.base.id)
        .collect();
    let purchase_line_ids: HashSet<&str> = sources
        .allocations
        .iter()
        .filter(|row| {
            !row.allocated_quantity.to_decimal().is_zero()
                && related_sales_revisions.contains(row.sales_order_revision_line_id.as_ref())
        })
        .map(|row| row.purchase_order_revision_line_id.as_ref())
        .collect();
    let purchase_revisions: HashSet<&str> = sources
        .purchase_revision_lines
        .iter()
        .filter(|line| {
            purchase_line_ids.contains(line.base.id.as_str())
                || line.sales_order_line_id.as_deref().is_some_and(|id| return_so_lines.contains(id))
        })
        .map(|line| line.purchase_order_revision_id.as_ref())
        .collect();
    let targets = sources
        .purchase_orders
        .into_iter()
        .filter(|po| {
            po.stable.current_revision_id.as_deref().is_some_and(|id| purchase_revisions.contains(id))
        })
        .collect();
    Ok(targets)
}
