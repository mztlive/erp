//! `SalesReturnCase` 审批绑定、草稿创建与编辑、提交、撤回、终审与审计的原子流程。
mod batch;
mod sources;

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use application_core::{AuditActor, CommandReceipt};
use erp_approval_runtime::approver_directory::resolve_start_approvers_for_subject;
use erp_audit::execution::persist_log;
use erp_audit::{AuditActorLogs, AuditLog};
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, SalesOrderId, SalesReturnCaseId, SalesReturnLineId};
use erp_core::money::{Amount, Quantity};
use erp_finance::entity::cost::CostStage;
use erp_fulfillment::entity::fulfillment::{CustomerAcceptanceState, DeliveryType, FulfillmentFactType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_permissions::{returns, sales_order};
use erp_read_fulfillment::fulfillment_center::purchase_source::{
    FulfillmentPurchaseSource, resolve_lines_purchase_sources,
};
use erp_read_fulfillment::fulfillment_center::repository::load_sales_return_quantity_by_fact;
use erp_read_return_facts::returns_center::evaluate_sales_return_gross_valuation;
use erp_read_returns::returns_center::ReturnsReadService;
use erp_read_returns::returns_center::dto::SalesReturnCaseApprovalView;
use erp_read_sales::sales_money_progress::SalesMoneyProgressReader;
use erp_returns::dto::{
    CancelSalesReturnCaseApprovalRequest, CreateSalesReturnCaseRequest, SubmitSalesReturnCaseRequest,
    UpdateSalesReturnCaseDraftRequest,
};
use erp_returns::entity::returns::{
    CaseType, ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseUpdate, SalesReturnLine,
    SalesReturnLineData,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::approval::{ensure_approval_subject_version, start_sales_return_case_approval};
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::sales_return::{
    build_sales_return_case_and_lines, persist_sales_return_case_with_lines,
};
use erp_returns::service::version_conflict::conflict_if_stale_version;
use erp_sales::entity::sales_order::{CommercialStatus, SalesOrder};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_workflow::DocumentRegistryExt;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::ports::OrderTaskSource;
use erp_workflow::service::approval::binding::{BindPublishedDefinitionCommand, attach_published_binding};
use erp_workflow::service::approval::business_adapter::BindingRevalidationContext;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use erp_workflow::service::approval::execution::{prepare_cancel, prepare_start};
use erp_workflow::service::approval::policy::ApprovalDomainAction;
use erp_workflow::service::document_registry::{find_approval_binding, new_registered_document};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use sources::{SourceLine, SourceRecords, load_net_accepted_quantities};
use validator::Validate;

use super::ReturnsProcess;
use super::adapter::{
    build_sales_return_snapshot, execute_sales_return_domain_action, require_sales_return_binding,
    sales_return_adapter, sales_return_object_readable, sales_return_responsible_org_id,
    sales_return_subject_ref,
};
use super::cancel_approval::{
    SalesReturnCaseCancelPersistInput, build_sales_return_case_cancel_input, load_cancel_receipt,
    load_cancel_runtime, persist_sales_return_case_cancel,
};
use super::return_cost::{
    SALES_NO_PHYSICAL_COST, record_return_or_reship_cost, resolve_no_physical_sales_unit_cost,
};
use super::return_posting::{post_sales_credit, sync_posted_sales_credit};
use super::sales_return_execution::sync_sales_order_acceptance_after_return_change;
use super::start_approval::{
    SalesReturnStartPersistInput, build_sales_return_start_input, load_bound_definition_graph_with_executor,
    load_sales_return_start_receipt, persist_sales_return_start,
};
use crate::{Error, Result, ReverseFlowPorts};

impl ReturnsProcess {
    /// 建立销售异常/退货处理单与全部明细行（跨集合事务写入），绑定 BPM 审批定义；
    /// 当 `submit_for_approval == true` 时在同一事务内直接发起 BPM 审批。
    pub async fn create_sales_return_case(
        &self,
        req: CreateSalesReturnCaseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseApprovalView> {
        req.validate()?;
        let submit_for_approval = req.submit_for_approval;
        let submit_key = req.idempotency_key.clone();
        let reallocate_lines_to_header =
            req.credit_amount.is_some() && req.lines.iter().all(|line| line.line_credit_amount.is_none());
        let command = build_create_case_command_receipt(&req, actor)?;
        let (case, lines) = build_sales_return_case_and_lines(req, actor.id())?;
        persist_created_sales_return_case(
            &self.db,
            &self.rbac,
            case,
            lines,
            reallocate_lines_to_header,
            command,
            submit_for_approval,
            submit_key,
            actor.clone(),
        )
        .await
    }

    /// 编辑草稿或已驳回状态的销售售后处理单，重算默认冲减金额，不产生执行副作用。
    pub async fn update_sales_return_case_draft(
        &self,
        id: &str,
        req: UpdateSalesReturnCaseDraftRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseApprovalView> {
        req.validate()?;
        let command = build_update_case_command_receipt(id, &req, actor)?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_owned();
        let actor = actor.clone();
        db.clone()
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::DRAFT_UPDATE_SALES_RETURN_CASE_UPDATE,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut case =
                        db.sales_return_cases().find_by_id(&case_id, executor).await?.ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::SALES_RETURN_HANDLE_NOT_FOUND
                                    .to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &sales_order::DETAIL,
                            AccessTarget::record(case.sales_order_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    if let Some(cmd) = command.as_ref()
                        && ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                            .is_some()
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_sales_return_case_approval_view(&case_id, executor)
                            .await?);
                    }

                    case.ensure_editable_draft(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let existing_lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;
                    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
                    let replacing_lines = req.lines.is_some();
                    let any_line_credit_explicit = req
                        .lines
                        .as_ref()
                        .is_some_and(|line_reqs| line_reqs.iter().any(|lr| lr.line_credit_amount.is_some()));
                    let reallocate_lines_to_header = req.credit_amount.is_some() && !any_line_credit_explicit;
                    if replacing_lines && case.confirmed_purchase_source().is_none() {
                        let original_facts =
                            collect_line_purchase_facts(&db, &case, &existing_lines, executor).await?;
                        confirm_case_purchase_source(
                            &db,
                            &mut case,
                            &original_facts,
                            HISTORICAL_MIXED_SOURCE,
                            executor,
                        )
                        .await?;
                    }
                    let mut lines = if let Some(line_reqs) = req.lines {
                        let mut built = Vec::with_capacity(line_reqs.len());
                        for lr in line_reqs {
                            if let Some(amount) = lr.line_credit_amount
                                && amount.to_decimal().is_sign_negative()
                            {
                                return Err(Error::ValidationError(
                                    crate::errors::messages::reverse_flow::LINE_AMOUNT_DISALLOWED.to_string(),
                                ));
                            }
                            let mut line = SalesReturnLine::new(
                                SalesReturnLineId::new(next_id()),
                                SalesReturnLineData {
                                    sales_return_case_id: case_id_typed.clone(),
                                    sales_order_line_id: lr.sales_order_line_id,
                                    source_fulfillment_fact_type: lr.source_fulfillment_fact_type,
                                    source_fulfillment_line_id: lr.source_fulfillment_line_id,
                                    source_delivery_id: lr.source_delivery_id,
                                    requested_quantity: lr.requested_quantity,
                                    received_quantity: None,
                                    quality_result: None,
                                    restockable_quantity: None,
                                    warehouse_id: None,
                                    reshipped_quantity: zero,
                                },
                            )?;
                            line.line_credit_amount = lr.line_credit_amount;
                            built.push(line);
                        }
                        built
                    } else {
                        existing_lines
                    };

                    case.update(
                        SalesReturnCaseUpdate {
                            case_type: req.case_type,
                            resolution_mode: req.resolution_mode,
                            reason: req.reason,
                            discovered_at: req.discovered_at,
                            return_route: req.return_route,
                            evidence_attachment_ids: req.evidence_attachment_ids,
                            ..Default::default()
                        },
                        actor.id(),
                    )?;
                    if case.resolution_mode == ResolutionMode::Reship {
                        clear_reship_credit_fields(&mut case, &mut lines);
                    } else if req.credit_amount.is_some() || req.amount_adjustment_reason.is_some() {
                        let next_credit =
                            req.credit_amount.or(if replacing_lines { None } else { case.credit_amount });
                        let next_reason =
                            req.amount_adjustment_reason.or_else(|| case.amount_adjustment_reason.clone());
                        case.set_credit_plan(next_credit, next_reason)?;
                    } else if replacing_lines {
                        case.set_credit_plan(None, case.amount_adjustment_reason.clone())?;
                    }

                    let validated =
                        validate_sales_return_case_sources(&db, &case, &lines, &actor, executor).await?;
                    confirm_case_purchase_source(
                        &db,
                        &mut case,
                        &validated.facts,
                        HISTORICAL_MIXED_SOURCE,
                        executor,
                    )
                    .await?;
                    apply_sales_return_pricing(
                        &db,
                        &mut case,
                        &mut lines,
                        reallocate_lines_to_header,
                        executor,
                    )
                    .await?;

                    db.sales_return_cases().update(&mut case, executor).await?;
                    if replacing_lines {
                        db.returns().replace_sales_return_lines(&case_id_typed, &lines, executor).await?;
                    } else {
                        for line in &mut lines {
                            db.sales_return_lines().update(line, executor).await?;
                        }
                    }

                    let audit = actor.clone().resource_log(
                        "sales_return_case.update",
                        "sales_return_case",
                        case.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, case.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_sales_return_case_approval_view(&case.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 提交销售售后处理单到 BPM 审批；冻结金额与责任组织快照。
    pub async fn submit_sales_return_case(
        &self,
        id: &str,
        mut req: SubmitSalesReturnCaseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseApprovalView> {
        req.validate()?;
        let idempotency_key = normalize_idempotency_key(&req.idempotency_key)?.as_str().to_string();
        req.idempotency_key = idempotency_key.clone();
        let cmd_receipt = CommandReceipt::from_resource_parts(
            "src-submit-",
            actor.id(),
            "sales_return_case.submit",
            "sales_return_case",
            id,
            &idempotency_key,
            vec![req.expected_version.to_string(), req.resubmission_reason.clone().unwrap_or_default()],
        )?;

        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_owned();
        let actor = actor.clone();
        db.clone()
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::SALES_RETURN_SALES_RETURN_CASE_SUBMIT,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut case =
                        db.sales_return_cases().find_by_id(&case_id, executor).await?.ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::SALES_RETURN_HANDLE_NOT_FOUND
                                    .to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &sales_order::DETAIL,
                            AccessTarget::record(case.sales_order_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    if ReturnsCommandReceiptService::new(db.clone())
                        .committed_resource_id(&cmd_receipt, executor)
                        .await?
                        .is_some()
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_sales_return_case_approval_view(&case_id, executor)
                            .await?);
                    }

                    conflict_if_stale_version(case.matches_version(req.expected_version))?;
                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let mut lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;
                    let validated =
                        validate_sales_return_case_sources(&db, &case, &lines, &actor, executor).await?;
                    let needs_source_backfill = case.confirmed_purchase_source().is_none();
                    confirm_case_purchase_source(
                        &db,
                        &mut case,
                        &validated.facts,
                        HISTORICAL_MIXED_SOURCE,
                        executor,
                    )
                    .await?;
                    apply_sales_return_pricing(&db, &mut case, &mut lines, false, executor).await?;
                    for line in &mut lines {
                        db.sales_return_lines().update(line, executor).await?;
                    }

                    if needs_source_backfill {
                        // 动态审批人在准备启动时从原事务读取已确认的来源。
                        db.sales_return_cases().update(&mut case, executor).await?;
                    }
                    start_sales_return_case_approval(&mut case)?;
                    dispatch_sales_return_case_start(
                        &db,
                        &rbac,
                        case,
                        &lines,
                        &validated.order,
                        &actor,
                        SalesReturnStartOptions {
                            command_receipt: Some(cmd_receipt),
                            idempotency_key: &idempotency_key,
                            resubmission_reason: req.resubmission_reason,
                            audit: None,
                        },
                        executor,
                    )
                    .await?;

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_sales_return_case_approval_view(&case_id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 撤回审批中的销售售后处理单，回到草稿状态。
    pub async fn cancel_sales_return_case_approval(
        &self,
        id: &str,
        req: CancelSalesReturnCaseApprovalRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseApprovalView> {
        req.validate()?;
        let idempotency_key = normalize_idempotency_key(&req.idempotency_key)?;
        let cmd_receipt = CommandReceipt::from_resource_parts(
            "src-cancel-",
            actor.id(),
            "sales_return_case.cancel_approval",
            "sales_return_case",
            id,
            idempotency_key.as_str(),
            vec![req.expected_version.to_string(), req.reason.trim().to_string()],
        )?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_owned();
        let actor = actor.clone();
        db.clone()
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::SALES_RETURN_SALES_RETURN_CASE_CANCEL_APPROVAL,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut case =
                        db.sales_return_cases().find_by_id(&case_id, executor).await?.ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::SALES_RETURN_HANDLE_NOT_FOUND
                                    .to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &sales_order::DETAIL,
                            AccessTarget::record(case.sales_order_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    if ReturnsCommandReceiptService::new(db.clone())
                        .committed_resource_id(&cmd_receipt, executor)
                        .await?
                        .is_some()
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_sales_return_case_approval_view(&case_id, executor)
                            .await?);
                    }
                    conflict_if_stale_version(case.matches_version(req.expected_version))?;

                    let adapter = sales_return_adapter()?;
                    let binding = find_approval_binding(&db, &case_id, executor).await?;
                    let binding = require_sales_return_binding(binding.as_ref())?.clone();
                    let subject = sales_return_subject_ref(&case_id)?;
                    let runtime = load_cancel_runtime(
                        &db,
                        DocumentType::SalesReturnCase,
                        &binding,
                        &subject,
                        case.approval_subject_version,
                        executor,
                    )
                    .await?;
                    let existing_receipt = load_cancel_receipt(
                        &db,
                        &runtime,
                        &req.reason,
                        actor.id(),
                        &idempotency_key,
                        executor,
                    )
                    .await?;

                    let now = Instant::now();
                    let input = build_sales_return_case_cancel_input(
                        &runtime,
                        &req.reason,
                        actor.id(),
                        &idempotency_key,
                        existing_receipt,
                        now,
                    )?;
                    let prepared = prepare_cancel(input)?;
                    execute_sales_return_domain_action(&mut case, adapter.cancel_action)?;
                    let audit = actor.clone().resource_log(
                        "sales_return_case.cancel_approval",
                        "sales_return_case",
                        case_id.clone(),
                    )?;
                    let audit_id = audit.base.id.clone();

                    persist_sales_return_case_cancel(
                        &db,
                        &rbac,
                        SalesReturnCaseCancelPersistInput {
                            case,
                            prepared,
                            open_tasks: runtime.open_tasks,
                            actor_id: actor.id().to_string(),
                            reason: req.reason,
                            now,
                            audit,
                        },
                        executor,
                    )
                    .await?;
                    ReturnsCommandReceiptService::new(db.clone())
                        .save_resource(&cmd_receipt, case_id.clone(), audit_id, executor)
                        .await?;

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_sales_return_case_approval_view(&case_id, executor)
                        .await?)
                })
            })
            .await
    }
}

/// 在审批终审通过事务内推进销售售后处理单进入执行/财务流转并派发下游待办。
pub(super) async fn apply_sales_return_case_final_approve(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case_id: &str,
    expected_subject_version: u32,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut case = db.sales_return_cases().find_by_id(case_id, executor).await?.ok_or_else(|| {
        Error::NotFound(crate::errors::messages::reverse_flow::SALES_RETURN_HANDLE_NOT_FOUND.to_string())
    })?;
    ensure_approval_subject_version(case.approval_subject_version, expected_subject_version)?;
    execute_sales_return_domain_action(&mut case, ApprovalDomainAction::SalesReturnCaseApprove)?;

    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
    let lines =
        db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor).await?;
    if lines.is_empty() {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::HANDLE_LINE_MISSING_DISALLOWED.into(),
        ));
    }
    let validated = validate_sales_return_case_sources(db, &case, &lines, actor, executor).await?;
    let order = validated.order;

    let post_credit = case.resolution_mode == ResolutionMode::ReturnRefund
        && case.return_route == ReturnRoute::NoPhysicalReturn;
    let needs_procurement = if post_credit { case.source_purchase_order_id().is_some() } else { true };
    case.stable.status = case.derive_next_status_for_return(false, false, false, needs_procurement);
    case.stable.touch(actor.id());
    if post_credit {
        let now = Instant::now();
        for line in &lines {
            let fact_type = parse_fact_type(line.source_fulfillment_fact_type.as_deref())?;
            if matches!(
                fact_type,
                FulfillmentFactType::ElectronicDelivery | FulfillmentFactType::ServiceFulfillment
            ) && let Some((unit_cost, rate, supplier_id)) =
                resolve_no_physical_sales_unit_cost(db, line, executor).await?
            {
                record_return_or_reship_cost(
                    db,
                    CostStage::Reduction,
                    supplier_id,
                    &case.sales_order_id,
                    Some(&line.sales_order_line_id),
                    unit_cost,
                    line.requested_quantity,
                    rate,
                    now,
                    SALES_NO_PHYSICAL_COST,
                    &case.base.id,
                    &line.base.id,
                    Some(format!("无实物退回电子/服务成本冲减（{}）", case.return_no)),
                    executor,
                )
                .await?;
            }
        }
        let amount =
            case.credit_amount.ok_or_else(|| Error::BusinessLogicError(crate::errors::messages::reverse_flow::POST_CONFIRMED_DIRECT_SALES_CREDIT_APPROVAL_AMOUNT_MISSING.into()))?;
        post_sales_credit(db, &mut case, amount, actor, executor).await?;
    }
    db.sales_return_cases().update(&mut case, executor).await?;

    super::sales_return_direct::assign(db, &case, &lines, executor).await?;
    super::return_tasks::assign_sales_return_tasks(db, &order, &case, &lines, executor).await?;
    if post_credit && case.source_purchase_order_id().is_some() {
        super::return_tasks::assign_no_physical_purchase_return_arrange_task(db, &case, executor).await?;
    }
    let audit =
        actor.clone().resource_log("sales_return_case.approve", "sales_return_case", case.base.id.clone())?;
    persist_log(db, &audit, executor).await?;

    if post_credit {
        sync_posted_sales_credit(db, rbac, &case, actor, executor).await?;
    } else {
        sync_sales_order_acceptance_after_return_change(
            db,
            rbac,
            &case.sales_order_id,
            actor.id(),
            false,
            executor,
        )
        .await?;
    }
    Ok(())
}

fn build_create_case_command_receipt(
    req: &CreateSalesReturnCaseRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut parts = vec![
        req.sales_order_id.to_string(),
        req.return_no.clone().unwrap_or_default(),
        req.acceptance_id.as_ref().map(ToString::to_string).unwrap_or_default(),
        req.case_type.as_str().to_string(),
        req.resolution_mode.as_str().to_string(),
        req.return_route.as_str().to_string(),
        req.reason.clone(),
        req.discovered_at.unix_secs().to_string(),
        req.evidence_attachment_ids.iter().map(ToString::to_string).collect::<Vec<_>>().join(","),
        req.submit_for_approval.to_string(),
        req.credit_amount.map(|a| a.to_string()).unwrap_or_default(),
        req.amount_adjustment_reason.clone().unwrap_or_default(),
    ];
    for line in &req.lines {
        parts.push(format!(
            "{}:{}:{}:{}:{}:{}",
            line.sales_order_line_id,
            line.source_fulfillment_fact_type.as_deref().unwrap_or(""),
            line.source_fulfillment_line_id.as_deref().unwrap_or(""),
            line.source_delivery_id.as_deref().unwrap_or(""),
            line.requested_quantity,
            line.line_credit_amount.map(|a| a.to_string()).unwrap_or_default()
        ));
    }
    CommandReceipt::from_payload(
        "src-create-",
        actor.id(),
        "sales_return_case.create",
        "sales_return_case",
        key,
        &parts,
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_update_case_command_receipt(
    id: &str,
    req: &UpdateSalesReturnCaseDraftRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut parts = vec![
        req.expected_version.to_string(),
        req.case_type.map(|v| v.as_str().to_string()).unwrap_or_default(),
        req.resolution_mode.map(|v| v.as_str().to_string()).unwrap_or_default(),
        req.return_route.map(|v| v.as_str().to_string()).unwrap_or_default(),
        req.reason.clone().unwrap_or_default(),
        req.discovered_at.map(|v| v.unix_secs().to_string()).unwrap_or_default(),
        match req.evidence_attachment_ids.as_ref() {
            None => "none".to_string(),
            Some(ids) => {
                format!("some:{}", ids.iter().map(ToString::to_string).collect::<Vec<_>>().join(","))
            },
        },
        req.credit_amount.map(|v| v.to_string()).unwrap_or_default(),
        req.amount_adjustment_reason.clone().unwrap_or_default(),
        req.lines.is_some().to_string(),
    ];
    if let Some(lines) = req.lines.as_ref() {
        for line in lines {
            parts.push(format!(
                "{}:{}:{}:{}:{}:{}",
                line.sales_order_line_id,
                line.source_fulfillment_fact_type.as_deref().unwrap_or(""),
                line.source_fulfillment_line_id.as_deref().unwrap_or(""),
                line.source_delivery_id.as_deref().unwrap_or(""),
                line.requested_quantity,
                line.line_credit_amount.map(|a| a.to_string()).unwrap_or_default()
            ));
        }
    }
    CommandReceipt::from_resource_parts(
        "src-update-",
        actor.id(),
        "sales_return_case.update",
        "sales_return_case",
        id,
        key,
        parts,
    )
    .map(Some)
    .map_err(Error::from)
}

pub(super) struct ReturnAmountLabels {
    pub negative_line: &'static str,
    pub exceed_line: &'static str,
    pub exceed_header: &'static str,
    pub sum_mismatch: &'static str,
    pub reason_required: &'static str,
}

/// 统一校验并调和退货单整单与逐行拟红字金额不变式：
/// 1) 逐行金额非负且不超过原行参考含税金额；
/// 2) 仅改明细行金额时整单自动由明细合计带出；
/// 3) 同时提供明细与整单金额时必须精确相等；
/// 4) 仅微调整单金额时按参考占比分摊回明细行，确保落库行合计与整单恒一致；
/// 5) 最终整单金额偏离参考合计时必须提供非空金额调整说明。
pub(super) fn reconcile_return_amounts(
    line_defaults: &[Amount],
    line_inputs: &[Option<Amount>],
    header_amount: Option<Amount>,
    reallocate_lines_to_header: bool,
    amount_adjustment_reason: Option<&str>,
    labels: &ReturnAmountLabels,
) -> Result<(Amount, Vec<Amount>)> {
    let zero = Amount::zero().to_decimal();
    let expected_dec = line_defaults.iter().fold(zero, |acc, d| acc + d.to_decimal());
    let expected_total = Amount::try_from(expected_dec.round_dp(2))?;

    if !reallocate_lines_to_header {
        for (input, default) in line_inputs.iter().zip(line_defaults) {
            if let Some(amt) = *input {
                if amt.to_decimal().is_sign_negative() {
                    return Err(Error::ValidationError(labels.negative_line.to_string()));
                }
                if amt > *default {
                    return Err(Error::ValidationError(labels.exceed_line.to_string()));
                }
            }
        }
    }

    let any_line_explicit = !reallocate_lines_to_header && line_inputs.iter().any(Option::is_some);
    let (final_header, final_lines) = if reallocate_lines_to_header {
        let chosen = header_amount.unwrap_or(expected_total);
        if chosen.to_decimal().is_sign_negative() {
            return Err(Error::ValidationError(labels.negative_line.to_string()));
        }
        if chosen > expected_total {
            return Err(Error::ValidationError(labels.exceed_header.to_string()));
        }
        let allocated = allocate_proportionally(line_defaults, chosen)?;
        (chosen, allocated)
    } else if any_line_explicit {
        let resolved: Vec<Amount> =
            line_inputs.iter().zip(line_defaults).map(|(input, default)| input.unwrap_or(*default)).collect();
        let sum_dec = resolved.iter().fold(zero, |acc, a| acc + a.to_decimal());
        let sum_amount = Amount::try_from(sum_dec.round_dp(2))?;
        let final_header = match header_amount {
            Some(chosen) => {
                if chosen.to_decimal().is_sign_negative() {
                    return Err(Error::ValidationError(labels.negative_line.to_string()));
                }
                if chosen > expected_total {
                    return Err(Error::ValidationError(labels.exceed_header.to_string()));
                }
                if sum_amount != chosen {
                    return Err(Error::ValidationError(labels.sum_mismatch.to_string()));
                }
                chosen
            },
            None => sum_amount,
        };
        (final_header, resolved)
    } else {
        match header_amount {
            Some(chosen) => {
                if chosen.to_decimal().is_sign_negative() {
                    return Err(Error::ValidationError(labels.negative_line.to_string()));
                }
                if chosen > expected_total {
                    return Err(Error::ValidationError(labels.exceed_header.to_string()));
                }
                let allocated = allocate_proportionally(line_defaults, chosen)?;
                (chosen, allocated)
            },
            None => (expected_total, line_defaults.to_vec()),
        }
    };

    if final_header != expected_total && amount_adjustment_reason.is_none_or(|s| s.trim().is_empty()) {
        return Err(Error::ValidationError(labels.reason_required.to_string()));
    }
    Ok((final_header, final_lines))
}

fn allocate_proportionally(line_defaults: &[Amount], target: Amount) -> Result<Vec<Amount>> {
    let zero = Amount::zero().to_decimal();
    let total_default = line_defaults.iter().fold(zero, |acc, d| acc + d.to_decimal());
    let target_dec = target.to_decimal();
    if target_dec == total_default {
        return Ok(line_defaults.to_vec());
    }
    if target_dec.is_zero() || total_default.is_zero() {
        return Ok(vec![Amount::zero(); line_defaults.len()]);
    }
    let mut allocated: Vec<_> = line_defaults
        .iter()
        .map(|d| {
            let raw = (d.to_decimal() * target_dec / total_default).round_dp(2);
            raw.min(d.to_decimal()).max(zero)
        })
        .collect();
    let allocated_sum = allocated.iter().copied().fold(zero, |acc, v| acc + v);
    let mut residual = target_dec - allocated_sum;
    if residual > zero {
        for (slot, cap) in allocated.iter_mut().rev().zip(line_defaults.iter().rev()) {
            if residual.is_zero() {
                break;
            }
            let room = cap.to_decimal() - *slot;
            if room > zero {
                let add = residual.min(room);
                *slot += add;
                residual -= add;
            }
        }
    } else if residual < zero {
        let mut excess = -residual;
        for slot in allocated.iter_mut().rev() {
            if excess.is_zero() {
                break;
            }
            if *slot > zero {
                let sub = excess.min(*slot);
                *slot -= sub;
                excess -= sub;
            }
        }
    }
    allocated.into_iter().map(|d| Amount::try_from(d).map_err(Error::from)).collect()
}

fn clear_reship_credit_fields(case: &mut SalesReturnCase, lines: &mut [SalesReturnLine]) {
    case.credit_amount = None;
    case.amount_adjustment_reason = None;
    for line in lines {
        line.line_credit_amount = None;
        line.reference_unit_price_gross = None;
    }
}

const SALES_RETURN_AMOUNT_LABELS: ReturnAmountLabels = ReturnAmountLabels {
    negative_line: "明细拟红字冲减金额不能为负数",
    exceed_line: "明细拟红字冲减金额不得超过原销售明细的退货含税金额",
    exceed_header: "拟红字冲减金额不得超过原销售明细的退货含税金额",
    sum_mismatch: "明细拟红字冲减金额合计与整单金额不一致",
    reason_required: "修改拟红字冲减金额与参考合计不一致时，必须填写金额调整说明",
};

// 计算参考单价与默认红字冲减金额；校验行金额范围与整单合计一致；补发模式清空红字金额字段。
async fn apply_sales_return_pricing(
    db: &Database,
    case: &mut SalesReturnCase,
    lines: &mut [SalesReturnLine],
    reallocate_lines_to_header: bool,
    executor: &mut dyn Executor,
) -> Result<()> {
    if case.resolution_mode == ResolutionMode::Reship {
        clear_reship_credit_fields(case, lines);
        return Ok(());
    }
    let valuation = evaluate_sales_return_gross_valuation(db, case, lines, executor).await?;
    let mut line_defaults = Vec::with_capacity(lines.len());
    let mut line_inputs = Vec::with_capacity(lines.len());
    for line in lines.iter_mut() {
        let (unit_price, line_default) =
            valuation.line_valuations.get(&line.base.id).copied().unwrap_or((None, Amount::zero()));
        line.reference_unit_price_gross = unit_price;
        line_defaults.push(line_default);
        line_inputs.push(line.line_credit_amount);
    }
    let (final_header, final_lines) = reconcile_return_amounts(
        &line_defaults,
        &line_inputs,
        case.credit_amount,
        reallocate_lines_to_header,
        case.amount_adjustment_reason.as_deref(),
        &SALES_RETURN_AMOUNT_LABELS,
    )?;
    case.credit_amount = Some(final_header);
    for (line, amt) in lines.iter_mut().zip(final_lines) {
        line.line_credit_amount = Some(amt);
    }
    Ok(())
}

// 构造销售售后处理单绑定命令，组织与订单范围事实取自原销售单。
fn sales_return_case_bind_command(
    case: &SalesReturnCase,
    order: &SalesOrder,
    creator_id: &str,
) -> Result<BindPublishedDefinitionCommand> {
    Ok(BindPublishedDefinitionCommand {
        document_type: DocumentType::SalesReturnCase,
        business_object_id: case.base.id.clone(),
        business_object_version: case.base.version,
        context: BindingRevalidationContext::new(
            sales_return_responsible_org_id(order.settlement_party_id.as_ref())?,
            creator_id.to_string(),
        )
        .with_order_source(Some(OrderTaskSource::Sales(order.base.id.clone())))
        .with_business_org_unit_id(Some(order.business_org_unit_id.clone()))
        .with_scope_owner_user_id(Some(order.sales_owner_user_id.clone())),
    })
}

async fn persist_bound_sales_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let _ = sales_return_object_readable(
        &bind_command.context.organization_id,
        &bind_command.context.creator_id,
    )?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    let binding = binding.ok_or_else(|| {
        Error::Internal(crate::errors::messages::reverse_flow::HANDLE_BINDING_REQUIRED.to_string())
    })?;
    attach_published_binding(&mut document, binding)?;
    db.business_documents().create(&document, executor).await?;
    Ok(())
}

// 为已构造销售售后处理单登记 `BusinessDocument` 并绑定已发布 BPM 审批定义。
pub(super) async fn register_created_sales_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case: &SalesReturnCase,
    order: &SalesOrder,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let bind_command = sales_return_case_bind_command(case, order, actor.id())?;
    let document =
        new_registered_document(&case.base.id, DocumentType::SalesReturnCase, case.return_no.clone())
            .map_err(crate::Error::from)?;
    persist_bound_sales_return_document(db, rbac, document, &bind_command, actor, executor).await
}

struct SalesReturnStartOptions<'a> {
    command_receipt: Option<CommandReceipt>,
    idempotency_key: &'a str,
    resubmission_reason: Option<String>,
    audit: Option<AuditLog>,
}

