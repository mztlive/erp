//! 无实物售后免向供应商追偿与执行态采购异常退回命令。

mod notification;

use application_core::{AuditActor, CommandReceipt};
use erp_audit::AuditActorLogs;
use erp_audit::execution::{MongoAuditAttemptSink, finish_attempt, persist_log};
use erp_core::common::time::Instant;
use erp_core::ids::SalesReturnCaseId;
use erp_core::validation::{normalize_optional_text, normalize_required_text};
use erp_identity::AccessTarget;
use erp_permissions::{purchase_order, returns};
use erp_returns::dto::{
    ProcurementReturnSalesReturnCaseRequest, SalesReturnCaseView, WaiveSupplierRecoveryRequest,
};
use erp_returns::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnStatus, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::purchase_return::has_active_linked_purchase_return;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::{WorkItem, WorkItemType};
use erp_workflow::repository::prelude::*;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsProcess;
use super::return_closure::{guard_sales_order, sync_sales_return_finance};
use super::return_tasks::{close_procurement_returned_tasks, complete_sales_return_tasks};
use super::sales_return_commands::{attempt_context, load_case_and_lines};
use super::sales_return_execution::{
    has_sales_order_detail_access, sync_sales_order_acceptance_after_return_change,
};
use crate::errors::messages::reverse_flow::{
    PURCHASE_RETURN_REQUIRES_ORDER, RECOVERY_WAIVER_WITHOUT_PURCHASE_ORDER,
};
use crate::{Error, Result};

const CASE: &str = "sales_return_case";
const WAIVE_SUPPLIER_RECOVERY: &str = "sales_return_case.waive_supplier_recovery";
const PROCUREMENT_RETURN: &str = "sales_return_case.procurement_return";

