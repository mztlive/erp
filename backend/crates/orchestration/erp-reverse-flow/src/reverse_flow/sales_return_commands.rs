//! 仓储退货验收后的红字核定与留仓处置命令。

use application_core::{AuditActor, CommandReceipt};
use erp_audit::execution::{MongoAuditAttemptSink, finish_attempt, persist_log};
use erp_audit::{AuditActorLogs, BusinessEventContext, registered_action};
use erp_core::common::time::Instant;
use erp_core::ids::SalesReturnCaseId;
use erp_core::validation::normalize_optional_text;
use erp_identity::AccessTarget;
use erp_permissions::{purchase_order, returns, sales_order};
use erp_read_returns::returns_center::enrich_sales_return_case_views;
use erp_read_returns::returns_center::sales_return_disposition::{
    purchase_return_arrange_targets, purchase_return_disposition_purchase_ids, warehouse_inspection_complete,
};
use erp_returns::dto::{
    ConfirmSalesReturnCreditRequest, KeepSalesReturnInWarehouseRequest, SalesReturnCaseView,
};
use erp_returns::entity::returns::{SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::purchase_return::has_active_linked_purchase_return;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsProcess;
use super::return_closure::sync_sales_return_finance;
use super::return_posting::{post_sales_credit, sync_posted_sales_credit};
use super::return_tasks::{assign_purchase_return_arrange_tasks, complete_sales_return_tasks};
use super::sales_return_execution::has_sales_order_detail_access;
use crate::{Error, Result};

const CASE: &str = "sales_return_case";
const KEEP_IN_WAREHOUSE: &str = "sales_return_case.keep_in_warehouse";
const CONFIRM_CREDIT: &str = "sales_return_case.confirm_credit";

impl ReturnsProcess {
    /// 确认已验收入仓的货品留仓自售，并在同事务完成关联采购安排和结案检查。
    pub async fn keep_sales_return_in_warehouse(
        &self,
        id: &str,
        req: KeepSalesReturnInWarehouseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        let context = attempt_context(actor, KEEP_IN_WAREHOUSE, id, None)?;
        let process = self.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        let result = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { process.keep_in_warehouse(&id, req, &actor, executor).await })
            })
            .await;
        finish_attempt(result, &context, &MongoAuditAttemptSink::new(&self.db)).await
    }

    /// 核定仓库少收产生的红字额。授权、过账、待办、结案、审计和命令回执在同一事务提交。
    pub async fn confirm_sales_return_credit(
        &self,
        id: &str,
        mut req: ConfirmSalesReturnCreditRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        req.adjustment_reason = normalize_optional_text(req.adjustment_reason, "金额调整说明", 500)?;
        let command = credit_receipt(id, &req, actor)?;
        let context = attempt_context(actor, CONFIRM_CREDIT, id, Some(command.id().to_owned()))?;
        let process = self.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        let result = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { process.confirm_credit(&id, req, &actor, &command, executor).await })
            })
            .await;
        finish_attempt(result, &context, &MongoAuditAttemptSink::new(&self.db)).await
    }

    async fn keep_in_warehouse(
        &self,
        id: &str,
        req: KeepSalesReturnInWarehouseRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseView> {
        self.rbac
            .identity
            .require(
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_KEEP_IN_WAREHOUSE,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        let (mut case, lines) = load_case_and_lines(&self.db, id, executor).await?;
        let purchase_ids =
            purchase_return_disposition_purchase_ids(&self.db, &case, &lines, executor).await?;
        let can_view_sales_order =
            has_sales_order_detail_access(&self.rbac, actor, case.sales_order_id.as_ref(), executor).await?;
        if purchase_ids.is_empty() && !can_view_sales_order {
            return Err(crate::errors::messages::reverse_flow::handle_forbidden());
        }
        for purchase_id in &purchase_ids {
            self.rbac
                .identity
                .require(actor, &purchase_order::DETAIL, AccessTarget::record(purchase_id)?, executor)
                .await?;
        }
        if case.keep_in_warehouse_confirmed_at.is_some() {
            return self.return_command_view(id, can_view_sales_order, executor).await;
        }
        if purchase_ids.is_empty() {
            return Err(crate::errors::messages::reverse_flow::return_purchase_order_blocked());
        }

        ensure_inspected(&self.db, id, &lines, executor).await?;
        if has_active_linked_purchase_return(&self.db, id, executor).await? {
            return Err(
                crate::errors::messages::reverse_flow::keep_in_warehouse_void_purchase_return_disallowed(),
            );
        }
        case.confirm_keep_in_warehouse(Instant::now(), actor.id(), req.note)
            .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
        if case.credit_posted_at.is_some() {
            case.stable.status = SalesReturnCaseStatus::PendingFinance;
        }
        self.db.sales_return_cases().update(&mut case, executor).await?;
        complete_sales_return_tasks(&self.db, WorkItemType::PurchaseReturnArrange, id, actor.id(), executor)
            .await?;
        let audit = actor.clone().resource_log(KEEP_IN_WAREHOUSE, CASE, id.to_owned())?;
        persist_log(&self.db, &audit, executor).await?;
        sync_sales_return_finance(&self.db, &case.sales_order_id, actor, executor).await?;
        self.return_command_view(id, can_view_sales_order, executor).await
    }

    async fn confirm_credit(
        &self,
        id: &str,
        req: ConfirmSalesReturnCreditRequest,
        actor: &AuditActor,
        command: &CommandReceipt,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseView> {
        self.rbac
            .identity
            .require(
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_COMPLETE,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        let (mut case, lines) = load_case_and_lines(&self.db, id, executor).await?;
        self.rbac
            .identity
            .require(
                actor,
                &sales_order::DETAIL,
                AccessTarget::record(case.sales_order_id.as_ref())?,
                executor,
            )
            .await?;
        let receipts = ReturnsCommandReceiptService::new(self.db.clone());
        if let Some(committed_id) = receipts.committed_resource_id(command, executor).await? {
            return self.return_command_view(&committed_id, true, executor).await;
        }

        ensure_inspected(&self.db, id, &lines, executor).await?;
        let credit = case
            .short_receipt_credit_amount(&lines, req.credit_amount, req.adjustment_reason.as_deref())
            .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
        post_sales_credit(&self.db, &mut case, credit, actor, executor).await?;
        case.record_credit_posting_adjustment(req.adjustment_reason)?;

        let has_procurement_targets = case.keep_in_warehouse_confirmed_at.is_none()
            && !purchase_return_arrange_targets(&self.db, &case, &lines, executor).await?.is_empty();
        case.stable.status = derive_confirm_credit_status(
            case.keep_in_warehouse_confirmed_at.is_some(),
            has_procurement_targets,
        );
        case.stable.touch(actor.id());
        self.db.sales_return_cases().update(&mut case, executor).await?;
        if case.stable.status() == SalesReturnCaseStatus::PendingProcurement {
            assign_purchase_return_arrange_tasks(&self.db, &case, &lines, executor).await?;
        }

        let audit = actor
            .clone()
            .resource_log(CONFIRM_CREDIT, CASE, id.to_owned())?
            .with_command_id(Some(command.id().to_owned()))?;
        persist_log(&self.db, &audit, executor).await?;
        sync_posted_sales_credit(&self.db, &self.rbac, &case, actor, executor).await?;
        receipts.save_resource(command, id.to_owned(), audit.base.id, executor).await?;
        self.return_command_view(id, true, executor).await
    }

    pub(super) async fn return_command_view(
        &self,
        id: &str,
        can_view_sales_order: bool,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseView> {
        let mut view = self.domain().load_sales_return_case_view(id, executor).await?;
        view.can_view_sales_order = can_view_sales_order;
        enrich_sales_return_case_views(&self.db, std::slice::from_mut(&mut view), executor).await?;
        Ok(view)
    }
}

pub(super) async fn load_case_and_lines(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<(SalesReturnCase, Vec<SalesReturnLine>)> {
    let case = db
        .sales_return_cases()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::return_handle_failed)?;
    let lines = db.sales_return_lines().find_lines_by_cases(&[SalesReturnCaseId::new(id)], executor).await?;
    Ok((case, lines))
}

async fn ensure_inspected(
    db: &Database,
    id: &str,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    if !warehouse_inspection_complete(db, id, lines, executor).await? {
        return Err(crate::errors::messages::reverse_flow::return_line_blocked());
    }
    Ok(())
}

fn derive_confirm_credit_status(
    keep_in_warehouse_confirmed: bool,
    has_procurement_targets: bool,
) -> SalesReturnCaseStatus {
    if !keep_in_warehouse_confirmed && has_procurement_targets {
        SalesReturnCaseStatus::PendingProcurement
    } else {
        SalesReturnCaseStatus::PendingFinance
    }
}

fn credit_receipt(
    id: &str,
    req: &ConfirmSalesReturnCreditRequest,
    actor: &AuditActor,
) -> Result<CommandReceipt> {
    let key = normalize_idempotency_key(&req.idempotency_key)?;
    Ok(CommandReceipt::from_resource_parts(
        "src-confirm-credit-",
        actor.id(),
        CONFIRM_CREDIT,
        CASE,
        id,
        key.as_str(),
        [
            req.credit_amount.map(|amount| amount.to_decimal().normalize().to_string()).unwrap_or_default(),
            req.adjustment_reason.clone().unwrap_or_default(),
        ],
    )?)
}

pub(super) fn attempt_context(
    actor: &AuditActor,
    action: &str,
    id: &str,
    command_id: Option<String>,
) -> Result<BusinessEventContext> {
    Ok(BusinessEventContext::new(actor.clone(), registered_action(action, CASE)?)?
        .with_target(Some(id.to_owned()), None)?
        .with_command_id(command_id)?)
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_returns::entity::command_receipt::ReturnsCommandReceipt;

    use super::*;

    #[test]
    fn credit_confirmation_replays_equivalent_amounts_and_rejects_changed_payload() {
        let actor = AuditActor::new("sales-1".into(), "销售".into(), AccountKind::Admin);
        let mut req = ConfirmSalesReturnCreditRequest {
            idempotency_key: " k-1 ".into(),
            credit_amount: Some("18.0".parse().unwrap()),
            adjustment_reason: Some("按实际入库核定".into()),
        };
        let command = credit_receipt("src-1", &req, &actor).unwrap();
        let persisted = ReturnsCommandReceipt::resource(&command, "src-1".into(), "audit-1".into()).unwrap();
        req.idempotency_key = "k-1".into();
        req.credit_amount = Some("18.00".parse().unwrap());
        assert_eq!(persisted.resource_id(&credit_receipt("src-1", &req, &actor).unwrap()).unwrap(), "src-1");
        req.credit_amount = Some("17.00".parse().unwrap());
        let changed = credit_receipt("src-1", &req, &actor).unwrap();
        assert!(matches!(persisted.resource_id(&changed), Err(erp_returns::Error::ConflictError(_))));
    }

    #[test]
    fn confirm_credit_skips_procurement_when_no_linked_purchase_targets_or_zero_received() {
        assert_eq!(derive_confirm_credit_status(false, true), SalesReturnCaseStatus::PendingProcurement);
        assert_eq!(derive_confirm_credit_status(false, false), SalesReturnCaseStatus::PendingFinance);
        assert_eq!(derive_confirm_credit_status(true, true), SalesReturnCaseStatus::PendingFinance);
    }
}