#[allow(clippy::too_many_arguments)]
async fn dispatch_sales_return_case_start(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case: SalesReturnCase,
    lines: &[SalesReturnLine],
    order: &SalesOrder,
    actor: &AuditActor,
    options: SalesReturnStartOptions<'_>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let SalesReturnStartOptions { command_receipt, idempotency_key, resubmission_reason, audit } = options;
    let adapter = sales_return_adapter()?;
    let id = case.base.id.clone();
    let binding = find_approval_binding(db, &id, executor).await?;
    let binding = require_sales_return_binding(binding.as_ref())?.clone();
    let subject = sales_return_subject_ref(&id)?;
    let organization_id = sales_return_responsible_org_id(order.settlement_party_id.as_ref())?;
    let now = Instant::now();
    let snapshot_payload = build_sales_return_snapshot(
        &case,
        lines,
        order.customer_id.clone(),
        &organization_id,
        actor.id(),
        now,
    )?;

    let existing_receipt = load_sales_return_start_receipt(
        db,
        &subject,
        case.approval_subject_version,
        idempotency_key,
        executor,
    )
    .await?;
    let graph =
        load_bound_definition_graph_with_executor(db, DocumentType::SalesReturnCase, &binding, executor)
            .await?;
    let graph = resolve_start_approvers_for_subject(
        db,
        &rbac.identity,
        graph,
        actor.id(),
        subject.subject_id(),
        existing_receipt.as_ref(),
        executor,
    )
    .await?;
    let prepared =
        prepare_start(build_sales_return_start_input(super::start_approval::ReverseStartInput {
            resubmission_reason: resubmission_reason.clone(),
            graph,
            binding: &binding,
            subject,
            subject_version: case.approval_subject_version,
            actor_id: actor.id(),
            organization_id: &organization_id,
            idempotency_key,
            receipt: existing_receipt,
            now,
        })?)?;

    persist_sales_return_start(
        db,
        rbac,
        SalesReturnStartPersistInput {
            command_receipt,
            resubmission_reason,
            audit,
            case,
            actor: actor.clone(),
            id,
            snapshot_payload,
            prepared,
            owner_role: adapter.owner_role,
            organization_id,
            now,
        },
        executor,
    )
    .await
}

