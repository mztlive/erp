//! 按原蓝票一次开具红票并红冲分配。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use application_core::{AuditActor, CommandReceipt};
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::{
    FileAssetId, InvoiceId, PayableAccountId, PurchaseOrderId, ReceivableAccountId, SalesOrderId,
    SalesReturnCaseId,
};
use erp_core::money::Amount;
use erp_finance::dto::receivable::{CommitRedInvoiceRequest, InvoiceView};
use erp_finance::entity::payable::{
    AllocationAction as PayableAllocationAction, PayableSourceType, PurchaseInvoiceAllocation,
};
use erp_finance::entity::receivable::{
    AllocationAction, Invoice, InvoiceData, InvoiceDirection, InvoiceKind, RedInvoiceAllocationPlan,
    SalesInvoiceAllocation,
};
use erp_finance::repository::prelude::*;
use erp_finance::repository::{PayableExt, ReceivableExt};
use erp_finance::service::command_receipt::FinanceCommandReceiptService;
use erp_finance::service::receivable::ReceivableService;
use erp_finance::service::receivable::red_invoice_plan::{
    purchase_red_invoice_allocation_plan, purchase_red_invoice_for_account,
    sales_red_invoice_allocation_plan, sales_red_invoice_for_account,
};
use erp_finance::service::receivable::red_invoice_posting::persist_red_invoice;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::receivable;
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_read_models::finance::receivable::snapshot::zero_amount;
use erp_read_models::sales_money_progress::SalesMoneyProgressReader;
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::direct_return_completion::evaluate_customer_settlement_coverage;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_support::{EmptyPendingAttachments, PendingAttachmentBatch};
use erp_workflow::WorkItemExt;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::WorkItemRepositoryExt;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, NoTransaction, Transactional};
use sha2::{Digest, Sha256};
use validator::Validate;

use super::invoice::{InvoiceWithAssetsResult, committed_read_error, register_created_invoice_document};
use super::{ReceivableProcess, invoice_task};
use crate::finance_posting::command_recovery::{recovered_resource, recovered_view};
use crate::{Error, FinancePostingPorts, Result};

impl ReceivableProcess {
    /// 按原蓝票一次开具红票并红冲（§8.3-3 事务不变量）。
    ///
    /// 服务端在同一事务内读取原票的有效分配、计算本次反向行、创建红票、冲减应收或应付子账进度并写审计。客户端不得提交分配 ID、净额或税额。部分红冲时原蓝票保持已登记；全部剩余金额红冲后才置为已红冲。
    ///
    /// `id` 为原蓝票 ID；`req` 为红票业务意图与幂等键。返回新建红票视图。`NotFound`：原蓝票或有效分配不存在。
    ///
    /// `ConflictError`：红票号码重复。`BusinessLogicError`：红冲累计超过原分配或超额红冲。
    ///
    /// 领域计划只计算金额；ID 生成、事务、写入、任务同步和审计继续由 Service 持有。
    pub async fn issue_red_invoice(
        &self,
        id: &str,
        req: CommitRedInvoiceRequest,
        actor: &AuditActor,
    ) -> Result<InvoiceView> {
        Ok(self.issue_red_invoice_with_assets(id, req, Arc::new(EmptyPendingAttachments), actor).await?.view)
    }

    /// 按原蓝票开具红票并同步登记本批上传的红字发票附件。
    pub async fn issue_red_invoice_with_assets(
        &self,
        id: &str,
        req: CommitRedInvoiceRequest,
        pending: Arc<dyn PendingAttachmentBatch>,
        actor: &AuditActor,
    ) -> Result<InvoiceWithAssetsResult> {
        req.validate()?;
        let has_pending = !pending.is_empty();
        let command = RedInvoiceCommand::prepare(actor, id, &req, pending.as_ref())?;
        let receipt = command.receipt.clone();

        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let client = db.client().clone();
        let result = client
            .with_transaction(move |executor| {
                let pending_tx = Arc::clone(&pending);
                Box::pin(async move { apply_red_invoice(&db, &rbac, command, pending_tx, executor).await })
            })
            .await;

        self.committed_red_invoice_view(result, &receipt, has_pending, actor).await
    }

