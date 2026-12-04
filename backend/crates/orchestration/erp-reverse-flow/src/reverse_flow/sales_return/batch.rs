//! 销售售后创建拆单命令，在同一事务复核来源、写入分单、启动审批并保存整批回执。

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use application_core::command_recovery::recover_resource;
use application_core::{AuditActor, CommandReceipt};
use erp_audit::execution::{MongoAuditAttemptSink, finish_attempt, persist_log};
use erp_audit::{AuditActorLogs, AuditLog, BusinessEventContext, registered_action};
use erp_core::ids::{PurchaseOrderId, SalesReturnCaseId};
use erp_read_fulfillment::fulfillment_center::purchase_source::resolve_lines_purchase_sources;
use erp_read_returns::returns_center::ReturnsReadService;
use erp_read_returns::returns_center::dto::BatchCreateSalesReturnCasesView;
use erp_read_sales::sales_money_progress::SalesMoneyProgressReader;
use erp_returns::dto::{BatchCreateSalesReturnCasesRequest, CreateSalesReturnCaseRequest};
use erp_returns::entity::command_receipt::SalesReturnCaseBatchResult;
use erp_returns::entity::returns::{SalesReturnCase, SalesReturnLine};
use erp_returns::service::approval::start_sales_return_case_approval;
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::sales_return::build_sales_return_case_and_lines;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use id_generator::next_id;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::{
    MongoCreation, SalesReturnStartOptions, apply_sales_return_pricing, dispatch_sales_return_case_start,
    persist_creation, require_sales_return_creation, validate_sales_return_case_sources,
};
use crate::reverse_flow::ReturnsProcess;
use crate::{Error, Result};

const ACTION: &str = "sales_return_case.create_batch";
const RESOURCE: &str = "sales_return_case";

impl ReturnsProcess {
    /// 创建按原采购单拆分的售后单，并按请求在同一事务启动每张分单的审批。
    pub async fn create_sales_return_cases_batch(
        &self,
        mut req: BatchCreateSalesReturnCasesRequest,
        actor: &AuditActor,
    ) -> Result<BatchCreateSalesReturnCasesView> {
        req.validate()?;
        req.idempotency_key = normalize_idempotency_key(&req.idempotency_key)?.as_str().to_owned();
        let command = CommandReceipt::from_payload(
            "src-batch-",
            actor.id(),
            ACTION,
            RESOURCE,
            &req.idempotency_key,
            &req,
        )?;

        let context = BusinessEventContext::new(actor.clone(), registered_action(ACTION, RESOURCE)?)?
            .with_command_id(Some(command.id().to_owned()))?;
        let result = self.execute_sales_return_batch(req, command, actor).await;
        finish_attempt(result, &context, &MongoAuditAttemptSink::new(&self.db)).await
    }