async fn require_sales_return_creation(
    rbac: &ReverseFlowPorts,
    actor: &AuditActor,
    sales_order_id: &SalesOrderId,
    submit_for_approval: bool,
    executor: &mut dyn Executor,
) -> Result<()> {
    rbac.identity
        .require(actor, &returns::SALES_RETURN_SALES_RETURN_CASE_CREATE, AccessTarget::Operation, executor)
        .await?;
    rbac.identity
        .require(actor, &sales_order::DETAIL, AccessTarget::record(sales_order_id.as_ref())?, executor)
        .await?;
    if submit_for_approval {
        rbac.identity
            .require(
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_SUBMIT,
                AccessTarget::Operation,
                executor,
            )
            .await?;
    }
    Ok(())
}

// 在创建事务内校验销售单与来源履约事实、绑定 BPM、写入草稿单和全部明细，按需直接发起审批。
#[allow(clippy::too_many_arguments)]
async fn persist_created_sales_return_case(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut case: SalesReturnCase,
    mut lines: Vec<SalesReturnLine>,
    reallocate_lines_to_header: bool,
    command: Option<CommandReceipt>,
    submit_for_approval: bool,
    submit_key: Option<String>,
    actor: AuditActor,
) -> Result<SalesReturnCaseApprovalView> {
    let audit =
        actor.clone().resource_log("sales_return_case.create", "sales_return_case", case.base.id.clone())?;

    let db = db.clone();
    let rbac = rbac.clone();
    let client = db.client().clone();
    client
        .with_transaction(move |executor| {
            Box::pin(async move {
                require_sales_return_creation(
                    &rbac,
                    &actor,
                    &case.sales_order_id,
                    submit_for_approval,
                    executor,
                )
                .await?;

                if let Some(cmd) = command.as_ref()
                    && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                        .committed_resource_id(cmd, executor)
                        .await?
                {
                    return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_sales_return_case_approval_view(&committed_id, executor)
                        .await?);
                }

                let validated =
                    validate_sales_return_case_sources(&db, &case, &lines, &actor, executor).await?;
                confirm_case_purchase_source(&db, &mut case, &validated.facts, CREATE_MIXED_SOURCE, executor)
                    .await?;
                let order = validated.order;
                apply_sales_return_pricing(&db, &mut case, &mut lines, reallocate_lines_to_header, executor)
                    .await?;

                let mut creation = MongoCreation {
                    db: &db,
                    rbac: &rbac,
                    case: &case,
                    lines: &lines,
                    order: &order,
                    actor: &actor,
                    audit: &audit,
                };
                persist_creation(&mut creation, executor).await?;
                update_sales_order_money_progress(
                    &db,
                    &SalesMoneyProgressReader::new(db.clone()),
                    executor,
                    &case.sales_order_id,
                    actor.id().to_string(),
                    None,
                )
                .await?;
                if let Some(cmd) = command.as_ref() {
                    ReturnsCommandReceiptService::new(db.clone())
                        .save_resource(cmd, case.base.id.clone(), audit.base.id.clone(), executor)
                        .await?;
                }

                if submit_for_approval {
                    let key = submit_key
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(|| format!("create-submit-{}", case.base.id));
                    let normalized = normalize_idempotency_key(&key)?.as_str().to_string();
                    start_sales_return_case_approval(&mut case)?;
                    dispatch_sales_return_case_start(
                        &db,
                        &rbac,
                        case.clone(),
                        &lines,
                        &order,
                        &actor,
                        SalesReturnStartOptions {
                            command_receipt: None,
                            idempotency_key: &normalized,
                            resubmission_reason: None,
                            audit: None,
                        },
                        executor,
                    )
                    .await?;
                }

                Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                    .load_sales_return_case_approval_view(&case.base.id, executor)
                    .await?)
            })
        })
        .await
}

