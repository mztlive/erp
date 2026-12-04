use async_trait::async_trait;
use erp_finance::entity::receivable::InvoiceRequestStatus;
use erp_finance::repository::extensions::ReceivableExt;
use erp_finance::repository::receivable::SalesInvoiceRequestRepositoryExt;
use erp_identity::Result;
use erp_identity::entity::resource_access::event::{GrantEvent, GrantEventPayload};
use erp_identity::entity::resource_access::{GrantTarget, ResourceKind, SourceUpdate};
use erp_identity::ports::ResourceGrantFacts;
use erp_procurement::repository::extensions::PurchaseOrderExt;
use erp_sales::repository::extensions::SalesOrderExt;
use erp_workflow::authorization::grant_facts::{
    find_approval_snapshot, find_assignment_snapshots, find_latest_invoice_approval_snapshot,
};
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::{WorkItemCommandExt, WorkItemExt};
use mongodb::Database;
use persistence_core::Executor;

use super::rules::{AssignmentEvidence, InvoiceEvidence};
use crate::wiring::errors::authorization as authorization_errors;

pub(super) struct Facts {
    pub(super) db: Database,
}

#[async_trait]
impl ResourceGrantFacts for Facts {
    async fn validate_targets(&self, targets: &[GrantTarget], ex: &mut dyn Executor) -> Result<()> {
        for target in targets {
            let exists = match target.resource {
                ResourceKind::SalesOrder => {
                    self.db.sales_orders().find_by_id(&target.id, ex).await?.is_some()
                },
                ResourceKind::PurchaseOrder => {
                    self.db.purchase_orders().find_by_id(&target.id, ex).await?.is_some()
                },
            };
            if !exists {
                return Err(authorization_errors::grant_target_order_missing());
            }
        }
        Ok(())
    }

    async fn compute_source(&self, event: &GrantEvent, ex: &mut dyn Executor) -> Result<SourceUpdate> {
        let (target, version) = Self::target(&self.db, event, ex).await?;
        if event.source != event.evidence.payload.source(&event.evidence.recipient)?
            || version < event.evidence.fact_version
        {
            return Err(authorization_errors::grant_relationship_mismatch());
        }

        Ok(SourceUpdate {
            key: event.source.clone(),
            rule_version: 1,
            fact_version: version,
            targets: vec![target],
            reason: "正式业务分配自动读取授权".into(),
        })
    }
}

impl Facts {
    async fn target(db: &Database, event: &GrantEvent, ex: &mut dyn Executor) -> Result<(GrantTarget, u64)> {
        Ok(match &event.evidence.payload {
            GrantEventPayload::InvoiceTaskReassigned { work_item_id, command_receipt_id } => {
                Self::reassignment(db, event, work_item_id, command_receipt_id, ex).await?
            },
            GrantEventPayload::InvoiceApproved { invoice_request_id, approval_instance_id, work_item_id } => {
                Self::invoice(db, event, invoice_request_id, approval_instance_id, work_item_id, ex).await?
            },
            GrantEventPayload::SalesOrderApprovalAssigned {
                sales_order_id,
                approval_instance_id,
                node_id,
                assignment_id,
            } => {
                Self::approval(
                    db,
                    event,
                    GrantTarget { resource: ResourceKind::SalesOrder, id: sales_order_id.clone() },
                    approval_instance_id,
                    node_id,
                    assignment_id,
                    ex,
                )
                .await?
            },
            GrantEventPayload::PurchaseOrderApprovalAssigned {
                purchase_order_id,
                approval_instance_id,
                node_id,
                assignment_id,
            } => {
                Self::approval(
                    db,
                    event,
                    GrantTarget { resource: ResourceKind::PurchaseOrder, id: purchase_order_id.clone() },
                    approval_instance_id,
                    node_id,
                    assignment_id,
                    ex,
                )
                .await?
            },
        })
    }

    async fn reassignment(
        db: &Database,
        event: &GrantEvent,
        task_id: &str,
        receipt_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<(GrantTarget, u64)> {
        let task = db
            .work_items()
            .find_by_id(task_id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        let receipt = db
            .work_item_command_receipts()
            .find_by_id(receipt_id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        let expected = receipt
            .invoice_grant(&task)
            .map_err(|_| authorization_errors::grant_relationship_mismatch())?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        if expected != event.evidence {
            return Err(authorization_errors::grant_relationship_mismatch());
        }

        let request = db
            .sales_invoice_requests()
            .find_for_task(task_id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        let approval = find_latest_invoice_approval_snapshot(db, &request.base.id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;

        let (target, _) = Self::invoice(db, event, &request.base.id, &approval.id, task_id, ex).await?;
        Ok((target, task.base.version))
    }

    async fn invoice(
        db: &Database,
        event: &GrantEvent,
        request_id: &str,
        approval_id: &str,
        task_id: &str,
        ex: &mut dyn Executor,
    ) -> Result<(GrantTarget, u64)> {
        let request = db
            .sales_invoice_requests()
            .find_by_id(request_id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        let approval = find_approval_snapshot(db, approval_id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        let task = db
            .work_items()
            .find_by_id(task_id, ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;
        let account = db
            .receivable_accounts()
            .find_by_id(request.receivable_account_id.as_ref(), ex)
            .await?
            .ok_or_else(authorization_errors::grant_relationship_mismatch)?;

        InvoiceEvidence {
            approved: approval.approved,
            request_approved: matches!(
                request.status,
                InvoiceRequestStatus::Approved
                    | InvoiceRequestStatus::Completed
                    | InvoiceRequestStatus::Closed
            ),
            approval_kind: &approval.subject_kind,
            approval_request: &approval.subject_id,
            request_id,
            approval_version: approval.subject_version,
            request_version: request.approval_subject_version,
            request_task: request.work_item_id.as_deref(),
            task_id,
            invoice_task: task.work_item_type == WorkItemType::SalesInvoiceExecution,
            task_kind: &task.business_object_type,
            task_account: &task.business_object_id,
            request_account: request.receivable_account_id.as_ref(),
            account_id: &account.base.id,
            request_sales: request.sales_order_id.as_ref(),
            account_sales: account.sales_order_id.as_ref(),
            historical_recipient: task.responsibility_actor_ids.contains(&event.evidence.recipient),
        }
        .validate()?;

        Ok((
            GrantTarget { resource: ResourceKind::SalesOrder, id: request.sales_order_id.to_string() },
            request.base.version,
        ))
    }
    async fn approval(
        db: &Database,
        event: &GrantEvent,
        target: GrantTarget,
        instance_id: &str,
        node: &str,
        assignment: &str,
        ex: &mut dyn Executor,
    ) -> Result<(GrantTarget, u64)> {
        let (instance, execution) =
            find_assignment_snapshots(db, instance_id, assignment, &event.evidence.recipient, ex)
                .await?
                .ok_or_else(authorization_errors::grant_relationship_mismatch)?;

        AssignmentEvidence {
            subject_kind: &instance.subject_kind,
            subject_id: &instance.subject_id,
            resource: target.resource,
            target_id: &target.id,
            instance_id,
            execution_instance: &execution.process_instance_id,
            node,
            execution_node: &execution.node_key,
            blocked: execution.blocked,
            participant: execution.has_recipient,
        }
        .validate()?;
        Ok((target, instance.version))
    }
}
