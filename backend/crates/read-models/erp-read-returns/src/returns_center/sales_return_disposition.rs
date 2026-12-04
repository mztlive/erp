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
        self.evaluate_warehouse_disposition(case, lines, actor, &mut view, executor).await?;
        view.can_waive_supplier_recovery = self.can_waive_supplier_recovery(case, actor, executor).await?;
        Ok(view)
    }

    async fn evaluate_warehouse_disposition(
        &self,
        case: &SalesReturnCase,
        lines: &[SalesReturnLine],
        actor: &AuditActor,
        view: &mut SalesReturnDispositionView,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let confirm_credit = case.credit_amount.is_some() && case.has_unposted_warehouse_short_receipt(lines);
        let keep_in_warehouse = case.can_record_keep_in_warehouse();
        if !confirm_credit && !keep_in_warehouse {
            return Ok(());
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
            return Ok(());
        }

        if can_confirm && self.can_view_disposition_sales_order(case, actor, executor).await? {
            view.can_confirm_credit = true;
            view.default_credit_amount = case.short_receipt_credit_amount(lines, None, None).ok();
        }
        if can_keep && !has_active_linked_purchase_return(&self.db, &case.base.id, executor).await? {
            let purchase_ids =
                purchase_return_disposition_purchase_ids(&self.db, case, lines, executor).await?;
            if purchase_ids.is_empty() {
                // 纯既有库存仓发或实收数量为零时无需采购处置，不开放留仓自售按钮。
                view.can_keep_in_warehouse = false;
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
        Ok(())
    }

    async fn can_waive_supplier_recovery(
        &self,
        case: &SalesReturnCase,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        if !case.can_waive_supplier_recovery() {
            return Ok(false);
        }
        let Some(po_id) = case.source_purchase_order_id() else {
            return Ok(false);
        };
        if !allows(
            &self.authorization,
            actor,
            &returns::SALES_RETURN_SALES_RETURN_CASE_WAIVE_SUPPLIER_RECOVERY,
            AccessTarget::Operation,
            executor,
        )
        .await?
        {
            return Ok(false);
        }
        if !allows(
            &self.authorization,
            actor,
            &purchase_order::DETAIL,
            AccessTarget::record(po_id.as_ref())?,
            executor,
        )
        .await?
        {
            return Ok(false);
        }
        Ok(!has_active_linked_purchase_return(&self.db, &case.base.id, executor).await?)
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
    let orders =
        db.purchase_return_orders().find_by_sales_return_case(&SalesReturnCaseId::new(id), executor).await?;
    Ok(any_active_purchase_return(&orders))
}

fn any_active_purchase_return(orders: &[erp_returns::entity::returns::PurchaseReturnOrder]) -> bool {
    orders.iter().any(|order| order.stable.status() != PurchaseReturnStatus::Voided)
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

#[cfg(test)]
mod tests {
    use std::str::FromStr;
    use std::sync::Arc;

    use erp_core::AccountKind;
    use erp_core::common::time::Instant;
    use erp_core::ids::{
        PurchaseOrderId, PurchaseReturnOrderId, SalesOrderId, SalesOrderLineId, SalesReturnLineId,
    };
    use erp_core::money::Quantity;
    use erp_identity::entity::access_control::{ResolvedScope, ScopeClause};
    use erp_identity::entity::authorization::{FactValue, ObjectFacts};
    use erp_identity::testing::{fixed_authorization, unavailable_authorization};
    use erp_procurement::authorization::PurchaseMapping;
    use erp_returns::entity::returns::{
        CaseType, PurchaseReturnOrder, PurchaseReturnOrderData, ResolutionMode, ReturnMode, ReturnRoute,
        SalesReturnCaseData, SalesReturnCaseStatus, SalesReturnLineData,
    };
    use persistence_core::testing::SnapshotExecutor;

    use super::*;

    fn sample_no_physical_case(po_id: Option<&str>, status: SalesReturnCaseStatus) -> SalesReturnCase {
        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Shortage,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "少收无实物".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                return_route: ReturnRoute::NoPhysicalReturn,
                evidence_attachment_ids: Vec::new(),
            },
            "seller-1",
        )
        .unwrap();
        case.set_source_purchase_order(po_id.map(PurchaseOrderId::new));
        case.stable.status = status;
        case
    }

    fn sample_uninspected_line() -> SalesReturnLine {
        SalesReturnLine::new(
            SalesReturnLineId::new("srl-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: None,
                source_fulfillment_line_id: None,
                source_delivery_id: None,
                requested_quantity: Quantity::from_str("2").unwrap(),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: Quantity::from_str("0").unwrap(),
            },
        )
        .unwrap()
    }

    fn sample_purchase_return(status: PurchaseReturnStatus) -> PurchaseReturnOrder {
        let mut order = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pr-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::NoPhysicalReturn,
            },
            "buyer-1",
        )
        .unwrap();
        order.stable.status = status;
        order
    }

    #[tokio::test]
    async fn no_physical_return_bypasses_warehouse_inspection_and_checks_waive_permissions() {
        let client =
            mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1").await.unwrap();
        let db = client.database("sales_return_disposition_test");
        let actor = AuditActor::new("buyer-1".into(), "buyer-1".into(), AccountKind::Admin);
        let lines = vec![sample_uninspected_line()];

        // 1. Ineligible case preconditions fail closed before touching authorization or warehouse inspection.
        let ineligible_service = ReturnsReadService::new(db.clone(), unavailable_authorization());
        for case in [
            sample_no_physical_case(None, SalesReturnCaseStatus::PendingProcurement),
            sample_no_physical_case(Some("po-1"), SalesReturnCaseStatus::PendingFinance),
            {
                let mut waived =
                    sample_no_physical_case(Some("po-1"), SalesReturnCaseStatus::PendingProcurement);
                waived.supplier_recovery_waived_at = Some(Instant::from_unix_secs(1_700_000_100));
                waived
            },
        ] {
            let view = ineligible_service
                .sales_return_disposition(&case, &lines, &actor, &mut SnapshotExecutor::default())
                .await
                .unwrap();
            assert_eq!(view, SalesReturnDispositionView::default());
        }

        // 2. Eligible NoPhysicalReturn without waive permission returns false without touching warehouse inspection.
        let eligible_case = sample_no_physical_case(Some("po-1"), SalesReturnCaseStatus::PendingProcurement);
        let no_perm_auth = fixed_authorization(
            &[purchase_order::DETAIL],
            ResolvedScope {
                role_clauses: vec![ScopeClause { company: true, ..Default::default() }],
                user_limit: None,
            },
            vec![],
            vec![(purchase_order::DETAIL, Arc::new(PurchaseMapping::new("purchase_order").unwrap()))],
        )
        .unwrap();
        let no_perm_view = ReturnsReadService::new(db.clone(), no_perm_auth)
            .sales_return_disposition(&eligible_case, &lines, &actor, &mut SnapshotExecutor::default())
            .await
            .unwrap();
        assert!(!no_perm_view.can_waive_supplier_recovery);
        assert!(!no_perm_view.can_confirm_credit);
        assert!(!no_perm_view.can_keep_in_warehouse);

        // 3. With waive permission but without PO record access, disposition returns false cleanly.
        let po_denied_auth = fixed_authorization(
            &[returns::SALES_RETURN_SALES_RETURN_CASE_WAIVE_SUPPLIER_RECOVERY, purchase_order::DETAIL],
            ResolvedScope {
                role_clauses: vec![ScopeClause { self_owned: true, ..Default::default() }],
                user_limit: None,
            },
            vec![ObjectFacts {
                resource: "purchase_order".into(),
                id: "po-1".into(),
                version: "1".into(),
                owner_id: FactValue::Known(Some("other-buyer".into())),
                org_unit_id: FactValue::Known(Some("org-1".into())),
                history_participants: FactValue::Known(BTreeSet::new()),
                ..Default::default()
            }],
            vec![(purchase_order::DETAIL, Arc::new(PurchaseMapping::new("purchase_order").unwrap()))],
        )
        .unwrap();
        let po_denied_view = ReturnsReadService::new(db, po_denied_auth)
            .sales_return_disposition(&eligible_case, &lines, &actor, &mut SnapshotExecutor::default())
            .await
            .unwrap();
        assert!(!po_denied_view.can_waive_supplier_recovery);
    }

    #[test]
    fn any_active_purchase_return_ignores_voided_orders_only() {
        assert!(!any_active_purchase_return(&[]));
        assert!(!any_active_purchase_return(&[sample_purchase_return(PurchaseReturnStatus::Voided)]));
        assert!(any_active_purchase_return(&[
            sample_purchase_return(PurchaseReturnStatus::Voided),
            sample_purchase_return(PurchaseReturnStatus::Draft),
        ]));
        assert!(any_active_purchase_return(&[sample_purchase_return(PurchaseReturnStatus::Completed)]));
    }
}