// 校验退货/异常处理单关联的销售单、销售明细及可选来源履约事实数量上限。
async fn validate_sales_return_case_sources<'a>(
    db: &Database,
    case: &SalesReturnCase,
    lines: impl IntoIterator<Item = &'a SalesReturnLine> + Send,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<ValidatedReturnSources> {
    let mut order =
        db.sales_orders().find_by_id(case.sales_order_id.as_ref(), executor).await?.ok_or_else(|| {
            Error::NotFound(crate::errors::messages::reverse_flow::SALES_ORDER_NOT_FOUND.to_string())
        })?;
    if order.commercial_status != CommercialStatus::Effective {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::SALES_ORDER_VOID_NOT_EFFECTIVE.to_string(),
        ));
    }
    if let Some(acceptance_id) = case.acceptance_id.as_ref() {
        let acceptance =
            db.customer_acceptances().find_by_id(acceptance_id.as_ref(), executor).await?.ok_or_else(
                || {
                    Error::NotFound(
                        crate::errors::messages::reverse_flow::CUSTOMER_ACCEPTANCE_NOT_FOUND.to_string(),
                    )
                },
            )?;
        if acceptance.sales_order_id != case.sales_order_id {
            return Err(Error::ValidationError(
                crate::errors::messages::reverse_flow::CUSTOMER_ACCEPTANCE_INVALID.to_string(),
            ));
        }
        if acceptance.status != CustomerAcceptanceState::Posted {
            return Err(Error::ValidationError(
                crate::errors::messages::reverse_flow::CUSTOMER_ACCEPTANCE_REQUIRED.to_string(),
            ));
        }
    }
    // 与验收过账、冲正和同批次售后建单竞争同一销售单写入。
    order.advance_procurement_guard(actor.id())?;
    db.sales_orders().update(&mut order, executor).await?;
    let revision_id = order.stable.current_revision_id.clone().ok_or_else(|| {
        Error::ValidationError(
            crate::errors::messages::reverse_flow::SALES_ORDER_EFFECTIVE_REVISION_UNAVAILABLE.to_string(),
        )
    })?;
    let revision_lines =
        db.sales_order_revision_lines().list_lines_by_revision(&revision_id.into(), executor).await?;
    let valid_sales_lines: HashSet<&str> =
        revision_lines.iter().map(|line| line.sales_order_line_id.as_ref()).collect();

    let source_lines = lines.into_iter().map(SourceLine::new).collect::<Result<Vec<_>>>()?;
    if source_lines.iter().any(|source| !valid_sales_lines.contains(source.line.sales_order_line_id.as_ref()))
    {
        return Err(Error::ValidationError(crate::errors::messages::reverse_flow::RETURN_LINE_FAILED.into()));
    }
    let records = SourceRecords::load(db, &source_lines, executor).await?;
    let accepted = load_net_accepted_quantities(db, &source_lines, executor).await?;
    let after_acceptance = case.case_type == CaseType::Return;
    let already_requested =
        load_sales_return_quantity_by_fact(db, &case.sales_order_id, after_acceptance, executor).await?;
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let mut batch_requested_by_fact = HashMap::new();
    let mut facts = Vec::with_capacity(source_lines.len());

    for source in source_lines {
        let validated = records.validate(&source, &case.sales_order_id)?;
        validate_return_case_combination(
            source.kind,
            validated.delivery_type,
            case.case_type,
            case.resolution_mode,
            case.return_route,
        )?;

        let net_accepted = accepted.get(&(source.kind, source.id)).copied().unwrap_or(zero);
        let already_released = already_requested.get(source.id).copied().unwrap_or(zero);
        let in_request = batch_requested_by_fact.get(source.id).copied().unwrap_or(zero);
        let requested = in_request.to_decimal() + source.line.requested_quantity.to_decimal();

        validate_case_quantity(
            case.case_type,
            validated.quantity,
            net_accepted,
            Quantity::try_from(already_released.to_decimal() + requested)?,
        )?;
        facts.push(validated.purchase_source);
        batch_requested_by_fact.insert(source.id, Quantity::try_from(requested)?);
    }
    Ok(ValidatedReturnSources { order, facts })
}