    async fn execute_sales_return_batch(
        &self,
        req: BatchCreateSalesReturnCasesRequest,
        command: CommandReceipt,
        actor: &AuditActor,
    ) -> Result<BatchCreateSalesReturnCasesView> {
        // 销售单写保护与同键并发均可能产生事务冲突。仅重试已经回滚的事务。
        let mut delays = [20, 50, 100, 200, 400, 800].into_iter();
        let error = loop {
            let this = self.clone();
            let request = req.clone();
            let receipt = command.clone();
            let who = actor.clone();
            let attempt = self
                .db
                .client()
                .with_transaction(move |executor| {
                    Box::pin(async move {
                        this.create_sales_return_batch_in_transaction(&request, &receipt, &who, executor)
                            .await
                    })
                })
                .await;
            match attempt {
                Ok(view) => return Ok(view),
                Err(error @ Error::TransientTransaction(_)) => {
                    let Some(delay) = delays.next() else { break error };
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                },
                Err(error) => break error,
            }
        };
        if !error.command_may_have_committed() {
            return Err(error);
        }

        let this = self.clone();
        let actor = actor.clone();
        let recovered = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    require_sales_return_creation(
                        &this.rbac,
                        &actor,
                        &req.sales_order_id,
                        req.submit_for_approval,
                        executor,
                    )
                    .await?;
                    this.committed_sales_return_batch(&command, &req, executor).await
                })
            })
            .await;
        recover_resource(error, recovered, |error| matches!(error, Error::OutcomeUnknown(_)))
    }

    async fn create_sales_return_batch_in_transaction(
        &self,
        req: &BatchCreateSalesReturnCasesRequest,
        command: &CommandReceipt,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<BatchCreateSalesReturnCasesView> {
        require_sales_return_creation(
            &self.rbac,
            actor,
            &req.sales_order_id,
            req.submit_for_approval,
            executor,
        )
        .await?;
        if let Some(view) = self.committed_sales_return_batch(command, req, executor).await? {
            return Ok(view);
        }

        let (mut drafts, order, application_batch_id, result, last_sequence) =
            self.prepare_batch_drafts(req, actor, executor).await?;
        let mut sequences = 1..last_sequence;
        let first_id =
            result.case_ids.first().ok_or_else(crate::errors::messages::reverse_flow::result_missing)?;
        let audit = batch_audit(actor, command, ACTION, first_id.to_string(), last_sequence)?;

        self.persist_batch_drafts(
            &mut drafts,
            application_batch_id.as_deref(),
            &order,
            command,
            actor,
            &mut sequences,
            executor,
        )
        .await?;
        if req.submit_for_approval {
            self.submit_batch_drafts(
                drafts,
                &order,
                command,
                &req.idempotency_key,
                actor,
                &mut sequences,
                executor,
            )
            .await?;
        }

        persist_log(&self.db, &audit, executor).await?;
        let view = self.load_sales_return_batch_view(&result, req, executor).await?;
        ReturnsCommandReceiptService::new(self.db.clone())
            .save_sales_return_batch(command, result, audit.base.id, executor)
            .await?;
        Ok(view)
    }

    async fn prepare_batch_drafts(
        &self,
        req: &BatchCreateSalesReturnCasesRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<(
        Vec<BatchDraft>,
        erp_sales::entity::sales_order::SalesOrder,
        Option<String>,
        SalesReturnCaseBatchResult,
        u32,
    )> {
        let mut drafts = build_batch_drafts(req, actor)?;
        let last_sequence = batch_audit_last_sequence(drafts.len(), req.submit_for_approval)?;
        let first =
            drafts.first().ok_or_else(crate::errors::messages::reverse_flow::prepare_batch_drafts_invalid)?;
        let validated = validate_sales_return_case_sources(
            &self.db,
            &first.case,
            drafts.iter().flat_map(|draft| &draft.lines),
            actor,
            executor,
        )
        .await?;
        let resolved = resolve_lines_purchase_sources(&self.db, &validated.facts, executor).await?;
        let line_sources = resolved.line_sources.into_iter().collect::<erp_query_error::Result<Vec<_>>>()?;
        validate_group_sources(&drafts, &line_sources)?;
        let order_numbers = resolved.orders.into_iter().map(|(id, order)| (id, order.purchase_no)).collect();
        sort_drafts(&mut drafts, &order_numbers)?;
        let application_batch_id = (drafts.len() > 1).then(|| format!("SRB-{}", next_id()));
        let result = SalesReturnCaseBatchResult {
            application_batch_id: application_batch_id.clone(),
            case_ids: drafts.iter().map(|draft| SalesReturnCaseId::new(draft.case.base.id.clone())).collect(),
        };
        Ok((drafts, validated.order, application_batch_id, result, last_sequence))
    }

    #[allow(clippy::too_many_arguments)]
    async fn persist_batch_drafts(
        &self,
        drafts: &mut [BatchDraft],
        application_batch_id: Option<&str>,
        order: &erp_sales::entity::sales_order::SalesOrder,
        command: &CommandReceipt,
        actor: &AuditActor,
        sequences: &mut std::ops::Range<u32>,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        for draft in drafts {
            draft.case.set_source_purchase_order(draft.declared_source.clone());
            draft.case.application_batch_id = application_batch_id.map(str::to_owned);
            apply_sales_return_pricing(
                &self.db,
                &mut draft.case,
                &mut draft.lines,
                draft.allocate_header_credit,
                executor,
            )
            .await?;
            let create_audit = batch_audit(
                actor,
                command,
                "sales_return_case.create",
                draft.case.base.id.clone(),
                sequences.next().ok_or_else(crate::errors::messages::reverse_flow::create_missing)?,
            )?;
            persist_creation(
                &mut MongoCreation {
                    db: &self.db,
                    rbac: &self.rbac,
                    case: &draft.case,
                    lines: &draft.lines,
                    order,
                    actor,
                    audit: &create_audit,
                },
                executor,
            )
            .await?;
        }
        update_sales_order_money_progress(
            &self.db,
            &SalesMoneyProgressReader::new(self.db.clone()),
            executor,
            &order.base.id.clone().into(),
            actor.id().to_owned(),
            None,
        )
        .await?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn submit_batch_drafts(
        &self,
        drafts: Vec<BatchDraft>,
        order: &erp_sales::entity::sales_order::SalesOrder,
        command: &CommandReceipt,
        idempotency_key: &str,
        actor: &AuditActor,
        sequences: &mut std::ops::Range<u32>,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        for BatchDraft { mut case, lines, .. } in drafts {
            start_sales_return_case_approval(&mut case)?;
            let submit_audit = batch_audit(
                actor,
                command,
                "sales_return_case.submit",
                case.base.id.clone(),
                sequences
                    .next()
                    .ok_or_else(crate::errors::messages::reverse_flow::submit_batch_drafts_failed)?,
            )?;
            dispatch_sales_return_case_start(
                &self.db,
                &self.rbac,
                case,
                &lines,
                order,
                actor,
                SalesReturnStartOptions {
                    command_receipt: None,
                    idempotency_key,
                    resubmission_reason: None,
                    audit: Some(submit_audit),
                },
                executor,
            )
            .await?;
        }
        Ok(())
    }

    async fn committed_sales_return_batch(
        &self,
        command: &CommandReceipt,
        req: &BatchCreateSalesReturnCasesRequest,
        executor: &mut dyn Executor,
    ) -> Result<Option<BatchCreateSalesReturnCasesView>> {
        let Some(result) = ReturnsCommandReceiptService::new(self.db.clone())
            .committed_sales_return_batch(command, executor)
            .await?
        else {
            return Ok(None);
        };
        self.load_sales_return_batch_view(&result, req, executor).await.map(Some)
    }

    async fn load_sales_return_batch_view(
        &self,
        result: &SalesReturnCaseBatchResult,
        req: &BatchCreateSalesReturnCasesRequest,
        executor: &mut dyn Executor,
    ) -> Result<BatchCreateSalesReturnCasesView> {
        Ok(ReturnsReadService::new(self.db.clone(), self.rbac.identity.clone())
            .load_sales_return_batch_approval_view(result, &req.sales_order_id, executor)
            .await?)
    }
}

fn batch_audit_last_sequence(groups: usize, submit: bool) -> Result<u32> {
    u32::try_from(groups)
        .ok()
        .and_then(|groups| groups.checked_mul(if submit { 2 } else { 1 }))
        .and_then(|children| children.checked_add(1))
        .ok_or_else(crate::errors::messages::reverse_flow::quantity_limit_limit_exceeded)
}

fn batch_audit(
    actor: &AuditActor,
    command: &CommandReceipt,
    action: &str,
    case_id: String,
    sequence: u32,
) -> Result<AuditLog> {
    Ok(actor
        .clone()
        .resource_log(action, RESOURCE, case_id)?
        .with_command_id(Some(command.id().to_owned()))?
        .with_event_sequence(sequence)?)
}

struct BatchDraft {
    declared_source: Option<PurchaseOrderId>,
    case: SalesReturnCase,
    lines: Vec<SalesReturnLine>,
    allocate_header_credit: bool,
}

fn build_batch_drafts(
    req: &BatchCreateSalesReturnCasesRequest,
    actor: &AuditActor,
) -> Result<Vec<BatchDraft>> {
    if req.groups.len() > 1 && req.groups.iter().any(|group| group.return_no.is_some()) {
        return Err(crate::errors::messages::reverse_flow::system_generate_invalid());
    }
    let mut sources = HashSet::new();
    let mut drafts = Vec::with_capacity(req.groups.len());
    for group in &req.groups {
        if !sources.insert(group.source_purchase_order_id.as_ref()) {
            return Err(crate::errors::messages::reverse_flow::purchase_order_inventory_restricted());
        }
        let allocate_header_credit =
            group.credit_amount.is_some() && group.lines.iter().all(|line| line.line_credit_amount.is_none());
        let (case, lines) = build_sales_return_case_and_lines(
            CreateSalesReturnCaseRequest {
                return_no: group.return_no.clone(),
                sales_order_id: req.sales_order_id.clone(),
                acceptance_id: req.acceptance_id.clone(),
                case_type: req.case_type,
                resolution_mode: req.resolution_mode,
                reason: req.reason.clone(),
                discovered_at: req.discovered_at,
                return_route: req.return_route,
                evidence_attachment_ids: req.evidence_attachment_ids.clone(),
                lines: group.lines.clone(),
                submit_for_approval: req.submit_for_approval,
                credit_amount: group.credit_amount,
                amount_adjustment_reason: group.amount_adjustment_reason.clone(),
                idempotency_key: None,
            },
            actor.id(),
        )?;
        drafts.push(BatchDraft {
            declared_source: group.source_purchase_order_id.clone(),
            case,
            lines,
            allocate_header_credit,
        });
    }
    Ok(drafts)
}

fn validate_group_sources(drafts: &[BatchDraft], sources: &[Option<PurchaseOrderId>]) -> Result<()> {
    let mut remaining = sources.iter();
    for draft in drafts {
        for _ in &draft.lines {
            if remaining.next() != Some(&draft.declared_source) {
                return Err(crate::errors::messages::reverse_flow::procurement_source_mismatch());
            }
        }
    }
    if remaining.next().is_some() {
        return Err(crate::errors::messages::reverse_flow::fulfillment_line_quantity_mismatch());
    }
    Ok(())
}

fn sort_drafts(drafts: &mut [BatchDraft], order_numbers: &HashMap<String, String>) -> Result<()> {
    // 来源已逐行核对；排序键只取已复核的采购单号和 ID。
    let mut keys = HashMap::new();
    for id in drafts.iter().filter_map(|draft| draft.declared_source.as_ref()) {
        let number = order_numbers
            .get(id.as_ref())
            .ok_or_else(crate::errors::messages::reverse_flow::validation_purchase_order_missing)?;
        keys.insert(id.clone(), (number.as_str(), id.to_string()));
    }
    drafts.sort_by_key(|draft| {
        let key = draft.declared_source.as_ref().and_then(|id| keys.get(id));
        (key.is_none(), key)
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;
    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, SalesOrderLineId};
    use erp_returns::dto::{CreateSalesReturnGroupRequest, CreateSalesReturnLineRequest};
    use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute};

    use super::*;

    fn request(sources: &[Option<&str>]) -> BatchCreateSalesReturnCasesRequest {
        BatchCreateSalesReturnCasesRequest {
            sales_order_id: SalesOrderId::new("sales-order"),
            acceptance_id: None,
            case_type: CaseType::Shortage,
            resolution_mode: ResolutionMode::Reship,
            reason: "shortage".into(),
            discovered_at: Instant::from_unix_secs(1_700_000_000),
            return_route: ReturnRoute::NoPhysicalReturn,
            evidence_attachment_ids: Vec::new(),
            submit_for_approval: true,
            idempotency_key: "batch-request".into(),
            groups: sources
                .iter()
                .enumerate()
                .map(|(index, id)| CreateSalesReturnGroupRequest {
                    source_purchase_order_id: id.map(PurchaseOrderId::new),
                    return_no: None,
                    lines: vec![CreateSalesReturnLineRequest {
                        sales_order_line_id: SalesOrderLineId::new("sales-line"),
                        source_fulfillment_fact_type: Some("DELIVERY".into()),
                        source_fulfillment_line_id: Some(format!("delivery-line-{index}")),
                        source_delivery_id: Some(format!("delivery-{index}")),
                        requested_quantity: "1".parse().unwrap(),
                        line_credit_amount: None,
                    }],
                    credit_amount: None,
                    amount_adjustment_reason: None,
                })
                .collect(),
        }
    }

    fn actor() -> AuditActor {
        AuditActor::new("seller".into(), "销售".into(), AccountKind::Admin)
    }

    #[test]
    fn audit_sequence_covers_all_creates_and_optional_submissions() {
        assert_eq!(batch_audit_last_sequence(3, false).unwrap(), 4);
        assert_eq!(batch_audit_last_sequence(3, true).unwrap(), 7);
        assert!(batch_audit_last_sequence(usize::MAX, true).is_err());
    }

    #[test]
    fn groups_match_every_line_and_sort_by_purchase_number_with_own_stock_last() {
        let req = request(&[None, Some("po-a"), Some("po-z")]);
        let po_a = PurchaseOrderId::new("po-a");
        let po_z = PurchaseOrderId::new("po-z");
        let mut drafts = build_batch_drafts(&req, &actor()).unwrap();
        assert!(validate_group_sources(&drafts, &[None, Some(po_z.clone()), Some(po_a.clone())]).is_err());
        assert!(validate_group_sources(&drafts, &[None, Some(po_a.clone()), Some(po_z.clone())]).is_ok());

        let numbers = HashMap::from([("po-a".into(), "PO-002".into()), ("po-z".into(), "PO-001".into())]);
        sort_drafts(&mut drafts, &numbers).unwrap();
        let sources: Vec<_> = drafts.into_iter().map(|draft| draft.declared_source).collect();
        assert_eq!(sources, vec![Some(po_z), Some(po_a), None]);
    }

    #[test]
    fn duplicate_sources_empty_groups_and_custom_split_numbers_are_rejected() {
        assert!(build_batch_drafts(&request(&[None, None]), &actor()).is_err());
        assert!(build_batch_drafts(&request(&[Some("po"), Some("po")]), &actor()).is_err());
        let mut req = request(&[None, Some("po")]);
        req.groups[0].return_no = Some("custom".into());
        assert!(build_batch_drafts(&req, &actor()).is_err());
        req.groups.truncate(1);
        let case = build_batch_drafts(&req, &actor()).unwrap().remove(0).case;
        assert_eq!(case.return_no, "custom");
        req.groups[0].lines.clear();
        assert!(req.validate().is_err());
    }
}
