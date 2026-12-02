use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::AccountKind;
use erp_supply::api_order::{ApiOrderExecution, ApiOrderExt};
use erp_supply::order_tracking::repository::OrderTrackingExt;
use erp_supply::ports::connector::common::ActionKey;
use erp_supply::ports::connector::order::OrderReference;
use erp_supply::ports::connector::receipt::{ConfirmReceipt, ReceiptLine};
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use super::evidence::{ReceiptEvidence, fingerprint};
use super::facts;
use crate::supplier_api_orders::SupplierApiOrderProcess;
use crate::{Error, Result};

impl SupplierApiOrderProcess {
    pub(super) async fn receipt_source_evidence(&self, execution: &ApiOrderExecution) -> Result<()> {
        let (process, execution) = (self.clone(), execution.clone());
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { process.load_receipt_evidence(&execution, executor).await.map(|_| ()) })
            })
            .await
    }

    async fn load_receipt_evidence(
        &self,
        execution: &ApiOrderExecution,
        executor: &mut dyn Executor,
    ) -> Result<(facts::LoadedReceiptFacts, ReceiptEvidence)> {
        if execution.pending_order_tree.is_some() {
            return Err(crate::errors::messages::supplier_api_orders::supplier_disallowed());
        }
        let tracking = self
            .db
            .supplier_order_tracking()
            .find_by_id(&execution.base.id, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_api_orders::quantity_missing)?;
        let snapshot = self.decode(execution)?;
        let tree = execution.order_tree.as_ref().ok_or_else(
            crate::errors::messages::supplier_api_orders::load_receipt_evidence_supplier_disallowed,
        )?;
        tree.validate(&snapshot.lines)?;

        let loaded = facts::load(&self.db, execution, &tracking, executor).await?;
        let evidence = ReceiptEvidence::from_facts(execution, &tracking, &snapshot.lines, &loaded.actual)?;
        Ok((loaded, evidence))
    }

    pub(super) async fn claim_receipt(
        &self,
        expected: &ApiOrderExecution,
        target: &OrderReference,
    ) -> Result<(ApiOrderExecution, ConfirmReceipt)> {
        let (process, expected, target) = (self.clone(), expected.clone(), target.clone());
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let mut current = process
                        .db
                        .supplier_api_order_executions()
                        .find_by_id(&expected.base.id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::supplier_api_orders::receiving_not_found)?;
                    if current.base.version != expected.base.version {
                        return Err(
                            crate::errors::messages::supplier_api_orders::current_base_version_conflict(),
                        );
                    }

                    let (mut loaded, evidence) = process.load_receipt_evidence(&current, executor).await?;
                    let request = current_receipt_request(&current, &target, &evidence)?;
                    if !current.begin_receipt_confirmation(&request)? {
                        return Err(crate::errors::messages::supplier_api_orders::receiving_disallowed());
                    }

                    loaded.fence(&process.db, executor).await?;
                    if let Some(mut tracking) =
                        process.db.supplier_order_tracking().find_by_id(&current.base.id, executor).await?
                    {
                        process.db.supplier_order_tracking().update(&mut tracking, executor).await?;
                    }

                    current.receipt_next_run_at = Some(super::later());
                    current.receipt_blocker = Some("原收货通知已经登记，等待查询实际结果".into());
                    process.db.supplier_api_order_executions().update(&mut current, executor).await?;

                    receipt_audit(&process.db, &current.base.id, executor).await?;
                    Ok((current, request))
                })
            })
            .await
    }

    pub(super) async fn save_receipt_progress(&self, execution: &mut ApiOrderExecution) -> Result<()> {
        let (db, mut saved) = (self.db.clone(), execution.clone());
        *execution = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let previous = db
                        .supplier_api_order_executions()
                        .find_by_id(&saved.base.id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::supplier_api_orders::receiving_not_found)?;
                    let changed = previous.receipt_actions != saved.receipt_actions
                        || previous.receipt_blocker != saved.receipt_blocker;
                    db.supplier_api_order_executions().update(&mut saved, executor).await?;
                    if changed {
                        receipt_audit(&db, &saved.base.id, executor).await?;
                    }
                    Ok::<_, Error>(saved)
                })
            })
            .await?;
        Ok(())
    }
}

fn current_receipt_request(
    execution: &ApiOrderExecution,
    order: &OrderReference,
    evidence: &ReceiptEvidence,
) -> Result<ConfirmReceipt> {
    execution.ensure_receipt_coverage(&evidence.lines)?;
    let tree = execution
        .order_tree
        .as_ref()
        .ok_or_else(crate::errors::messages::supplier_api_orders::current_receipt_request_supplier_blocked)?;
    let leaf = tree
        .leaves()
        .into_iter()
        .find(|node| node.external_order_no == order.external_order_no)
        .ok_or_else(crate::errors::messages::supplier_api_orders::current_receipt_request_blocked)?;

    let lines = leaf
        .lines
        .iter()
        .map(|line| ReceiptLine {
            line_id: line.line_id.clone(),
            sku: line.sku.clone(),
            quantity: line.quantity,
        })
        .collect::<Vec<_>>();
    let payload_hash = fingerprint(&(order, tree.version, &lines, &evidence.fingerprint))?;
    Ok(ConfirmReceipt {
        action: ActionKey {
            id: format!("{}-receipt-{}", execution.base.id, fingerprint(&order.external_order_no)?),
            payload_hash,
        },
        order: order.clone(),
        topology_version: tree.version,
        lines,
        evidence_fingerprint: evidence.fingerprint.clone(),
    })
}

async fn receipt_audit(db: &Database, execution: &str, executor: &mut dyn Executor) -> Result<()> {
    let actor = AuditActor::new(
        "system:supplier-receipt".into(),
        "system:supplier-receipt".into(),
        AccountKind::Admin,
    )
    .with_actor_name_snapshot(Some("供应商实收通知处理".into()))?;
    let log = actor.resource_log(
        "supplier_fulfillment.receipt_confirmation",
        "supplier_fulfillment_order",
        execution.to_owned(),
    )?;
    persist_log(db, &log, executor).await?;
    Ok(())
}