struct ValidatedReturnSources {
    pub order: SalesOrder,
    pub facts: Vec<FulfillmentPurchaseSource>,
}

const CREATE_MIXED_SOURCE: &str = "所选明细涉及多个原采购单或混合自有库存，请使用批量拆单方式提交";
const HISTORICAL_MIXED_SOURCE: &str = "该历史草稿混合了多个原采购单的商品，请作废后重新发起以自动拆单";

async fn confirm_case_purchase_source(
    db: &Database,
    case: &mut SalesReturnCase,
    facts: &[FulfillmentPurchaseSource],
    mixed_source_error: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let resolved = resolve_lines_purchase_sources(db, facts, executor).await?;
    let line_sources = resolved.line_sources.into_iter().collect::<erp_read_core::Result<Vec<_>>>()?;
    let mut sources = line_sources.into_iter();
    let source = sources.next().ok_or_else(|| {
        Error::ValidationError(
            crate::errors::messages::reverse_flow::CONFIRM_CASE_PURCHASE_SOURCE_RETURN_LINE_FAILED.into(),
        )
    })?;
    ensure_case_purchase_source(
        case.confirmed_purchase_source(),
        source.as_ref(),
        sources,
        mixed_source_error,
    )?;
    case.set_source_purchase_order(source);
    Ok(())
}