impl ReturnsProcess {
    /// 确认无实物退回售后单免向供应商追偿（内部承担），关闭采购安排待办并推进销售侧闭环。
    pub async fn waive_supplier_recovery(
        &self,
        id: &str,
        mut req: WaiveSupplierRecoveryRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        req.note = normalize_optional_text(req.note, "免追偿说明", 512)?;
        let command = waive_recovery_receipt(id, &req, actor)?;
        let context = attempt_context(actor, WAIVE_SUPPLIER_RECOVERY, id, Some(command.id().to_owned()))?;
        let process = self.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        let result = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { process.waive_recovery(&id, req, &actor, &command, executor).await })
            })
            .await;
        finish_attempt(result, &context, &MongoAuditAttemptSink::new(&self.db)).await
    }

    /// 采购负责人凭开放直退或补发执行待办将未产生履约/财务副作用的售后单退回给销售。
    pub async fn procurement_return_sales_return_case(
        &self,
        id: &str,
        mut req: ProcurementReturnSalesReturnCaseRequest,
        actor: &AuditActor,
        notifications: &erp_notification::NotificationService,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        req.reason = normalize_required_text(
            req.reason,
            crate::errors::messages::reverse_flow::PROCUREMENT_REASON_REQUIRED,
            512,
            crate::errors::messages::reverse_flow::PROCUREMENT_REASON_DISALLOWED,
        )?;
        let command = procurement_return_receipt(id, &req, actor)?;
        let context = attempt_context(actor, PROCUREMENT_RETURN, id, Some(command.id().to_owned()))?;
        let process = self.clone();
        let id = id.to_owned();
        let command_actor = actor.clone();
        let result = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    process.procurement_return(&id, req, &command_actor, &command, executor).await
                })
            })
            .await;
        let view = finish_attempt(result, &context, &MongoAuditAttemptSink::new(&self.db)).await?;
        notification::notify_procurement_return(&self.db, notifications, &view, actor).await;
        Ok(view)
    }

    async fn waive_recovery(
        &self,
        id: &str,
        req: WaiveSupplierRecoveryRequest,
        actor: &AuditActor,
        command: &CommandReceipt,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseView> {
        self.rbac
            .identity
            .require(
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_WAIVE_SUPPLIER_RECOVERY,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        let mut case = self
            .db
            .sales_return_cases()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::errors::messages::reverse_flow::return_handle_failed)?;
        let can_view_sales_order =
            has_sales_order_detail_access(&self.rbac, actor, case.sales_order_id.as_ref(), executor).await?;
        self.authorize_case_po_or_reject(
            actor,
            case.source_purchase_order_id().map(|po_id| po_id.as_ref()),
            can_view_sales_order,
            RECOVERY_WAIVER_WITHOUT_PURCHASE_ORDER,
            executor,
        )
        .await?;

        let receipts = ReturnsCommandReceiptService::new(self.db.clone());
        if let Some(committed_id) = receipts.committed_resource_id(command, executor).await? {
            return self.return_command_view(&committed_id, can_view_sales_order, executor).await;
        }
        case.ensure_mutable_version(req.expected_version)
            .map_err(|err| Error::ConflictError(err.to_string()))?;
        if has_active_linked_purchase_return(&self.db, id, executor).await? {
            return Err(crate::errors::messages::reverse_flow::void_purchase_return_disallowed());
        }
        case.confirm_waive_supplier_recovery(Instant::now(), actor.id(), req.note)
            .map_err(|err| Error::BusinessLogicError(err.to_string()))?;
        if case.credit_posted_at.is_some() {
            case.stable.status = SalesReturnCaseStatus::PendingFinance;
        }
        self.db.sales_return_cases().update(&mut case, executor).await?;
        complete_sales_return_tasks(&self.db, WorkItemType::PurchaseReturnArrange, id, actor.id(), executor)
            .await?;
        let audit = actor
            .clone()
            .resource_log(WAIVE_SUPPLIER_RECOVERY, CASE, id.to_owned())?
            .with_command_id(Some(command.id().to_owned()))?;
        persist_log(&self.db, &audit, executor).await?;
        sync_sales_return_finance(&self.db, &case.sales_order_id, actor, executor).await?;
        receipts.save_resource(command, id.to_owned(), audit.base.id, executor).await?;
        self.return_command_view(id, can_view_sales_order, executor).await
    }

    async fn procurement_return(
        &self,
        id: &str,
        req: ProcurementReturnSalesReturnCaseRequest,
        actor: &AuditActor,
        command: &CommandReceipt,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseView> {
        self.rbac
            .identity
            .require(
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_PROCUREMENT_RETURN,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        let (mut case, lines) = load_case_and_lines(&self.db, id, executor).await?;
        let direct_tasks =
            self.list_open_case_tasks(WorkItemType::PurchaseDirectReturn, id, executor).await?;
        let can_view_sales_order =
            has_sales_order_detail_access(&self.rbac, actor, case.sales_order_id.as_ref(), executor).await?;
        let po_id = case
            .source_purchase_order_id()
            .map(|po_id| po_id.as_ref())
            .or_else(|| direct_tasks.first().map(|task| task.business_object_id.as_str()));
        self.authorize_case_po_or_reject(
            actor,
            po_id,
            can_view_sales_order,
            PURCHASE_RETURN_REQUIRES_ORDER,
            executor,
        )
        .await?;

        let receipts = ReturnsCommandReceiptService::new(self.db.clone());
        if let Some(committed_id) = receipts.committed_resource_id(command, executor).await? {
            return self.return_command_view(&committed_id, can_view_sales_order, executor).await;
        }
        case.ensure_mutable_version(req.expected_version)
            .map_err(|err| Error::ConflictError(err.to_string()))?;

        let reship_tasks =
            self.list_open_case_tasks(WorkItemType::SalesReturnReshipExecution, id, executor).await?;
        let inspection_tasks =
            self.list_open_case_tasks(WorkItemType::SalesReturnWarehouseInspection, id, executor).await?;
        ensure_procurement_return_task_ownership(
            actor.id(),
            &direct_tasks,
            &reship_tasks,
            &inspection_tasks,
        )?;
        let linked_purchase_returns = self
            .db
            .purchase_return_orders()
            .find_by_sales_return_case(&SalesReturnCaseId::new(id), executor)
            .await?;
        ensure_procurement_return_case_clean(&case, &lines, &linked_purchase_returns)?;

        self.apply_procurement_return(id, &mut case, &req.reason, actor, command, &receipts, executor)
            .await?;
        self.return_command_view(id, can_view_sales_order, executor).await
    }

    async fn authorize_case_po_or_reject(
        &self,
        actor: &AuditActor,
        po_id: Option<&str>,
        can_view_sales_order: bool,
        missing_po_message: &str,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let Some(po_id) = po_id else {
            if !can_view_sales_order {
                return Err(crate::errors::messages::reverse_flow::handle_forbidden());
            }
            return Err(Error::BusinessLogicError(missing_po_message.into()));
        };
        self.rbac
            .identity
            .require(actor, &purchase_order::DETAIL, AccessTarget::record(po_id)?, executor)
            .await?;
        Ok(())
    }

    async fn list_open_case_tasks(
        &self,
        kind: WorkItemType,
        case_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<WorkItem>> {
        Ok(self.db.work_items().list_open_by_link(kind, CASE, case_id, executor).await?)
    }

    #[allow(clippy::too_many_arguments)]
    async fn apply_procurement_return(
        &self,
        id: &str,
        case: &mut SalesReturnCase,
        reason: &str,
        actor: &AuditActor,
        command: &CommandReceipt,
        receipts: &ReturnsCommandReceiptService,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        guard_sales_order(&self.db, &case.sales_order_id, actor.id(), executor).await?;
        close_procurement_returned_tasks(&self.db, id, actor.id(), reason, executor).await?;
        case.return_by_procurement(actor.id(), reason)
            .map_err(|err| Error::BusinessLogicError(err.to_string()))?;
        self.db.sales_return_cases().update(case, executor).await?;
        sync_sales_order_acceptance_after_return_change(
            &self.db,
            &self.rbac,
            &case.sales_order_id,
            actor.id(),
            true,
            executor,
        )
        .await?;
        let audit = actor
            .clone()
            .resource_log_with_message(PROCUREMENT_RETURN, CASE, id.to_owned(), Some(reason.to_owned()))?
            .with_command_id(Some(command.id().to_owned()))?;
        persist_log(&self.db, &audit, executor).await?;
        receipts.save_resource(command, id.to_owned(), audit.base.id, executor).await?;
        Ok(())
    }
}

fn ensure_procurement_return_task_ownership(
    actor_id: &str,
    direct_tasks: &[WorkItem],
    reship_tasks: &[WorkItem],
    inspection_tasks: &[WorkItem],
) -> Result<()> {
    let open_tasks: Vec<&WorkItem> = direct_tasks.iter().chain(reship_tasks.iter()).collect();
    if open_tasks.is_empty() {
        return Err(crate::errors::messages::reverse_flow::procurement_work_item_blocked());
    }
    if !open_tasks.iter().any(|task| task.owner_user_id.as_deref() == Some(actor_id)) {
        return Err(crate::errors::messages::reverse_flow::procurement_work_item_forbidden());
    }
    if !inspection_tasks.is_empty() {
        return Err(crate::errors::messages::reverse_flow::acceptance_work_item_incomplete());
    }
    if open_tasks.iter().any(|task| task.owner_user_id.as_deref() != Some(actor_id)) {
        return Err(crate::errors::messages::reverse_flow::handler_handle_disallowed());
    }
    Ok(())
}

fn ensure_procurement_return_case_clean(
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    linked_purchase_returns: &[PurchaseReturnOrder],
) -> Result<()> {
    if case.credit_posted_at.is_some()
        || case.credit_posted_amount.is_some()
        || case.keep_in_warehouse_confirmed_at.is_some()
        || case.supplier_recovery_waived_at.is_some()
    {
        return Err(crate::errors::messages::reverse_flow::procurement_disallowed());
    }
    if lines
        .iter()
        .any(|line| line.received_quantity.is_some() || !line.reshipped_quantity.to_decimal().is_zero())
    {
        return Err(crate::errors::messages::reverse_flow::line_acceptance_disallowed());
    }
    if linked_purchase_returns.iter().any(|order| {
        !matches!(order.stable.status(), PurchaseReturnStatus::Voided | PurchaseReturnStatus::Rejected)
    }) {
        return Err(crate::errors::messages::reverse_flow::void_purchase_return_procurement_disallowed());
    }
    Ok(())
}

fn waive_recovery_receipt(
    id: &str,
    req: &WaiveSupplierRecoveryRequest,
    actor: &AuditActor,
) -> Result<CommandReceipt> {
    let key = normalize_idempotency_key(&req.idempotency_key)?;
    Ok(CommandReceipt::from_resource_parts(
        "src-waive-recovery-",
        actor.id(),
        WAIVE_SUPPLIER_RECOVERY,
        CASE,
        id,
        key.as_str(),
        [req.expected_version.to_string(), req.note.clone().unwrap_or_default()],
    )?)
}

fn procurement_return_receipt(
    id: &str,
    req: &ProcurementReturnSalesReturnCaseRequest,
    actor: &AuditActor,
) -> Result<CommandReceipt> {
    let key = normalize_idempotency_key(&req.idempotency_key)?;
    Ok(CommandReceipt::from_resource_parts(
        "src-procurement-return-",
        actor.id(),
        PROCUREMENT_RETURN,
        CASE,
        id,
        key.as_str(),
        [req.expected_version.to_string(), req.reason.clone()],
    )?)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::AccountKind;
    use erp_core::ids::{
        PurchaseOrderId, PurchaseReturnOrderId, SalesOrderId, SalesOrderLineId, SalesReturnLineId, WorkItemId,
    };
    use erp_core::money::Quantity;
    use erp_returns::entity::command_receipt::ReturnsCommandReceipt;
    use erp_returns::entity::returns::{
        CaseType, PurchaseReturnOrderData, ResolutionMode, ReturnMode, ReturnRoute, SalesReturnCaseData,
        SalesReturnLineData,
    };
    use erp_workflow::entity::work_item::{AssignmentSource, WorkItemData, WorkItemPriority};

    use super::*;

    fn make_case(
        resolution_mode: ResolutionMode,
        return_route: ReturnRoute,
        status: SalesReturnCaseStatus,
    ) -> SalesReturnCase {
        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode,
                return_route,
                reason: "质量问题".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                evidence_attachment_ids: vec![],
            },
            "sales-1",
        )
        .unwrap();
        case.set_source_purchase_order(Some(PurchaseOrderId::new("po-1")));
        case.stable.status = status;
        case
    }

    fn make_line() -> SalesReturnLine {
        SalesReturnLine::new(
            SalesReturnLineId::new("srl-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: Some("DELIVERY".into()),
                source_fulfillment_line_id: Some("dl-1".into()),
                source_delivery_id: Some("del-1".into()),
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

    fn make_task(kind: WorkItemType, owner: &str, key: &str) -> WorkItem {
        let responsibility_key = match kind {
            WorkItemType::PurchaseDirectReturn => format!("purchase_direct_return:src-1:{key}"),
            WorkItemType::SalesReturnReshipExecution => format!("sales_return_reship_execution:src-1:{key}"),
            WorkItemType::SalesReturnWarehouseInspection => {
                format!("sales_return_warehouse_inspection:src-1:{key}")
            },
            _ => key.to_owned(),
        };
        let task = WorkItem::new_with_responsibility_key(
            WorkItemId::new(format!("wi-{key}")),
            WorkItemData {
                work_item_type: kind,
                business_object_type: if kind == WorkItemType::PurchaseDirectReturn {
                    "purchase_order".into()
                } else {
                    "sales_order".into()
                },
                business_object_id: if kind == WorkItemType::PurchaseDirectReturn {
                    "po-1".into()
                } else {
                    "so-1".into()
                },
                subject_version: "1".into(),
                owner_role: "role-procurement".into(),
                owner_organization_id: "org-1".into(),
                owner_user_id: owner.into(),
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: None,
                impact_summary: None,
            },
            responsibility_key,
        )
        .unwrap();
        let task = if kind == WorkItemType::PurchaseDirectReturn {
            task.with_link("purchase_order", "po-1").unwrap()
        } else {
            task.with_link("sales_order", "so-1").unwrap()
        };
        task.with_link("sales_return_case", "src-1").unwrap()
    }

    fn make_pr(status: PurchaseReturnStatus) -> PurchaseReturnOrder {
        let mut order = PurchaseReturnOrder::new(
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
        order.stable.status = status;
        order
    }

    #[test]
    fn waive_recovery_receipt_replays_same_payload_and_rejects_diff() {
        let actor = AuditActor::new("buyer-1".into(), "采购".into(), AccountKind::Admin);
        let req = WaiveSupplierRecoveryRequest {
            expected_version: 2,
            note: Some("供应商不赔付，内部承担".into()),
            idempotency_key: " waive-1 ".into(),
        };
        let command = waive_recovery_receipt("src-1", &req, &actor).unwrap();
        let persisted = ReturnsCommandReceipt::resource(&command, "src-1".into(), "audit-1".into()).unwrap();

        let same = WaiveSupplierRecoveryRequest { idempotency_key: "waive-1".into(), ..req.clone() };
        assert_eq!(
            persisted.resource_id(&waive_recovery_receipt("src-1", &same, &actor).unwrap()).unwrap(),
            "src-1"
        );

        let diff_note = WaiveSupplierRecoveryRequest { note: Some("其他说明".into()), ..same };
        let changed = waive_recovery_receipt("src-1", &diff_note, &actor).unwrap();
        assert!(matches!(persisted.resource_id(&changed), Err(erp_returns::Error::ConflictError(_))));
    }

    #[test]
    fn procurement_return_receipt_replays_same_payload_and_rejects_diff() {
        let actor = AuditActor::new("buyer-1".into(), "采购".into(), AccountKind::Admin);
        let req = ProcurementReturnSalesReturnCaseRequest {
            expected_version: 3,
            reason: "供应商拒收直退".into(),
            idempotency_key: " pr-ret-1 ".into(),
        };
        let command = procurement_return_receipt("src-1", &req, &actor).unwrap();
        let persisted = ReturnsCommandReceipt::resource(&command, "src-1".into(), "audit-1".into()).unwrap();

        let same =
            ProcurementReturnSalesReturnCaseRequest { idempotency_key: "pr-ret-1".into(), ..req.clone() };
        assert_eq!(
            persisted.resource_id(&procurement_return_receipt("src-1", &same, &actor).unwrap()).unwrap(),
            "src-1"
        );

        let diff_reason = ProcurementReturnSalesReturnCaseRequest { reason: "断货".into(), ..same };
        let changed = procurement_return_receipt("src-1", &diff_reason, &actor).unwrap();
        assert!(matches!(persisted.resource_id(&changed), Err(erp_returns::Error::ConflictError(_))));
    }

    #[test]
    fn procurement_return_task_ownership_guards_enforce_owner_inspection_and_other_tasks() {
        let mine = make_task(WorkItemType::PurchaseDirectReturn, "buyer-1", "k1");
        let other = make_task(WorkItemType::SalesReturnReshipExecution, "buyer-2", "k2");
        let inspect = make_task(WorkItemType::SalesReturnWarehouseInspection, "wh-1", "k3");

        assert!(matches!(
            ensure_procurement_return_task_ownership("buyer-1", &[], &[], &[]),
            Err(Error::BusinessLogicError(_))
        ));
        assert!(matches!(
            ensure_procurement_return_task_ownership("buyer-1", std::slice::from_ref(&other), &[], &[]),
            Err(Error::Forbidden(_))
        ));
        assert!(matches!(
            ensure_procurement_return_task_ownership("buyer-1", std::slice::from_ref(&mine), &[], &[inspect]),
            Err(Error::BusinessLogicError(_))
        ));
        assert!(matches!(
            ensure_procurement_return_task_ownership("buyer-1", std::slice::from_ref(&mine), &[other], &[]),
            Err(Error::BusinessLogicError(_))
        ));
        assert!(ensure_procurement_return_task_ownership("buyer-1", &[mine], &[], &[]).is_ok());
    }

    #[test]
    fn procurement_return_case_clean_guards_enforce_no_side_effects_or_active_prs() {
        let base_case = make_case(
            ResolutionMode::ReturnRefund,
            ReturnRoute::DirectToSupplier,
            SalesReturnCaseStatus::PendingProcurement,
        );
        let base_line = make_line();

        assert!(
            ensure_procurement_return_case_clean(&base_case, std::slice::from_ref(&base_line), &[]).is_ok()
        );
        assert!(
            ensure_procurement_return_case_clean(
                &base_case,
                std::slice::from_ref(&base_line),
                &[make_pr(PurchaseReturnStatus::Voided), make_pr(PurchaseReturnStatus::Rejected)],
            )
            .is_ok()
        );

        let mut posted = base_case.clone();
        posted.credit_posted_at = Some(Instant::from_unix_secs(1_700_000_000));
        assert!(matches!(
            ensure_procurement_return_case_clean(&posted, std::slice::from_ref(&base_line), &[]),
            Err(Error::BusinessLogicError(_))
        ));

        let mut waived = base_case.clone();
        waived.supplier_recovery_waived_at = Some(Instant::from_unix_secs(1_700_000_000));
        assert!(matches!(
            ensure_procurement_return_case_clean(&waived, std::slice::from_ref(&base_line), &[]),
            Err(Error::BusinessLogicError(_))
        ));

        let mut received_line = base_line.clone();
        received_line.received_quantity = Some(Quantity::from_str("1").unwrap());
        assert!(matches!(
            ensure_procurement_return_case_clean(&base_case, &[received_line], &[]),
            Err(Error::BusinessLogicError(_))
        ));

        let mut reshipped_line = base_line.clone();
        reshipped_line.reshipped_quantity = Quantity::from_str("1").unwrap();
        assert!(matches!(
            ensure_procurement_return_case_clean(&base_case, &[reshipped_line], &[]),
            Err(Error::BusinessLogicError(_))
        ));

        for blocking in [
            PurchaseReturnStatus::Draft,
            PurchaseReturnStatus::InApproval,
            PurchaseReturnStatus::PendingExecution,
            PurchaseReturnStatus::Returned,
            PurchaseReturnStatus::Completed,
        ] {
            assert!(
                matches!(
                    ensure_procurement_return_case_clean(
                        &base_case,
                        std::slice::from_ref(&base_line),
                        &[make_pr(blocking)]
                    ),
                    Err(Error::BusinessLogicError(_))
                ),
                "{blocking:?}"
            );
        }
    }
}