    async fn committed_red_invoice_view(
        &self,
        result: Result<(String, bool)>,
        receipt: &CommandReceipt,
        has_pending: bool,
        actor: &AuditActor,
    ) -> Result<InvoiceWithAssetsResult> {
        let (detail_id, assets_committed, original_unknown) = match result {
            Ok((id, fresh)) => (id, has_pending && fresh, None),
            Err(error) => {
                let unknown = matches!(error, Error::OutcomeUnknown(_));
                let lookup = FinanceCommandReceiptService::new(self.db.clone())
                    .committed_resource_id(receipt, &mut NoTransaction)
                    .await
                    .map_err(Error::from);
                let recovered = recovered_resource(error, lookup)?;
                (recovered.id, has_pending && unknown, recovered.original_unknown)
            },
        };

        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let actor_owned = actor.clone();
        let view = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    red_invoice_result(&db, &rbac.authorization, &actor_owned, &detail_id, executor).await
                })
            })
            .await
            .map_err(|error| committed_read_error(error, assets_committed));
        Ok(InvoiceWithAssetsResult { view: recovered_view(view, original_unknown)?, assets_committed })
    }
}

// 在原事务中重验红冲资格并读取新建或幂等命中的红票视图。
//
// db 为发票数据库，authorization 为共享授权服务，actor 为本次操作人，id 为实际红票身份，executor 为原事务执行器。
//
// 返回同一授权快照内的完整发票及分配视图。原事务失效、资格不足或发票读取失败时拒绝交付结果。
async fn red_invoice_result(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<InvoiceView> {
    authorization.require(actor, &receivable::INVOICE_RED_ISSUE, AccessTarget::Operation, executor).await?;
    Ok(ReceivableService::new(db.clone()).invoice_detail_with_executor(id, executor).await?)
}

/// 红票命令的事务外快照：落事务前的全部确定性输入。
struct RedInvoiceCommand {
    /// 原蓝票 ID。
    original_id: String,
    /// 用户显式填写的红票号码（可选）。
    explicit_red_no: Option<String>,
    /// 票面红票未填号时的确定性兜底红票号码。
    fallback_red_no: String,
    /// 本次红冲含税金额。
    requested_amount: Option<Amount>,
    requested_payable_account: Option<String>,
    requested_receivable_account: Option<String>,
    attachment_asset_ids: Vec<FileAssetId>,
    receipt: CommandReceipt,
    /// 红冲业务原因。
    reason: String,
    /// 操作人快照。
    actor: AuditActor,
    /// 操作人 ID。
    actor_id: String,
}

impl RedInvoiceCommand {
    // 组装命令快照（纯内存，不访问数据库）。
    fn prepare(
        actor: &AuditActor,
        id: &str,
        req: &CommitRedInvoiceRequest,
        pending: &dyn PendingAttachmentBatch,
    ) -> Result<Self> {
        let manifest = pending.content_manifest();
        if manifest.is_empty() && !pending.is_empty() {
            return Err(crate::errors::messages::finance_posting::evidence_receipt_invoice_file_unavailable());
        }
        let receipt = if manifest.is_empty() {
            CommandReceipt::from_payload(
                "red-invoice-",
                actor.id(),
                "invoice.red_issue",
                "invoice",
                &req.idempotency_key,
                &(id, req),
            )?
        } else {
            CommandReceipt::from_payload(
                "red-invoice-",
                actor.id(),
                "invoice.red_issue",
                "invoice",
                &req.idempotency_key,
                &(id, req, manifest),
            )?
        };
        let actor_owned = actor.clone();
        let digest = hex::encode(Sha256::digest(
            format!("{}|{}|{}", actor.id(), id, req.idempotency_key.trim()).as_bytes(),
        ));
        Ok(Self {
            original_id: id.to_string(),
            explicit_red_no: explicit_red_number(req),
            fallback_red_no: format!("HT-{}", &digest[..12]),
            requested_amount: req.amount,
            requested_payable_account: req
                .payable_account_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(ToOwned::to_owned),
            requested_receivable_account: req
                .receivable_account_id
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(ToOwned::to_owned),
            attachment_asset_ids: req.attachment_asset_ids.clone(),
            receipt,
            reason: req.reason.trim().to_string(),
            actor_id: actor.id().to_string(),
            actor: actor_owned,
        })
    }
}

fn explicit_red_number(req: &CommitRedInvoiceRequest) -> Option<String> {
    req.invoice_no.as_deref().map(str::trim).filter(|value| !value.is_empty()).map(ToOwned::to_owned)
}

// 在调用方事务内执行红票开具的全部写入与扇出。
async fn apply_red_invoice(
    db: &Database,
    rbac: &FinancePostingPorts,
    mut command: RedInvoiceCommand,
    pending: Arc<dyn PendingAttachmentBatch>,
    executor: &mut dyn Executor,
) -> Result<(String, bool)> {
    rbac.authorization
        .require(&command.actor, &receivable::INVOICE_RED_ISSUE, AccessTarget::Operation, executor)
        .await?;

    let receipts = FinanceCommandReceiptService::new(db.clone());
    if let Some(id) = receipts.committed_resource_id(&command.receipt, executor).await? {
        return Ok((id, false));
    }

    if !command.attachment_asset_ids.is_empty() || !pending.is_empty() {
        super::invoice_attachments::resolve(&mut command.attachment_asset_ids, pending.as_ref())?;
    }

    let original = db
        .invoices()
        .find_by_id(&command.original_id, executor)
        .await?
        .ok_or_else(crate::errors::messages::finance_posting::apply_red_invoice_not_found)?;
    if !original.is_registered() || original.invoice_kind != InvoiceKind::Blue {
        return Err(crate::errors::messages::finance_posting::apply_red_invoice_requires_eligible_state());
    }

    let allocation_plan = load_red_invoice_plan(
        db,
        &original,
        command.requested_amount,
        command.requested_payable_account.as_deref(),
        command.requested_receivable_account.as_deref(),
        executor,
    )
    .await?;
    let (red_gross, red_net, red_tax) = allocation_plan.totals();
    let red_mut = match (red_net, red_tax) {
        (Some(net), Some(tax)) => {
            let red_no = command.explicit_red_no.as_deref().unwrap_or(&command.fallback_red_no);
            if let Some(existing) =
                find_red_idempotent(db, &original, red_no, red_gross, net, tax, executor).await?
            {
                if command.requested_payable_account.is_some()
                    || command.requested_receivable_account.is_some()
                    || !command.attachment_asset_ids.is_empty()
                {
                    return Err(crate::errors::messages::finance_posting::command_requested_payable_account_requested_receivable_account_conflict());
                }
                return Ok((existing, false));
            }
            build_red_invoice(&original, red_no, red_gross, net, tax, &command.actor_id)?
        },
        (None, None) => {
            if let Some(explicit) = command.explicit_red_no.as_deref()
                && db
                    .invoices()
                    .find_by_direction_and_normalized_no(
                        original.invoice_direction,
                        &explicit.to_uppercase(),
                        executor,
                    )
                    .await?
                    .is_some()
            {
                return Err(crate::errors::messages::finance_posting::command_requested_payable_account_requested_receivable_account_conflict());
            }
            let mut red = Invoice::red_from_evidence(
                InvoiceId::new(next_id()),
                &original,
                command.explicit_red_no.as_deref(),
                red_gross,
                &command.actor_id,
            )?;
            red.mark_registered(&command.actor_id)?;
            red
        },
        _ => return Err(crate::errors::messages::finance_posting::tax_amount_status_mismatch()),
    };

    let mut original_mut = original;
    register_created_invoice_document(db, rbac, &red_mut, &command.actor, executor).await?;
    let sales_ids =
        persist_red_invoice(db, &red_mut, &mut original_mut, &allocation_plan, &command.actor_id, executor)
            .await?;

    if !command.attachment_asset_ids.is_empty() {
        super::invoice_attachments::persist(
            db,
            &rbac.authorization,
            &red_mut.base.id,
            &command.attachment_asset_ids,
            pending.as_ref(),
            &command.actor,
            executor,
        )
        .await?;
    }

    let invoices = RedPostingInvoices { red: &red_mut, original: &original_mut };
    complete_red_posting(db, rbac, &command, invoices, &allocation_plan, &sales_ids, executor).await?;
    Ok((red_mut.base.id.clone(), true))
}

// 加载红票反向分配计划（同一事务内批量读取）。
async fn load_red_invoice_plan(
    db: &Database,
    original: &Invoice,
    requested_amount: Option<Amount>,
    requested_payable_account: Option<&str>,
    requested_receivable_account: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<RedInvoiceAllocationPlan> {
    match original.invoice_direction {
        InvoiceDirection::Sales => {
            if requested_payable_account.is_some() {
                return Err(crate::errors::messages::finance_posting::procurement_payable_disallowed());
            }
            let blue = db
                .sales_invoice_allocations()
                .find_allocations_by_invoices(&[InvoiceId::new(original.base.id.clone())], executor)
                .await?;
            let account_ids = apply_account_ids(&blue);
            let related =
                db.sales_invoice_allocations().find_allocations_by_accounts(&account_ids, executor).await?;
            Ok(if let Some(account) = requested_receivable_account {
                sales_red_invoice_for_account(&blue, &related, requested_amount, account)?
            } else {
                sales_red_invoice_allocation_plan(&blue, &related, requested_amount)?
            })
        },
        InvoiceDirection::Purchase => {
            if requested_receivable_account.is_some() {
                return Err(crate::errors::messages::finance_posting::receivable_disallowed());
            }
            let blue = db
                .purchase_invoice_allocations()
                .find_allocations_by_invoices(&[InvoiceId::new(original.base.id.clone())], executor)
                .await?;
            let account_ids = purchase_apply_account_ids(&blue);
            let related = db
                .purchase_invoice_allocations()
                .find_allocations_by_accounts(&account_ids, executor)
                .await?;
            Ok(if let Some(account) = requested_payable_account {
                purchase_red_invoice_for_account(&blue, &related, requested_amount, account)?
            } else {
                purchase_red_invoice_allocation_plan(&blue, &related, requested_amount)?
            })
        },
    }
}

// 收集销项有效分配的目标子账（纯内存）。
//
// `blue` 为原蓝票有效分配。返回 `Apply` 行的目标子账 ID。
fn apply_account_ids(blue: &[SalesInvoiceAllocation]) -> Vec<ReceivableAccountId> {
    blue.iter()
        .filter(|line| line.allocation_action == AllocationAction::Apply)
        .map(|line| line.receivable_account_id.clone())
        .collect()
}

// 收集购项有效分配的目标子账（纯内存）。
//
// `blue` 为原蓝票有效分配。返回 `Apply` 行的目标子账 ID。
fn purchase_apply_account_ids(blue: &[PurchaseInvoiceAllocation]) -> Vec<PayableAccountId> {
    blue.iter()
        .filter(|line| line.allocation_action == PayableAllocationAction::Apply)
        .map(|line| line.payable_account_id.clone())
        .collect()
}

// 按红票号码查找幂等命中（纯读取，无写入）。
//
// `original` 为原蓝票；`red_no` 为红票号码；`red_gross` 为红冲含税金额；`red_net` 为红冲净额；`red_tax` 为红冲税额；沿用原事务的执行器。
//
// 同票同金额返回红票 ID；号码冲突由调用方映射为冲突错误。号码重复提交时返回冲突错误。
async fn find_red_idempotent(
    db: &Database,
    original: &Invoice,
    red_no: &str,
    red_gross: Amount,
    red_net: Amount,
    red_tax: Amount,
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    let Some(existing) = db
        .invoices()
        .find_by_direction_and_normalized_no(original.invoice_direction, &red_no.to_uppercase(), executor)
        .await?
    else {
        return Ok(None);
    };
    if existing.invoice_kind == InvoiceKind::Red
        && existing.original_invoice_id.as_ref() == Some(&InvoiceId::new(original.base.id.clone()))
        && existing.gross_amount == red_gross
        && existing.net_amount == Some(red_net)
        && existing.tax_amount == Some(red_tax)
    {
        return Ok(Some(existing.base.id));
    }
    Err(crate::errors::messages::finance_posting::find_red_idempotent_conflict())
}

// 构造已登记的红票实体（纯内存）。
//
// `original` 为原蓝票；`red_no` 为红票号码；`red_gross` 为红冲含税金额；`red_net` 为红冲净额；`red_tax` 为红冲税额。
//
// 返回已登记的红票实体。实体构造失败时返回错误。
fn build_red_invoice(
    original: &Invoice,
    red_no: &str,
    red_gross: Amount,
    red_net: Amount,
    red_tax: Amount,
    actor_id: &str,
) -> Result<Invoice> {
    let mut red_mut = Invoice::new(
        InvoiceId::new(next_id()),
        InvoiceData {
            invoice_direction: original.invoice_direction,
            invoice_kind: InvoiceKind::Red,
            party_id: original.party_id.clone(),
            invoice_code: original.invoice_code.clone(),
            invoice_no: red_no.to_string(),
            invoice_date: BusinessDate::today(),
            gross_amount: red_gross,
            net_amount: red_net,
            tax_amount: red_tax,
            rounding_adjustment_amount: zero_amount(),
            rounding_reason: None,
            original_invoice_id: Some(original.base.id.clone().into()),
        },
        actor_id,
    )?;
    red_mut.mark_registered(actor_id)?;
    Ok(red_mut)
}

// 红冲后任务同步与销售进度扇出（分片顺序短路）。
//
// 去重分组已在上游批量查询完成；同一事务执行器不可并发共享，按片顺序推进即分组后的可靠形态，保持原失败短路语义。
//
// `account_ids` 为受影响的应收子账；`actor_id` 为审计操作人。任一任务同步或进度刷新失败时返回错误并停止后续分片。
async fn apply_red_invoice_fanout(
    db: &Database,
    ports: &FinancePostingPorts,
    account_ids: &[String],
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut sorted = account_ids.to_vec();
    sorted.sort();
    sorted.dedup();
    for chunk in sorted.chunks(super::invoice_posting::FANOUT_CHUNK) {
        for account_id in chunk {
            invoice_task::sync_sales_invoice_task(
                db,
                &ReceivableAccountId::new(account_id.clone()),
                invoice_task::SalesInvoiceTaskChange::RedInvoiceIssued,
                executor,
            )
            .await?;
        }
    }

    let accounts = db.receivable_accounts().find_accounts_by_ids(&sorted, executor).await?;
    let mut order_ids = accounts.iter().map(|a| a.sales_order_id.to_string()).collect::<Vec<_>>();
    order_ids.sort();
    order_ids.dedup();
    for order_id in &order_ids {
        ports
            .return_finance
            .sync_sales_return_finance(&SalesOrderId::new(order_id.clone()), actor, executor)
            .await?;
        sync_legacy_sales_return_invoice_tasks(db, order_id, actor.id(), executor).await?;
    }
    refresh_progress_shards(db, &order_ids, actor.id(), executor).await
}

// 判断开放的销售退货红票待办是否已被足额红冲或已开票额清零。
fn should_complete_sales_return_red_invoice_task(
    invoiced_total: Amount,
    accounts_gross_total: Amount,
    expected_return_gross: Amount,
    red_invoiced_since_case: Amount,
    has_effective_change: bool,
    reduction_covered: bool,
) -> bool {
    invoiced_total == Amount::zero()
        || (expected_return_gross > Amount::zero() && red_invoiced_since_case >= expected_return_gross)
        || (has_effective_change && reduction_covered && invoiced_total <= accounts_gross_total)
}

// 处理启用退货红字前已派发的历史销项红冲待办。
async fn sync_legacy_sales_return_invoice_tasks(
    db: &Database,
    order_id: &str,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let open_tasks = db
        .work_items()
        .list_open_by_link(WorkItemType::SalesReturnRedInvoice, "sales_order", order_id, executor)
        .await?;
    let mut legacy_tasks = Vec::new();
    for task in open_tasks {
        let Some(case_link) = task.links().iter().find(|link| link.object_type() == "sales_return_case")
        else {
            continue;
        };
        let Some(case) = db.sales_return_cases().find_by_id(case_link.object_id(), executor).await? else {
            continue;
        };
        if case.credit_posted_at.is_none() {
            legacy_tasks.push((task, case));
        }
    }
    if legacy_tasks.is_empty() {
        return Ok(());
    }

    let accounts = db
        .receivable_accounts()
        .find_accounts_by_sales_order_id(&SalesOrderId::new(order_id.to_string()), executor)
        .await?;
    let mut invoiced_total = Amount::zero();
    let mut accounts_gross_total = Amount::zero();
    let mut account_ids = Vec::with_capacity(accounts.len());
    for account in &accounts {
        invoiced_total = invoiced_total.checked_add(account.invoiced_total);
        accounts_gross_total = accounts_gross_total.checked_add(account.gross_total);
        account_ids.push(ReceivableAccountId::new(account.base.id.clone()));
    }

    let allocations =
        db.sales_invoice_allocations().find_allocations_by_accounts(&account_ids, executor).await?;
    let red_invoice_ids: Vec<String> = allocations
        .iter()
        .filter(|line| line.allocation_action == AllocationAction::Reverse)
        .map(|line| line.invoice_id.to_string())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let red_created_at: HashMap<String, u64> = db
        .invoices()
        .find_invoices_by_ids(&red_invoice_ids, executor)
        .await?
        .into_iter()
        .filter(|inv| inv.invoice_kind == InvoiceKind::Red)
        .map(|inv| (inv.base.id, inv.base.created_at))
        .collect();

    let now = Instant::now();
    for (mut task, case) in legacy_tasks {
        let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
        let case_lines = db
            .sales_return_lines()
            .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
            .await?;
        let coverage = evaluate_customer_settlement_coverage(db, &case, &case_lines, executor).await?;
        let red_invoiced_since_case = allocations
            .iter()
            .filter(|line| line.allocation_action == AllocationAction::Reverse)
            .filter(|line| {
                red_created_at
                    .get(line.invoice_id.as_ref())
                    .is_some_and(|created| *created >= case.base.created_at)
            })
            .fold(Amount::zero(), |sum, line| sum.checked_add(line.allocated_gross_amount));

        if should_complete_sales_return_red_invoice_task(
            invoiced_total,
            accounts_gross_total,
            coverage.expected_return_gross,
            red_invoiced_since_case,
            coverage.has_effective_change,
            coverage.qty_reduction_covered || coverage.gross_reduction_covered,
        ) {
            task.complete_by_domain_command(actor_id, now)?;
            db.work_items().update(&mut task, executor).await?;
        }
    }
    Ok(())
}

async fn sync_purchase_return_red_invoice(
    db: &Database,
    ports: &FinancePostingPorts,
    plan: &RedInvoiceAllocationPlan,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let account_ids =
        plan.lines().iter().map(|line| PayableAccountId::new(&line.account_id)).collect::<Vec<_>>();
    let mut order_ids = db
        .payable_accounts()
        .find_accounts_by_ids(&account_ids, executor)
        .await?
        .into_iter()
        .filter(|account| account.source_type == PayableSourceType::PurchaseOrder)
        .map(|account| account.source_document_id)
        .collect::<Vec<_>>();
    order_ids.sort_unstable();
    order_ids.dedup();
    for order_id in order_ids {
        sync_return_finance(db, ports.tasks.as_ref(), &order_id, executor).await?;
        ports
            .return_finance
            .sync_purchase_return_completion(&PurchaseOrderId::new(order_id), actor, executor)
            .await?;
    }
    Ok(())
}

// 分片刷新销售单资金进度，首错短路。
//
// `order_ids` 为去重后的销售单；`actor_id` 为审计操作人；沿用原事务的执行器。任一销售单刷新失败时返回错误并停止后续分片。
async fn refresh_progress_shards(
    db: &Database,
    order_ids: &[String],
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    for chunk in order_ids.chunks(super::invoice_posting::FANOUT_CHUNK) {
        for order_id in chunk {
            update_sales_order_money_progress(
                db,
                &SalesMoneyProgressReader::new(db.clone()),
                executor,
                &SalesOrderId::new(order_id.clone()),
                actor_id.to_string(),
                None,
            )
            .await?;
        }
    }
    Ok(())
}

/// 已完成财务分配写入的红票和原蓝票，供同事务后续审计及任务同步使用。
struct RedPostingInvoices<'a> {
    red: &'a Invoice,
    original: &'a Invoice,
}

async fn complete_red_posting(
    db: &Database,
    rbac: &FinancePostingPorts,
    command: &RedInvoiceCommand,
    invoices: RedPostingInvoices<'_>,
    allocation_plan: &RedInvoiceAllocationPlan,
    sales_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<()> {
    let RedPostingInvoices { red: red_mut, original: original_mut } = invoices;
    let audit = command.actor.clone().resource_log_with_message(
        "invoice.red_issue",
        "invoice",
        red_mut.base.id.clone(),
        Some(command.reason.clone()),
    )?;
    persist_log(db, &audit, executor).await?;

    if original_mut.invoice_direction == InvoiceDirection::Sales {
        apply_red_invoice_fanout(db, rbac, sales_ids, &command.actor, executor).await?;
    } else {
        sync_purchase_return_red_invoice(db, rbac, allocation_plan, &command.actor, executor).await?;
    }

    FinanceCommandReceiptService::new(db.clone())
        .save_resource(&command.receipt, red_mut.base.id.clone(), audit.base.id.clone(), executor)
        .await?;
    Ok(())
}

#[cfg(test)]
mod result_tests {
    use erp_core::AccountKind;
    use erp_identity::testing::unavailable_authorization;
    use mongodb::Client;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;

    // 原事务或红冲资格不可用时，必须在读取发票及分配前拒绝。
    #[tokio::test]
    async fn red_invoice_results_require_snapshot_and_current_command_qualification() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1").await.unwrap().database("red_invoice_results");
        let authorization = unavailable_authorization();
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);

        let error = red_invoice_result(&db, &authorization, &actor, "red", &mut ReadExecutor::default())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::ValidationError(message)
            if message == "写入授权必须使用快照事务"));

        let error = red_invoice_result(&db, &authorization, &actor, "red", &mut SnapshotExecutor::default())
            .await
            .unwrap_err();
        assert!(matches!(error, Error::Internal(message)
            if message == "测试授权设施不可用"));
    }

    #[test]
    fn red_invoice_completion_rule_checks_zero_or_covered_return_gross() {
        let zero = Amount::zero();
        let a100: Amount = "100.00".parse().unwrap();
        let a60: Amount = "60.00".parse().unwrap();
        assert!(should_complete_sales_return_red_invoice_task(zero, a100, a100, zero, false, false));
        assert!(!should_complete_sales_return_red_invoice_task(a100, a100, a100, a60, false, false));
        assert!(should_complete_sales_return_red_invoice_task(a60, a100, a60, a60, false, false));
        assert!(should_complete_sales_return_red_invoice_task(a60, a100, a100, zero, true, true));
    }
}