fn ensure_case_purchase_source(
    confirmed: Option<Option<&PurchaseOrderId>>,
    first: Option<&PurchaseOrderId>,
    remaining: impl IntoIterator<Item = Option<PurchaseOrderId>>,
    mixed_source_error: &str,
) -> Result<()> {
    let mixed = remaining.into_iter().any(|source| source.as_ref() != first);
    match confirmed {
        Some(stored) if mixed || stored != first => {
            return Err(Error::BusinessLogicError(
                crate::errors::messages::reverse_flow::LINE_PROCUREMENT_REQUIRED.into(),
            ));
        },
        None if mixed => return Err(Error::BusinessLogicError(mixed_source_error.into())),
        _ => {},
    }
    Ok(())
}

async fn collect_line_purchase_facts(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<Vec<FulfillmentPurchaseSource>> {
    let source_lines = lines.iter().map(SourceLine::new).collect::<Result<Vec<_>>>()?;
    let records = SourceRecords::load(db, &source_lines, executor).await?;
    source_lines
        .iter()
        .map(|source| records.match_source(source, &case.sales_order_id).map(|fact| fact.purchase_source()))
        .collect()
}

/// 校验 `(来源履约类型, 发货方式, 处理类型, 处置方式, 退回路线)` 组合合法性：
/// - `DELIVERY` (`WarehouseShip`)：`reject`/`shortage`/`return`；`shortage` 仅 `no_physical_return`；其余支持 `company_warehouse`/`no_physical_return`（禁用 `direct_to_supplier`）；支持 `return_refund`/`reship`；
/// - `DELIVERY` (`SupplierDirect`)：`reject`/`shortage`/`return`；`shortage` 仅 `no_physical_return`；其余支持 `direct_to_supplier`/`company_warehouse`/`no_physical_return`；支持 `return_refund`/`reship`；
/// - `ELECTRONIC_DELIVERY`：`reject`/`shortage`/`return`；仅 `no_physical_return`；支持 `return_refund`/`reship`；
/// - `SERVICE_FULFILLMENT`：`service_failed`/`shortage`/`return`；仅 `no_physical_return`；支持 `return_refund`/`reship`。
pub(super) fn validate_return_case_combination(
    fact_type: FulfillmentFactType,
    delivery_type: Option<DeliveryType>,
    case_type: CaseType,
    _resolution_mode: ResolutionMode,
    return_route: ReturnRoute,
) -> Result<()> {
    if case_type == CaseType::Shortage && return_route != ReturnRoute::NoPhysicalReturn {
        return Err(Error::ValidationError(
            crate::errors::messages::reverse_flow::SELECTION_SUPPLIER_DISALLOWED.into(),
        ));
    }
    match fact_type {
        FulfillmentFactType::Delivery => {
            if !matches!(case_type, CaseType::Reject | CaseType::Shortage | CaseType::Return) {
                return Err(Error::ValidationError(
                    crate::errors::messages::reverse_flow::SHIPMENT_BATCH_UNSUPPORTED.into(),
                ));
            }
            if delivery_type == Some(DeliveryType::WarehouseShip)
                && return_route == ReturnRoute::DirectToSupplier
            {
                return Err(Error::ValidationError(
                    crate::errors::messages::reverse_flow::SHIPMENT_BATCH_DISALLOWED.into(),
                ));
            }
            Ok(())
        },
        FulfillmentFactType::ElectronicDelivery => {
            if !matches!(case_type, CaseType::Reject | CaseType::Shortage | CaseType::Return) {
                return Err(Error::ValidationError(
                    crate::errors::messages::reverse_flow::BATCH_RETURN_UNSUPPORTED.into(),
                ));
            }
            if return_route != ReturnRoute::NoPhysicalReturn {
                return Err(Error::ValidationError(
                    crate::errors::messages::reverse_flow::PRODUCT_SELECTION_RESTRICTED.into(),
                ));
            }
            Ok(())
        },
        FulfillmentFactType::ServiceFulfillment => {
            if !matches!(case_type, CaseType::ServiceFailed | CaseType::Shortage | CaseType::Return) {
                return Err(Error::ValidationError(
                    crate::errors::messages::reverse_flow::SERVICE_BATCH_UNSUPPORTED.into(),
                ));
            }
            if return_route != ReturnRoute::NoPhysicalReturn {
                return Err(Error::ValidationError(
                    crate::errors::messages::reverse_flow::SERVICE_PRODUCT_RESTRICTED.into(),
                ));
            }
            Ok(())
        },
    }
}

fn validate_case_quantity(
    kind: CaseType,
    shipped: Quantity,
    accepted: Quantity,
    requested_total: Quantity,
) -> Result<()> {
    let accepted = accepted.to_decimal();
    let (cap, error) = if kind == CaseType::Return {
        (accepted, "退货数量超过该批次已验收且尚未退货的数量")
    } else {
        (
            shipped.to_decimal() - accepted,
            "申请数量超过该批次尚未验收且尚未登记异常的数量。已验收后实际退回请登记退货",
        )
    };
    if requested_total.to_decimal() > cap {
        return Err(Error::ValidationError(error.into()));
    }
    Ok(())
}

pub(super) fn parse_fact_type(raw: Option<&str>) -> Result<FulfillmentFactType> {
    match raw.map(str::trim).unwrap_or("DELIVERY") {
        "DELIVERY" | "delivery" => Ok(FulfillmentFactType::Delivery),
        "ELECTRONIC_DELIVERY" | "electronic_delivery" => Ok(FulfillmentFactType::ElectronicDelivery),
        "SERVICE_FULFILLMENT" | "service_fulfillment" => Ok(FulfillmentFactType::ServiceFulfillment),
        _ => Err(Error::ValidationError(
            crate::errors::messages::reverse_flow::SOURCE_FULFILLMENT_UNSUPPORTED.to_string(),
        )),
    }
}

/// 无审批创建的既有写入边界；每一步复用调用方 Executor，首错停止。
#[async_trait::async_trait]
trait CreationSteps: Send {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()>;
    async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()>;
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()>;
}

async fn persist_creation(steps: &mut impl CreationSteps, executor: &mut dyn Executor) -> Result<()> {
    steps.register_document(executor).await?;
    steps.persist_return(executor).await?;
    steps.audit(executor).await
}

struct MongoCreation<'a> {
    db: &'a Database,
    rbac: &'a ReverseFlowPorts,
    case: &'a SalesReturnCase,
    lines: &'a [SalesReturnLine],
    order: &'a SalesOrder,
    actor: &'a AuditActor,
    audit: &'a erp_audit::AuditLog,
}

#[async_trait::async_trait]
impl CreationSteps for MongoCreation<'_> {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
        register_created_sales_return_document(
            self.db, self.rbac, self.case, self.order, self.actor, executor,
        )
        .await
    }
    async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_sales_return_case_with_lines(self.db, self.case, self.lines, executor).await?;
        Ok(())
    }
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_log(self.db, self.audit, executor).await?;
        Ok(())
    }
}

