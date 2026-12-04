//! 显式关闭已批准开票申请，释放未开额度并终止对应待开票任务。

use application_core::{AuditActor, CommandReceipt};
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_finance::dto::receivable::CloseInvoiceRequest;
use erp_finance::service::command_receipt::FinanceCommandReceiptService;
use erp_finance::service::receivable::mapping::ensure_expected_version;
use erp_read_finance::finance::receivable::invoice_request::InvoiceRequestView;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::{WorkItemCloseData, WorkItemStatus};
use persistence_core::Transactional;

use super::super::ReceivableProcess;
use super::super::invoice_task::{SalesInvoiceTaskChange, sync_sales_invoice_task};
use super::authorization::{MongoAccess, RequestAction, authorize};
use super::command::ReplayEvidence;
use super::*;
use crate::FinancePostingPorts;

impl ReceivableProcess {
    /// 显式关闭已批准但尚未开完的开票申请；同幂等键与载荷重放时仅回读原结果。
    ///
    /// `id` 为当前开票申请身份；`req` 为精确版本、关闭原因与幂等键；`actor` 为具备关闭与完整来源资格的操作人。
    /// 返回关闭后的申请视图。状态非待开票、无剩余额度、原因非法、权限或版本冲突时整笔拒绝。
    pub async fn close_invoice_request(
        &self,
        id: &str,
        req: CloseInvoiceRequest,
        actor: &AuditActor,
    ) -> Result<InvoiceRequestView> {
        let command = close_receipt(id, &req, actor)?;
        let operation = InvoiceClosure {
            db: self.db.clone(),
            rbac: self.rbac.clone(),
            id: id.to_owned(),
            request: req,
            actor: actor.clone(),
            command,
        };

        let recover = operation.command.clone();
        let client = operation.db.client().clone();
        let evidence = ReplayEvidence::default();
        let observed = evidence.clone();
        let result = client
            .with_transaction(move |executor| {
                Box::pin(async move { operation.execute(&observed, executor).await })
            })
            .await;

        match evidence.finish(result) {
            Ok(view) => Ok(view),
            Err(error) if error.command_may_have_committed() => {
                self.finish_invoice_request_command(Err(error), &recover, actor).await
            },
            Err(error) => Err(error),
        }
    }
}

/// 关闭申请与重放复用同一命令身份，写入与回读共享同一事务快照。
#[derive(Clone)]
struct InvoiceClosure {
    db: Database,
    rbac: FinancePostingPorts,
    id: String,
    request: CloseInvoiceRequest,
    actor: AuditActor,
    command: CommandReceipt,
}

impl InvoiceClosure {
    async fn execute(
        self,
        evidence: &ReplayEvidence,
        executor: &mut dyn Executor,
    ) -> Result<InvoiceRequestView> {
        let access = MongoAccess { db: &self.db, rbac: &self.rbac };
        if let Some(view) = access.replay(&self.actor, &self.command, executor).await? {
            evidence.observe(&Some(()));
            return Ok(view);
        }

        authorize(&access, &self.actor, &self.id, RequestAction::Close, executor).await?;
        let mut request = load(&self.db, &self.id, executor).await?;
        ensure_expected_version(request.base.version, self.request.expected_version)?;

        let account_id = request.receivable_account_id.clone();
        lock_account(&self.db, account_id.as_ref(), executor).await?;
        request.close(&self.request.reason)?;
        let close_reason = request.close_reason.clone().unwrap_or_else(|| self.request.reason.clone());
        self.db.sales_invoice_requests().update(&mut request, executor).await?;

        close_execution_task(&self.db, &request, &self.actor, &close_reason, executor).await?;
        sync_sales_invoice_task(&self.db, &account_id, SalesInvoiceTaskChange::RequestClosed, executor)
            .await?;

        let audit = super::command::event(&self.actor, &request, super::command::CLOSE, Some(&self.command))?;
        let receipts = FinanceCommandReceiptService::new(self.db.clone());
        receipts.save_resource(&self.command, self.id.clone(), audit.base.id.clone(), executor).await?;
        persist_log(&self.db, &audit, executor).await?;

        access.result(&self.actor, &self.id, RequestAction::Close, executor).await
    }
}

// 关闭原申请专属的开放开票执行任务；已关闭或已完成的任务保持不变。
async fn close_execution_task(
    db: &Database,
    request: &SalesInvoiceRequest,
    actor: &AuditActor,
    reason: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(task_id) = &request.work_item_id
        && let Some(mut task) = db.work_items().find_by_id(task_id, executor).await?
        && task.status == WorkItemStatus::Open
    {
        task.close(actor.id(), WorkItemCloseData { close_reason: reason.to_owned() }, Instant::now())?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

// 将对象 ID 固定在命令作用域中；不同申请允许分别使用同一个调用方幂等键。
fn close_receipt(id: &str, req: &CloseInvoiceRequest, actor: &AuditActor) -> Result<CommandReceipt> {
    Ok(CommandReceipt::from_resource_parts(
        "invoice-request-close-",
        actor.id(),
        "sales_invoice_request.close",
        "sales_invoice_request",
        id,
        &req.idempotency_key,
        [id.to_string(), req.expected_version.to_string(), req.reason.clone(), req.idempotency_key.clone()],
    )?)
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_finance::FinanceCommandReceipt;

    use super::*;

    #[test]
    fn close_identity_binds_target_and_rejects_mutated_payload() {
        let actor = AuditActor::new("actor".into(), "finance".into(), AccountKind::Admin);
        let req = CloseInvoiceRequest {
            expected_version: 3,
            reason: "销售退货释放未开票额度".into(),
            idempotency_key: "close-key-1".into(),
        };

        let first = close_receipt("request-1", &req, &actor).unwrap();
        let other = close_receipt("request-2", &req, &actor).unwrap();
        assert_ne!(first.id(), other.id());
        assert_eq!(first.action(), "sales_invoice_request.close");
        assert_eq!(first.resource_type(), "sales_invoice_request");

        let saved = FinanceCommandReceipt::resource(&first, "request-1".into(), "event-1".into()).unwrap();
        assert_eq!(
            saved.resource_id(&close_receipt("request-1", &req, &actor).unwrap()).unwrap(),
            "request-1"
        );

        let mut changed = req;
        changed.reason = "不同关闭原因".into();
        let changed = close_receipt("request-1", &changed, &actor).unwrap();
        assert!(matches!(saved.resource_id(&changed), Err(erp_finance::Error::ConflictError(_))));
    }
}