#[cfg(test)]
mod sales_return_case_approval_binding_tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use erp_core::common::time::Instant;
    use erp_core::ids::{
        CustomerAccountId, FileAssetId, PartyId, SalesOrderId, SalesOrderLineId, SalesReturnCaseId,
        SalesReturnLineId,
    };
    use erp_core::money::{Amount, Quantity, UnitPrice};
    use erp_returns::dto::{CreateSalesReturnLineRequest, UpdateSalesReturnCaseDraftRequest};
    use erp_returns::entity::returns::{
        CaseType, ResolutionMode, ReturnRoute, SalesReturnCaseData, SalesReturnLine, SalesReturnLineData,
    };
    use erp_sales::entity::sales_order::{BusinessType, OriginSystem, SalesOrder, SalesOrderData};
    use erp_workflow::ports::OrderTaskSource;
    use erp_workflow::service::approval::binding::{
        BindingDecision, attach_published_binding, binding_decision, binding_from_published,
    };
    use erp_workflow::service::approval::policy::{DocumentApprovalPolicy, policy_of};
    use erp_workflow::service::document_registry::new_registered_document;

    use super::{
        DocumentType, SALES_RETURN_AMOUNT_LABELS, SalesReturnCase, build_update_case_command_receipt,
        clear_reship_credit_fields, reconcile_return_amounts, sales_return_adapter,
        sales_return_case_bind_command,
    };

    fn draft_case() -> SalesReturnCase {
        SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "破损".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                return_route: ReturnRoute::CompanyWarehouse,
                evidence_attachment_ids: Vec::new(),
            },
            "admin-1",
        )
        .expect("草稿必须可构造")
    }

    fn sample_sales_order() -> SalesOrder {
        SalesOrder::new(
            SalesOrderId::new("so-1"),
            SalesOrderData {
                business_org_unit_id: "dept-sales-1".into(),
                sales_owner_user_id: "sales-owner-1".into(),
                order_no: "SO-1".into(),
                business_type: BusinessType::GoodsService,
                origin_system: OriginSystem::Erp,
                source_identity_id: None,
                customer_id: CustomerAccountId::new("cust-1"),
                contract_id: None,
                settlement_party_id: PartyId::new("org-settlement-1"),
                source_status_code: None,
            },
            "admin-1",
        )
        .expect("销售单必须可构造")
    }

    #[test]
    fn case_source_is_immutable_and_historical_mixed_sources_are_rejected() {
        use super::{HISTORICAL_MIXED_SOURCE, PurchaseOrderId, ensure_case_purchase_source};

        let po = PurchaseOrderId::new("po-1");
        let other_po = PurchaseOrderId::new("po-2");
        assert!(
            ensure_case_purchase_source(None, Some(&po), [Some(po.clone())], HISTORICAL_MIXED_SOURCE).is_ok()
        );
        assert!(ensure_case_purchase_source(None, None, [None], HISTORICAL_MIXED_SOURCE).is_ok());
        assert!(matches!(
            ensure_case_purchase_source(None, Some(&po), [None], HISTORICAL_MIXED_SOURCE),
            Err(crate::Error::BusinessLogicError(reason)) if reason == HISTORICAL_MIXED_SOURCE
        ));
        assert!(ensure_case_purchase_source(Some(None), Some(&po), [], HISTORICAL_MIXED_SOURCE).is_err());
        assert!(
            ensure_case_purchase_source(Some(Some(&po)), Some(&other_po), [], HISTORICAL_MIXED_SOURCE)
                .is_err()
        );
        assert!(
            ensure_case_purchase_source(
                Some(Some(&po)),
                Some(&po),
                [Some(other_po)],
                HISTORICAL_MIXED_SOURCE
            )
            .is_err()
        );
    }

    #[test]
    fn sales_return_case_policy_and_adapter_require_bpm_approval() {
        let policy = policy_of(DocumentType::SalesReturnCase).expect("销售退货政策必须存在");
        let DocumentApprovalPolicy::ProcessRequired(required) = &policy else {
            panic!("销售退货必须是 PROCESS_REQUIRED");
        };
        assert_eq!(required.document_type, DocumentType::SalesReturnCase);
        assert_eq!(required.process_kind, ProcessKind::SalesReturnCase);
        assert_eq!(binding_decision(policy.requirement()), BindingDecision::RequirePublished);
        sales_return_adapter().expect("销售售后处理单必须已注册完整审批适配器");
    }

    #[test]
    fn create_binds_published_definition_with_order_facts_against_settlement_org() {
        let case = draft_case();
        let order = sample_sales_order();
        let command = sales_return_case_bind_command(&case, &order, "admin-1").expect("绑定命令");
        assert_eq!(command.document_type, DocumentType::SalesReturnCase);
        assert_eq!(command.business_object_id, case.base.id);
        assert_eq!(command.context.organization_id, "org-settlement-1");
        assert_eq!(command.context.order_source, Some(OrderTaskSource::Sales("so-1".into())));
        assert_eq!(command.context.business_org_unit_id.as_deref(), Some("dept-sales-1"));
        assert_eq!(command.context.scope_owner_user_id.as_deref(), Some("sales-owner-1"));
        command
            .context
            .ensure_order_facts(command.document_type)
            .expect("销售退货绑定上下文必须通过订单事实校验");

        let mut document =
            new_registered_document(&case.base.id, DocumentType::SalesReturnCase, case.return_no.clone())
                .expect("可注册");
        let binding =
            binding_from_published(ApprovalProcessDefinitionId::new("def-1"), 1, Instant::from_unix_secs(10))
                .expect("测试绑定");
        attach_published_binding(&mut document, binding.clone()).expect("绑定成功");
        assert_eq!(document.approval_binding, Some(binding));
    }

    #[test]
    fn reconcile_return_amounts_enforces_line_bounds_header_consistency_and_allocation() {
        let amt = |s: &str| s.parse::<Amount>().unwrap();
        let defaults = [amt("60.00"), amt("40.00")];

        // 1) 拒绝负数与超原行参考含税金额的逐行输入。
        assert!(
            reconcile_return_amounts(
                &defaults,
                &[Some(amt("-1.00")), None],
                None,
                false,
                Some("折让"),
                &SALES_RETURN_AMOUNT_LABELS,
            )
            .is_err()
        );
        assert!(
            reconcile_return_amounts(
                &defaults,
                &[Some(amt("60.01")), None],
                None,
                false,
                Some("折让"),
                &SALES_RETURN_AMOUNT_LABELS,
            )
            .is_err()
        );

        // 2) 仅填写逐行金额且未填整单时，自动以明细合计作为整单金额（并要求原因）。
        let (header, lines) = reconcile_return_amounts(
            &defaults,
            &[Some(amt("50.00")), None],
            None,
            false,
            Some("协商折让"),
            &SALES_RETURN_AMOUNT_LABELS,
        )
        .unwrap();
        assert_eq!(header, amt("90.00"));
        assert_eq!(lines, vec![amt("50.00"), amt("40.00")]);

        // 3) 同时提供明细金额与整单金额但不相等 → 拒绝。
        assert!(
            reconcile_return_amounts(
                &defaults,
                &[Some(amt("50.00")), Some(amt("40.00"))],
                Some(amt("85.00")),
                false,
                Some("协商折让"),
                &SALES_RETURN_AMOUNT_LABELS,
            )
            .is_err()
        );

        // 4) 仅微调整单金额（不传明细行金额）→ 按参考占比分摊回明细行，确保行合计精确等于整单。
        let (header, lines) = reconcile_return_amounts(
            &defaults,
            &[Some(amt("60.00")), Some(amt("40.00"))],
            Some(amt("80.00")),
            true,
            Some("整单让利"),
            &SALES_RETURN_AMOUNT_LABELS,
        )
        .unwrap();
        assert_eq!(header, amt("80.00"));
        assert_eq!(lines, vec![amt("48.00"), amt("32.00")]);
        assert_eq!(lines[0].checked_add(lines[1]), header);
    }

    #[test]
    fn switching_to_reship_clears_stale_credit_fields() {
        let mut case = draft_case();
        case.set_credit_plan(Some("88.00".parse().unwrap()), Some("折让".into())).unwrap();
        let mut line = SalesReturnLine::new(
            SalesReturnLineId::new("srl-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: None,
                source_fulfillment_line_id: None,
                source_delivery_id: None,
                requested_quantity: "2".parse::<Quantity>().unwrap(),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: "0".parse::<Quantity>().unwrap(),
            },
        )
        .unwrap();
        line.line_credit_amount = Some("88.00".parse().unwrap());
        line.reference_unit_price_gross = Some("44.00".parse::<UnitPrice>().unwrap());

        clear_reship_credit_fields(&mut case, std::slice::from_mut(&mut line));
        assert_eq!(case.credit_amount, None);
        assert_eq!(case.amount_adjustment_reason, None);
        assert_eq!(line.line_credit_amount, None);
        assert_eq!(line.reference_unit_price_gross, None);
    }

    #[test]
    fn update_case_command_receipt_includes_discovered_at_evidence_and_lines() {
        let actor =
            application_core::AuditActor::new("sales-1".into(), "sales".into(), erp_core::AccountKind::Admin);
        let base_req = UpdateSalesReturnCaseDraftRequest {
            expected_version: 1,
            case_type: None,
            resolution_mode: None,
            return_route: None,
            reason: None,
            discovered_at: Some(Instant::from_unix_secs(100)),
            evidence_attachment_ids: Some(vec![FileAssetId::new("file-1")]),
            credit_amount: None,
            amount_adjustment_reason: None,
            lines: Some(vec![CreateSalesReturnLineRequest {
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: None,
                source_fulfillment_line_id: None,
                source_delivery_id: None,
                requested_quantity: "1".parse::<Quantity>().unwrap(),
                line_credit_amount: Some("50.00".parse().unwrap()),
            }]),
            idempotency_key: Some("k-src-upd-1".into()),
        };
        let r_base = build_update_case_command_receipt("src-1", &base_req, &actor).unwrap().unwrap();

        let mut diff_discovered = base_req.clone();
        diff_discovered.discovered_at = Some(Instant::from_unix_secs(200));
        assert_ne!(
            r_base,
            build_update_case_command_receipt("src-1", &diff_discovered, &actor).unwrap().unwrap()
        );

        let mut diff_evidence = base_req.clone();
        diff_evidence.evidence_attachment_ids = Some(vec![FileAssetId::new("file-2")]);
        assert_ne!(
            r_base,
            build_update_case_command_receipt("src-1", &diff_evidence, &actor).unwrap().unwrap()
        );

        let mut diff_lines = base_req.clone();
        diff_lines.lines.as_mut().unwrap()[0].requested_quantity = "2".parse::<Quantity>().unwrap();
        assert_ne!(r_base, build_update_case_command_receipt("src-1", &diff_lines, &actor).unwrap().unwrap());
    }
}

#[cfg(test)]
mod creation_sequence_tests {
    use persistence_core::{Executor, ReadExecutor as TestExecutor};

    use super::{CreationSteps, persist_creation};
    use crate::{Error, Result};
    #[derive(Default)]
    struct RecordingCreation {
        events: Vec<&'static str>,
        executor_ids: Vec<usize>,
        fail: Option<&'static str>,
    }
    impl RecordingCreation {
        fn record(&mut self, step: &'static str, executor: &mut dyn Executor) -> Result<()> {
            self.events.push(step);
            self.executor_ids.push(executor as *mut dyn Executor as *mut () as usize);
            if self.fail == Some(step) {
                return Err(Error::ConflictError(step.to_string()));
            }
            Ok(())
        }
    }
    #[async_trait::async_trait]
    impl CreationSteps for RecordingCreation {
        async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("document", executor)
        }
        async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("return_head_and_first_line", executor)
        }
        async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
            self.record("audit", executor)
        }
    }
    #[tokio::test]
    async fn no_approval_creation_keeps_one_executor_and_write_order() {
        let mut executor = TestExecutor::default();
        let id = &mut executor as *mut TestExecutor as usize;
        let mut steps = RecordingCreation::default();
        persist_creation(&mut steps, &mut executor).await.unwrap();
        assert_eq!(steps.events, ["document", "return_head_and_first_line", "audit"]);
        assert_eq!(steps.executor_ids, [id, id, id]);
    }
    #[tokio::test]
    async fn no_approval_creation_preserves_first_error_and_stops_later_writes() {
        let all = ["document", "return_head_and_first_line", "audit"];
        for (at, fail) in all.iter().enumerate() {
            let mut executor = TestExecutor::default();
            let mut steps = RecordingCreation { fail: Some(*fail), ..Default::default() };
            let error = persist_creation(&mut steps, &mut executor).await.unwrap_err();
            assert!(matches!(error, Error::ConflictError(message) if message == *fail));
            assert_eq!(steps.events, all[..=at]);
        }
    }
}

#[cfg(test)]
mod quantity_tests {
    use std::str::FromStr;

    use erp_core::money::Quantity;
    use erp_returns::entity::returns::CaseType;

    use super::{Error, validate_case_quantity};

    fn quantity(value: &str) -> Quantity {
        Quantity::from_str(value).unwrap()
    }

    #[test]
    fn accepted_batch_rejects_refusal_but_allows_post_acceptance_return() {
        let one = quantity("1");
        assert!(matches!(
            validate_case_quantity(CaseType::Reject, one, one, one),
            Err(Error::ValidationError(_))
        ));
        assert!(validate_case_quantity(CaseType::Return, one, one, one).is_ok());
        assert!(matches!(
            validate_case_quantity(CaseType::Return, one, quantity("0"), one),
            Err(Error::ValidationError(_))
        ));
    }

    #[test]
    fn refuses_only_the_remaining_unaccepted_quantity() {
        let shipped = quantity("4");
        let accepted = quantity("2");
        assert!(validate_case_quantity(CaseType::Reject, shipped, accepted, quantity("2")).is_ok());
        assert!(matches!(
            validate_case_quantity(CaseType::Reject, shipped, accepted, quantity("3")),
            Err(Error::ValidationError(_))
        ));
    }

    #[test]
    fn return_case_combination_matrix_unblocks_electronic_service_and_post_acceptance_paths() {
        use erp_fulfillment::entity::fulfillment::{DeliveryType, FulfillmentFactType};
        use erp_returns::entity::returns::{ResolutionMode, ReturnRoute};

        use super::validate_return_case_combination;

        // 电子交付：允许 reject/shortage/return + no_physical_return + return_refund/reship；禁止实物退回路线。
        for ct in [CaseType::Reject, CaseType::Shortage, CaseType::Return] {
            for mode in [ResolutionMode::ReturnRefund, ResolutionMode::Reship] {
                assert!(
                    validate_return_case_combination(
                        FulfillmentFactType::ElectronicDelivery,
                        None,
                        ct,
                        mode,
                        ReturnRoute::NoPhysicalReturn
                    )
                    .is_ok()
                );
            }
            assert!(
                validate_return_case_combination(
                    FulfillmentFactType::ElectronicDelivery,
                    None,
                    ct,
                    ResolutionMode::ReturnRefund,
                    ReturnRoute::CompanyWarehouse
                )
                .is_err()
            );
        }

        // 线下服务：允许 service_failed/shortage/return + no_physical_return + return_refund/reship。
        for ct in [CaseType::ServiceFailed, CaseType::Shortage, CaseType::Return] {
            for mode in [ResolutionMode::ReturnRefund, ResolutionMode::Reship] {
                assert!(
                    validate_return_case_combination(
                        FulfillmentFactType::ServiceFulfillment,
                        None,
                        ct,
                        mode,
                        ReturnRoute::NoPhysicalReturn
                    )
                    .is_ok()
                );
            }
        }

        // 实物已验收退货允许折让无实物退回及换货补发；直发允许直退补发；仓发禁止直退供应商。
        assert!(
            validate_return_case_combination(
                FulfillmentFactType::Delivery,
                Some(DeliveryType::WarehouseShip),
                CaseType::Return,
                ResolutionMode::ReturnRefund,
                ReturnRoute::NoPhysicalReturn
            )
            .is_ok()
        );
        assert!(
            validate_return_case_combination(
                FulfillmentFactType::Delivery,
                Some(DeliveryType::WarehouseShip),
                CaseType::Return,
                ResolutionMode::Reship,
                ReturnRoute::CompanyWarehouse
            )
            .is_ok()
        );
        assert!(
            validate_return_case_combination(
                FulfillmentFactType::Delivery,
                Some(DeliveryType::SupplierDirect),
                CaseType::Reject,
                ResolutionMode::Reship,
                ReturnRoute::DirectToSupplier
            )
            .is_ok()
        );
        assert!(
            validate_return_case_combination(
                FulfillmentFactType::Delivery,
                Some(DeliveryType::WarehouseShip),
                CaseType::Return,
                ResolutionMode::ReturnRefund,
                ReturnRoute::DirectToSupplier
            )
            .is_err()
        );
    }
}
