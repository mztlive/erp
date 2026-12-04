//! `PurchaseReturnOrder` 审批绑定、草稿创建与编辑、提交、撤回、终审、仓库退货出库、结案、作废与审计的原子流程。
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use application_core::{AuditActor, CommandReceipt};
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, PurchaseReturnLineId, PurchaseReturnOrderId, SalesReturnCaseId};
use erp_core::money::{Amount, Quantity, Rate};
use erp_finance::entity::cost::CostStage;
use erp_finance::repository::prelude::{CostEntryRepositoryExt, PayableAccountRepositoryExt};
use erp_finance::repository::{CostExt, PayableExt};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_inventory::repository::InventoryExt;
use erp_inventory::repository::prelude::StockBalanceRepositoryExt;
use erp_inventory::service::returns::{PurchaseReturnOutLine, post_purchase_return_out_line};
use erp_permissions::{internal, purchase_order, returns};
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_procure_to_pay::procure_to_pay::{
    refresh_warehouse_receipt_progress, sync_procurement_coverage_after_return,
};
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_procurement::repository::purchase_source_update::find_open_for_purchase;
use erp_read_returns::returns_center::ReturnsReadService;
use erp_read_returns::returns_center::dto::PurchaseReturnOrderView;
use erp_returns::dto::{
    CancelPurchaseReturnOrderApprovalRequest, CompletePurchaseReturnOrderRequest,
    CreatePurchaseReturnOrderRequest, OutboundPurchaseReturnOrderRequest, SubmitPurchaseReturnOrderRequest,
    UpdatePurchaseReturnOrderDraftRequest, VoidPurchaseReturnOrderRequest,
};
use erp_returns::entity::returns::{
    PurchaseReturnLine, PurchaseReturnLineData, PurchaseReturnOrder, PurchaseReturnOrderUpdate,
    PurchaseReturnStatus, ResolutionMode, ReturnMode, ReturnRoute, SalesReturnCaseStatus,
    SalesReturnCaseUpdate, SalesReturnLineUpdate,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::active_warehouse_returns;
use erp_returns::repository::prelude::*;
use erp_returns::service::approval::{ensure_approval_subject_version, start_purchase_return_order_approval};
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::purchase_return::{
    build_purchase_return_order_and_lines, persist_purchase_return_order_with_lines,
};
use erp_returns::service::version_conflict::conflict_if_stale_version;
use erp_sales::entity::sales_order::SalesOrder;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::ports::OrderTaskSource;
use erp_workflow::repository::prelude::*;
use erp_workflow::service::approval::binding::{BindPublishedDefinitionCommand, attach_published_binding};
use erp_workflow::service::approval::business_adapter::BindingRevalidationContext;
use erp_workflow::service::approval::execution::idempotency::normalize_idempotency_key;
use erp_workflow::service::approval::execution::{prepare_cancel, prepare_start};
use erp_workflow::service::approval::policy::ApprovalDomainAction;
use erp_workflow::service::document_registry::{find_approval_binding, new_registered_document};
use erp_workflow::{DocumentRegistryExt, WorkItemExt};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsProcess;
use super::adapter::{
    build_purchase_return_snapshot, execute_purchase_return_domain_action, purchase_return_adapter,
    purchase_return_object_readable, purchase_return_responsible_org_id, purchase_return_subject_ref,
    require_purchase_return_binding,
};
use super::cancel_approval::{
    PurchaseReturnOrderCancelPersistInput, build_purchase_return_order_cancel_input, load_cancel_receipt,
    load_cancel_runtime, persist_purchase_return_order_cancel,
};
use super::purchase_return_capacity::ensure_no_physical_capacity;
use super::return_closure::{
    approved_warehouse_purchase_return, guard_sales_order, refresh_sales_money_progress,
    sync_purchase_return_completion, sync_sales_return_finance,
};
use super::return_cost::{load_no_physical_reversed_cost, record_return_or_reship_cost};
use super::return_posting::{post_purchase_debit, post_sales_credit, sync_posted_sales_credit};
use super::return_tasks::{
    assign_purchase_return_arrange_tasks, assign_purchase_return_outbound_task,
    assign_sales_return_finance_tasks, close_voided_purchase_return_outbound_tasks,
    complete_purchase_return_arrange_task_for_po, complete_purchase_return_outbound_tasks,
};
use super::sales_return::{ReturnAmountLabels, reconcile_return_amounts};
use super::start_approval::{
    PurchaseReturnStartPersistInput, build_purchase_return_start_input, load_purchase_return_start_receipt,
    load_start_graph, persist_purchase_return_start,
};
use crate::{Error, Result, ReverseFlowPorts};

impl ReturnsProcess {
    /// 建立采购退货单草稿与全部明细行（跨集合事务写入），绑定 BPM 审批定义；
    /// 当 `submit_for_approval == true` 时在同一事务内直接发起审批。
    pub async fn create_purchase_return_order(
        &self,
        req: CreatePurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let process = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    persist_created_purchase_return_order(&process.db, &process.rbac, req, actor, executor)
                        .await
                })
            })
            .await
    }

    /// 编辑草稿或已驳回状态的采购退货单，重算默认应付冲减金额，不产生执行副作用。
    pub async fn update_purchase_return_order_draft(
        &self,
        id: &str,
        req: UpdatePurchaseReturnOrderDraftRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let command = build_update_pr_command_receipt(id, &req, actor)?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_owned();
        let actor = actor.clone();
        db.clone()
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::DRAFT_UPDATE_PURCHASE_RETURN_ORDER_UPDATE,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound(crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string()))?;
                    rbac.identity
                        .require(
                            &actor,
                            &purchase_order::DETAIL,
                            AccessTarget::record(order.purchase_order_id.as_ref())?,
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
                            .load_purchase_return_order_view(&order_id, executor)
                            .await?);
                    }

                    order
                        .ensure_editable_draft(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;
                    let mut po = db
                        .purchase_orders()
                        .find_by_id(order.purchase_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(|| Error::NotFound(crate::errors::messages::reverse_flow::PURCHASE_ORDER_NOT_FOUND.to_string()))?;

                    let order_id_typed = PurchaseReturnOrderId::new(order.base.id.clone());
                    let existing_lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(std::slice::from_ref(&order_id_typed), executor)
                        .await?;
                    let next_mode = req.return_mode.unwrap_or(order.return_mode);
                    if next_mode == ReturnMode::DirectToSupplier && order.return_mode != next_mode {
                        return Err(Error::BusinessLogicError(
                            crate::errors::messages::reverse_flow::CUSTOMER_SUPPLIER_BLOCKED.into(),
                        ));
                    }
                    if order.direct_return.is_some()
                        && (next_mode != order.return_mode || req.lines.is_some())
                    {
                        return Err(Error::BusinessLogicError(
                            crate::errors::messages::reverse_flow::SUPPLIER_RETURN_DISALLOWED.into(),
                        ));
                    }
                    if order.sales_return_case_id.is_some() && next_mode != order.return_mode {
                        return Err(Error::BusinessLogicError(crate::errors::messages::reverse_flow::PURCHASE_RETURN_RETURN_DISALLOWED.into()));
                    }

                    let replacing_lines = req.lines.is_some();
                    let any_line_debit_explicit = req
                        .lines
                        .as_ref()
                        .is_some_and(|line_reqs| line_reqs.iter().any(|lr| lr.line_debit_amount.is_some()));
                    let mut lines = if let Some(line_reqs) = req.lines {
                        let mut seen_po_lines: HashSet<String> = HashSet::with_capacity(line_reqs.len());
                        let mut built = Vec::with_capacity(line_reqs.len());
                        for lr in line_reqs {
                            if !seen_po_lines.insert(lr.purchase_order_revision_line_id.to_string()) {
                                return Err(Error::ValidationError(
                                    crate::errors::messages::reverse_flow::PURCHASE_LINE_PURCHASE_RETURN_DISALLOWED.to_string(),
                                ));
                            }
                            if let Some(amt) = lr.line_debit_amount
                                && amt.to_decimal().is_sign_negative()
                            {
                                return Err(Error::ValidationError(
                                    crate::errors::messages::reverse_flow::PAYABLE_AMOUNT_DISALLOWED.to_string(),
                                ));
                            }
                            if next_mode == ReturnMode::CompanyWarehouseToSupplier
                                && lr.warehouse_id.is_none()
                            {
                                return Err(Error::ValidationError(
                                    crate::errors::messages::reverse_flow::SUPPLIER_LINE_REQUIRED.to_string(),
                                ));
                            }
                            let mut line = PurchaseReturnLine::new(
                                PurchaseReturnLineId::new(next_id()),
                                PurchaseReturnLineData {
                                    purchase_return_order_id: order_id_typed.clone(),
                                    purchase_order_revision_line_id: lr.purchase_order_revision_line_id,
                                    return_quantity: lr.return_quantity,
                                    warehouse_id: lr.warehouse_id,
                                },
                            )?;
                            line.line_debit_amount = lr.line_debit_amount;
                            built.push(line);
                        }
                        built
                    } else {
                        existing_lines
                    };

                    validate_po_revision_lines(&db, &po, &lines, executor).await?;
                    if next_mode == ReturnMode::CompanyWarehouseToSupplier {
                        for l in &lines {
                            if l.warehouse_id.is_none() {
                                return Err(Error::ValidationError(
                                    crate::errors::messages::reverse_flow::SUPPLIER_LINE_REQUIRED.to_string(),
                                ));
                            }
                        }
                        validate_warehouse_return_capacity(&db, &po, &lines, Some(&order.base.id), executor)
                            .await?;
                    }
                    if next_mode == ReturnMode::NoPhysicalReturn {
                        ensure_no_physical_capacity(&db, &po, &lines, Some(&order.base.id), executor).await?;
                        db.purchase_orders().update(&mut po, executor).await?;
                    }

                    order.update(
                        PurchaseReturnOrderUpdate { return_mode: req.return_mode, ..Default::default() },
                        actor.id(),
                    )?;
                    let reallocate_lines_to_header = req.debit_amount.is_some() && !any_line_debit_explicit;
                    if req.debit_amount.is_some()
                        || req.amount_adjustment_reason.is_some()
                        || req.supplier_confirmation.is_some()
                    {
                        let next_debit =
                            req.debit_amount.or(if replacing_lines { None } else { order.debit_amount });
                        let next_reason =
                            req.amount_adjustment_reason.or_else(|| order.amount_adjustment_reason.clone());
                        let next_confirmation =
                            req.supplier_confirmation.or_else(|| order.supplier_confirmation.clone());
                        order.set_debit_plan(next_debit, next_reason, next_confirmation)?;
                    } else if replacing_lines {
                        order.set_debit_plan(
                            None,
                            order.amount_adjustment_reason.clone(),
                            order.supplier_confirmation.clone(),
                        )?;
                    }

                    apply_purchase_return_pricing(
                        &db,
                        &po,
                        &mut order,
                        &mut lines,
                        reallocate_lines_to_header,
                        executor,
                    )
                    .await?;
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    if replacing_lines {
                        db.returns().replace_purchase_return_lines(&order_id_typed, &lines, executor).await?;
                    } else {
                        for line in &mut lines {
                            db.purchase_return_lines().update(line, executor).await?;
                        }
                    }

                    let audit = actor.clone().resource_log(
                        "purchase_return_order.update",
                        "purchase_return_order",
                        order.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, order.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_purchase_return_order_view(&order.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 提交采购退货单到 BPM 审批；冻结应付冲减金额与责任组织快照。
    pub async fn submit_purchase_return_order(
        &self,
        id: &str,
        mut req: SubmitPurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let idempotency_key = normalize_idempotency_key(&req.idempotency_key)?.as_str().to_string();
        req.idempotency_key = idempotency_key.clone();
        let cmd_receipt = CommandReceipt::from_resource_parts(
            "pro-submit-",
            actor.id(),
            "purchase_return_order.submit",
            "purchase_return_order",
            id,
            &idempotency_key,
            vec![req.expected_version.to_string(), req.resubmission_reason.clone().unwrap_or_default()],
        )?;

        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_owned();
        let actor = actor.clone();
        db.clone()
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_SUBMIT,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &purchase_order::DETAIL,
                            AccessTarget::record(order.purchase_order_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    if ReturnsCommandReceiptService::new(db.clone())
                        .committed_resource_id(&cmd_receipt, executor)
                        .await?
                        .is_some()
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_purchase_return_order_view(&order_id, executor)
                            .await?);
                    }

                    conflict_if_stale_version(order.matches_version(req.expected_version))?;
                    if let Some(case_id) = order.sales_return_case_id.as_ref() {
                        let case = db
                            .sales_return_cases()
                            .find_by_id(case_id.as_ref(), executor)
                            .await?
                            .ok_or_else(|| {
                                Error::NotFound(
                                    crate::errors::messages::reverse_flow::HANDLE_NOT_FOUND.to_string(),
                                )
                            })?;
                        if case.supplier_recovery_waived_at.is_some() {
                            return Err(Error::BusinessLogicError(
                                crate::errors::messages::reverse_flow::SUPPLIER_CREATE_DISALLOWED.into(),
                            ));
                        }
                    }
                    let mut po = db
                        .purchase_orders()
                        .find_by_id(order.purchase_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::PURCHASE_ORDER_NOT_FOUND.to_string(),
                            )
                        })?;
                    let sales = db
                        .sales_orders()
                        .find_by_id(po.sales_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::SOURCE_SALES_ORDER_NOT_FOUND
                                    .to_string(),
                            )
                        })?;

                    let order_id_typed = PurchaseReturnOrderId::new(order.base.id.clone());
                    let mut lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(std::slice::from_ref(&order_id_typed), executor)
                        .await?;
                    validate_po_revision_lines(&db, &po, &lines, executor).await?;
                    if order.return_mode == ReturnMode::CompanyWarehouseToSupplier {
                        validate_warehouse_return_capacity(&db, &po, &lines, Some(&order.base.id), executor)
                            .await?;
                    }
                    if order.return_mode == ReturnMode::NoPhysicalReturn {
                        ensure_no_physical_capacity(&db, &po, &lines, Some(&order.base.id), executor).await?;
                        db.purchase_orders().update(&mut po, executor).await?;
                    }
                    apply_purchase_return_pricing(&db, &po, &mut order, &mut lines, false, executor).await?;
                    for line in &mut lines {
                        db.purchase_return_lines().update(line, executor).await?;
                    }

                    start_purchase_return_order_approval(&mut order)?;
                    dispatch_purchase_return_order_start(
                        &db,
                        &rbac,
                        order,
                        &lines,
                        &po,
                        &sales,
                        &actor,
                        Some(cmd_receipt),
                        &idempotency_key,
                        req.resubmission_reason,
                        executor,
                    )
                    .await?;

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_purchase_return_order_view(&order_id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 撤回审批中的采购退货单，回到草稿状态。
    pub async fn cancel_purchase_return_order_approval(
        &self,
        id: &str,
        req: CancelPurchaseReturnOrderApprovalRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let idempotency_key = normalize_idempotency_key(&req.idempotency_key)?;
        let cmd_receipt = CommandReceipt::from_resource_parts(
            "pro-cancel-",
            actor.id(),
            "purchase_return_order.cancel_approval",
            "purchase_return_order",
            id,
            idempotency_key.as_str(),
            vec![req.expected_version.to_string(), req.reason.trim().to_string()],
        )?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_owned();
        let actor = actor.clone();
        db.clone()
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_CANCEL_APPROVAL,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &purchase_order::DETAIL,
                            AccessTarget::record(order.purchase_order_id.as_ref())?,
                            executor,
                        )
                        .await?;
                    if ReturnsCommandReceiptService::new(db.clone())
                        .committed_resource_id(&cmd_receipt, executor)
                        .await?
                        .is_some()
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_purchase_return_order_view(&order_id, executor)
                            .await?);
                    }
                    conflict_if_stale_version(order.matches_version(req.expected_version))?;

                    let adapter = purchase_return_adapter()?;
                    let binding = find_approval_binding(&db, &order_id, executor).await?;
                    let binding = require_purchase_return_binding(binding.as_ref())?.clone();
                    let subject = purchase_return_subject_ref(&order_id)?;
                    let runtime = load_cancel_runtime(
                        &db,
                        DocumentType::PurchaseReturnOrder,
                        &binding,
                        &subject,
                        order.approval_subject_version,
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
                    let input = build_purchase_return_order_cancel_input(
                        &runtime,
                        &req.reason,
                        actor.id(),
                        &idempotency_key,
                        existing_receipt,
                        now,
                    )?;
                    let prepared = prepare_cancel(input)?;
                    execute_purchase_return_domain_action(&mut order, adapter.cancel_action)?;
                    let audit = actor.clone().resource_log(
                        "purchase_return_order.cancel_approval",
                        "purchase_return_order",
                        order_id.clone(),
                    )?;
                    let audit_id = audit.base.id.clone();

                    persist_purchase_return_order_cancel(
                        &db,
                        &rbac,
                        PurchaseReturnOrderCancelPersistInput {
                            order,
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
                        .save_resource(&cmd_receipt, order_id.clone(), audit_id, executor)
                        .await?;

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_purchase_return_order_view(&order_id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 仓储执行公司仓采购退货出库：校验采购与仓库范围、逐行扣减仓库可用库存、写 `PurchaseReturnOut` 流水与成本冲减、
    /// 完成出库待办并同步退货财务任务，将单据推进至 `Returned`。
    pub async fn outbound_purchase_return_order(
        &self,
        id: &str,
        req: OutboundPurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_OUTBOUND,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let command = build_outbound_pr_command_receipt(&order_id, &req, &actor)?;
                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &purchase_order::DETAIL,
                            AccessTarget::record(order.purchase_order_id.as_ref())?,
                            executor,
                        )
                        .await?;
                    if let Some(cmd) = command.as_ref()
                        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_purchase_return_order_view(&committed_id, executor)
                            .await?);
                    }
                    order
                        .ensure_outbound_executable(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    let po = db
                        .purchase_orders()
                        .find_by_id(order.purchase_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::PURCHASE_ORDER_NOT_FOUND.to_string(),
                            )
                        })?;

                    let order_id_typed = PurchaseReturnOrderId::new(order.base.id.clone());
                    let lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(std::slice::from_ref(&order_id_typed), executor)
                        .await?;
                    if lines.is_empty() {
                        return Err(Error::ValidationError(
                            crate::errors::messages::reverse_flow::PURCHASE_RETURN_LINE_MISSING_UNAVAILABLE
                                .to_string(),
                        ));
                    }
                    if order.return_mode == ReturnMode::CompanyWarehouseToSupplier {
                        validate_warehouse_return_capacity(&db, &po, &lines, Some(&order.base.id), executor)
                            .await?;
                    }

                    // 校验每一处出库仓库的数据范围
                    let mut checked_warehouses: HashSet<String> = HashSet::new();
                    for line in &lines {
                        let warehouse_id = line.warehouse_id.as_ref().ok_or_else(|| {
                            Error::ValidationError(
                                crate::errors::messages::reverse_flow::PURCHASE_RETURN_LINE_MISSING
                                    .to_string(),
                            )
                        })?;
                        if checked_warehouses.insert(warehouse_id.to_string()) {
                            rbac.identity
                                .require(
                                    &actor,
                                    &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES,
                                    AccessTarget::record(warehouse_id.as_ref())?,
                                    executor,
                                )
                                .await?;
                        }
                    }

                    let mut already_reversed_by_so_line =
                        load_already_reversed_warehouse_return_qty(&db, &order, executor).await?;
                    let prefer_defective_first = order.sales_return_case_id.is_some();
                    let zero_qty = Quantity::from_str("0").expect("字面量 0 必然合法");
                    let now = Instant::now();
                    for line in &lines {
                        let warehouse_id = line.warehouse_id.clone().ok_or_else(|| {
                            Error::ValidationError(
                                crate::errors::messages::reverse_flow::PURCHASE_RETURN_LINE_MISSING
                                    .to_string(),
                            )
                        })?;
                        let po_rev_line = db
                            .purchase_order_revision_lines()
                            .find_by_id(line.purchase_order_revision_line_id.as_ref(), executor)
                            .await?
                            .ok_or_else(|| {
                                Error::NotFound(
                                    crate::errors::messages::reverse_flow::PURCHASE_LINE_REVISION_NOT_FOUND
                                        .to_string(),
                                )
                            })?;
                        let sku_id = po_rev_line.sku_id.ok_or_else(|| {
                            Error::ValidationError(
                                crate::errors::messages::reverse_flow::SKU_PURCHASE_LINE_MISSING.to_string(),
                            )
                        })?;
                        let defective_before = if prefer_defective_first {
                            db.stock_balances()
                                .find_by_dimensions(&warehouse_id, &sku_id, executor)
                                .await?
                                .map(|balance| balance.defective_quantity)
                                .unwrap_or(zero_qty)
                        } else {
                            zero_qty
                        };
                        let (defective_take, available_take) = split_purchase_return_out_quantities(
                            line.return_quantity,
                            defective_before,
                            prefer_defective_first,
                        )?;
                        post_purchase_return_out_line(
                            &db,
                            executor,
                            &PurchaseReturnOutLine {
                                purchase_return_order_id: order.base.id.clone(),
                                purchase_return_line_id: line.base.id.clone(),
                                warehouse_id,
                                sku_id,
                                quantity: line.return_quantity,
                                prefer_defective_first,
                            },
                            now,
                            actor.id(),
                        )
                        .await?;

                        if let Some(unit_cost) = po_rev_line.unit_cost_gross {
                            let cost_qty = consume_unreversed_purchase_return_qty(
                                po_rev_line.sales_order_line_id.as_ref().map(AsRef::as_ref),
                                defective_take,
                                available_take,
                                &mut already_reversed_by_so_line,
                            )?;
                            if let Some(cost_qty) = cost_qty {
                                let rate = po_rev_line
                                    .input_tax_rate
                                    .unwrap_or_else(|| Rate::from_str("0").expect("零税率合法"));
                                record_return_or_reship_cost(
                                    &db,
                                    CostStage::Reduction,
                                    Some(po.supplier_id.clone()),
                                    &po.sales_order_id,
                                    po_rev_line.sales_order_line_id.as_ref(),
                                    unit_cost,
                                    cost_qty,
                                    rate,
                                    now,
                                    "purchase_return_out",
                                    &order.base.id,
                                    &line.base.id,
                                    Some(format!(
                                        "公司仓采购退货出库成本冲减（{}）",
                                        order.purchase_return_no
                                    )),
                                    executor,
                                )
                                .await?;
                            }
                        }
                    }

                    order.mark_returned_with_note(actor.id(), req.note.as_deref())?;
                    order.record_outbound_supplier_confirmation(req.supplier_confirmation.clone())?;
                    if let Some(amount) = order.debit_amount {
                        post_purchase_debit(&db, &mut order, &po, amount, &actor, executor).await?;
                    } else if order.approval_subject_version > 0 {
                        return Err(Error::BusinessLogicError(
                            crate::errors::messages::reverse_flow::PURCHASE_RETURN_APPROVAL_MISSING.into(),
                        ));
                    }
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    complete_purchase_return_outbound_tasks(&db, &order.base.id, actor.id(), executor)
                        .await?;
                    if order.debit_posted_at.is_some() {
                        sync_posted_purchase_debit(&db, &rbac, &order, &po, &actor, executor).await?;
                    } else {
                        advance_legacy_sales_return_to_pending_finance(
                            &db,
                            &rbac,
                            order.sales_return_case_id.as_ref(),
                            actor.id(),
                            executor,
                        )
                        .await?;
                    }

                    let audit = actor.clone().resource_log_with_message(
                        "purchase_return_order.outbound",
                        "purchase_return_order",
                        order.base.id.clone(),
                        req.note.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, order.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_purchase_return_order_view(&order.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 对历史未独立过账的采购退货，核对原采购及款票记录后确认结案。
    pub async fn complete_purchase_return_order(
        &self,
        id: &str,
        req: CompletePurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_COMPLETE,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let command = build_complete_pr_command_receipt(&order_id, &req, &actor)?;
                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound(crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string()))?;
                    rbac.identity
                        .require(
                            &actor,
                            &purchase_order::DETAIL,
                            AccessTarget::record(order.purchase_order_id.as_ref())?,
                            executor,
                        )
                        .await?;
                    if let Some(cmd) = command.as_ref()
                        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_purchase_return_order_view(&committed_id, executor)
                            .await?);
                    }
                    if order.debit_posted_at.is_some() {
                        return Err(Error::BusinessLogicError(
                            crate::errors::messages::reverse_flow::PURCHASE_RETURN_BLOCKED.into(),
                        ));
                    }
                    order
                        .ensure_completable(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    if find_open_for_purchase(&db, order.purchase_order_id.as_ref(), executor)
                        .await?
                        .is_some()
                    {
                        return Err(Error::BusinessLogicError(
                            crate::errors::messages::reverse_flow::PURCHASE_ORDER_PROCUREMENT_UPDATE_INCOMPLETE.into(),
                        ));
                    }
                    let open_finance = db
                        .work_items()
                        .list_active_by_object("purchase_order", order.purchase_order_id.as_ref(), executor)
                        .await?
                        .into_iter()
                        .any(|task| {
                            matches!(
                                task.work_item_type,
                                WorkItemType::PurchaseReturnRefund | WorkItemType::PurchaseReturnInvoice
                            )
                        });
                    if open_finance {
                        return Err(Error::BusinessLogicError(
                            crate::errors::messages::reverse_flow::PURCHASE_ORDER_RETURN_INCOMPLETE.into(),
                        ));
                    }

                    order.mark_completed_with_note(actor.id(), req.note.as_deref())?;
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    advance_legacy_sales_return_to_pending_finance(
                        &db,
                        &rbac,
                        order.sales_return_case_id.as_ref(),
                        actor.id(),
                        executor,
                    )
                    .await?;

                    let audit = actor.clone().resource_log_with_message(
                        "purchase_return_order.complete",
                        "purchase_return_order",
                        order.base.id.clone(),
                        req.note.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, order.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_purchase_return_order_view(&order.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 作废尚未出库且无直退凭据的采购退货单，并关闭关联的仓储退货出库待办。
    pub async fn void_purchase_return_order(
        &self,
        id: &str,
        req: VoidPurchaseReturnOrderRequest,
        actor: &AuditActor,
    ) -> Result<PurchaseReturnOrderView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let order_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_VOID,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let command = build_void_pr_command_receipt(&order_id, &req, &actor)?;
                    let mut order = db
                        .purchase_return_orders()
                        .find_by_id(&order_id, executor)
                        .await?
                        .ok_or_else(|| {
                            Error::NotFound(
                                crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string(),
                            )
                        })?;
                    rbac.identity
                        .require(
                            &actor,
                            &purchase_order::DETAIL,
                            AccessTarget::record(order.purchase_order_id.as_ref())?,
                            executor,
                        )
                        .await?;
                    if let Some(cmd) = command.as_ref()
                        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                    {
                        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                            .load_purchase_return_order_view(&committed_id, executor)
                            .await?);
                    }
                    order
                        .ensure_voidable(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    order.mark_voided_with_reason(actor.id(), Some(&req.reason))?;
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    close_voided_purchase_return_outbound_tasks(&db, &order.base.id, &actor, executor)
                        .await?;
                    restore_warehouse_return_arrangement(&db, &order, &actor, executor).await?;

                    let audit = actor.clone().resource_log_with_message(
                        "purchase_return_order.void",
                        "purchase_return_order",
                        order.base.id.clone(),
                        Some(req.reason.clone()),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, order.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
                        .load_purchase_return_order_view(&order.base.id, executor)
                        .await?)
                })
            })
            .await
    }
}

fn should_restore_warehouse_arrangement(
    order: &PurchaseReturnOrder,
    case: &erp_returns::entity::returns::SalesReturnCase,
    linked: &[PurchaseReturnOrder],
) -> bool {
    if order.return_mode != ReturnMode::CompanyWarehouseToSupplier {
        return false;
    }
    if case.credit_posted_at.is_none()
        || case.return_route != ReturnRoute::CompanyWarehouse
        || case.stable.status().is_terminal()
        || case.keep_in_warehouse_confirmed_at.is_some()
    {
        return false;
    }
    !linked.iter().any(|other| {
        other.base.id != order.base.id
            && other.purchase_order_id == order.purchase_order_id
            && approved_warehouse_purchase_return(other)
    })
}

async fn restore_warehouse_return_arrangement(
    db: &Database,
    order: &PurchaseReturnOrder,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    if order.return_mode != ReturnMode::CompanyWarehouseToSupplier {
        return Ok(());
    }
    let Some(case_id) = order.sales_return_case_id.as_ref() else {
        return Ok(());
    };
    let Some(mut case) = db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await? else {
        return Ok(());
    };
    let linked = db.purchase_return_orders().find_by_sales_return_case(case_id, executor).await?;
    if !should_restore_warehouse_arrangement(order, &case, &linked) {
        return Ok(());
    }

    let lines = db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(case_id), executor).await?;
    guard_sales_order(db, &case.sales_order_id, actor.id(), executor).await?;
    case.stable.status = SalesReturnCaseStatus::PendingProcurement;
    case.stable.touch(actor.id());
    db.sales_return_cases().update(&mut case, executor).await?;
    assign_purchase_return_arrange_tasks(db, &case, &lines, executor).await?;
    sync_sales_return_finance(db, &case.sales_order_id, actor, executor).await?;
    refresh_sales_money_progress(db, &case.sales_order_id, actor, executor).await
}

async fn advance_legacy_sales_return_to_pending_finance(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case_id: Option<&SalesReturnCaseId>,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(case_id) = case_id else {
        return Ok(());
    };
    let Some(mut case) = db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await? else {
        return Ok(());
    };
    if case.stable.status() != SalesReturnCaseStatus::PendingProcurement
        || case.credit_posted_at.is_some()
        || case.approval_subject_version > 0
    {
        return Ok(());
    }
    let linked = db.purchase_return_orders().find_by_sales_return_case(case_id, executor).await?;
    let all_dispatched = !linked.is_empty()
        && linked.iter().all(|pr| {
            matches!(
                pr.stable.status(),
                PurchaseReturnStatus::Returned
                    | PurchaseReturnStatus::Completed
                    | PurchaseReturnStatus::Voided
            )
        });
    if !all_dispatched {
        return Ok(());
    }
    case.update(
        SalesReturnCaseUpdate { status: Some(SalesReturnCaseStatus::PendingFinance), ..Default::default() },
        actor_id,
    )?;
    db.sales_return_cases().update(&mut case, executor).await?;
    if let Some(order) = db.sales_orders().find_by_id(case.sales_order_id.as_ref(), executor).await? {
        assign_sales_return_finance_tasks(db, rbac, &order, &case, executor).await?;
    }
    Ok(())
}

fn build_create_pr_command_receipt(
    req: &CreatePurchaseReturnOrderRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut parts = vec![
        req.purchase_order_id.to_string(),
        req.purchase_return_no.clone().unwrap_or_default(),
        req.sales_return_case_id.as_ref().map(ToString::to_string).unwrap_or_default(),
        req.sales_return_no.clone().unwrap_or_default(),
        req.return_mode.as_str().to_string(),
        req.submit_for_approval.to_string(),
        req.debit_amount.map(|a| a.to_string()).unwrap_or_default(),
        req.amount_adjustment_reason.clone().unwrap_or_default(),
        req.supplier_confirmation.clone().unwrap_or_default(),
    ];
    for line in &req.lines {
        parts.push(format!(
            "{}:{}:{}:{}",
            line.purchase_order_revision_line_id,
            line.return_quantity,
            line.warehouse_id.as_ref().map(ToString::to_string).unwrap_or_default(),
            line.line_debit_amount.map(|a| a.to_string()).unwrap_or_default()
        ));
    }
    CommandReceipt::from_payload(
        "pro-create-",
        actor.id(),
        "purchase_return_order.create",
        "purchase_return_order",
        key,
        &parts,
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_outbound_pr_command_receipt(
    order_id: &str,
    req: &OutboundPurchaseReturnOrderRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    CommandReceipt::from_resource_parts(
        "pro-outbound-",
        actor.id(),
        "purchase_return_order.outbound",
        "purchase_return_order",
        order_id,
        key,
        vec![
            req.expected_version.to_string(),
            req.note.clone().unwrap_or_default(),
            req.supplier_confirmation.clone().unwrap_or_default(),
        ],
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_complete_pr_command_receipt(
    order_id: &str,
    req: &CompletePurchaseReturnOrderRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    CommandReceipt::from_resource_parts(
        "pro-complete-",
        actor.id(),
        "purchase_return_order.complete",
        "purchase_return_order",
        order_id,
        key,
        vec![req.expected_version.to_string(), req.note.clone().unwrap_or_default()],
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_void_pr_command_receipt(
    order_id: &str,
    req: &VoidPurchaseReturnOrderRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    CommandReceipt::from_resource_parts(
        "pro-void-",
        actor.id(),
        "purchase_return_order.void",
        "purchase_return_order",
        order_id,
        key,
        vec![req.expected_version.to_string(), req.reason.clone()],
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_update_pr_command_receipt(
    id: &str,
    req: &UpdatePurchaseReturnOrderDraftRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut parts = vec![
        req.expected_version.to_string(),
        req.return_mode.map(|v| v.as_str().to_string()).unwrap_or_default(),
        req.debit_amount.map(|v| v.to_string()).unwrap_or_default(),
        req.amount_adjustment_reason.clone().unwrap_or_default(),
        req.supplier_confirmation.clone().unwrap_or_default(),
        req.lines.is_some().to_string(),
    ];
    if let Some(lines) = req.lines.as_ref() {
        for line in lines {
            parts.push(format!(
                "{}:{}:{}:{}",
                line.purchase_order_revision_line_id,
                line.return_quantity,
                line.warehouse_id.as_ref().map(ToString::to_string).unwrap_or_default(),
                line.line_debit_amount.map(|a| a.to_string()).unwrap_or_default()
            ));
        }
    }
    CommandReceipt::from_resource_parts(
        "pro-update-",
        actor.id(),
        "purchase_return_order.update",
        "purchase_return_order",
        id,
        key,
        parts,
    )
    .map(Some)
    .map_err(Error::from)
}

// 估算既往公司仓采购退货行已实际写入 `purchase_return_out` 成本冲减的数量（通常对应未在入仓时冲减的残次品份额）。
fn estimate_cost_reduced_qty(
    return_qty: Quantity,
    posted_reduction_gross: Option<Amount>,
    unit_cost_gross: Option<erp_core::money::UnitPrice>,
) -> Result<Quantity> {
    let zero_qty = Quantity::from_str("0").expect("字面量 0 必然合法");
    let zero = zero_qty.to_decimal();
    let (Some(gross), Some(unit_cost)) = (posted_reduction_gross, unit_cost_gross) else {
        return Ok(zero_qty);
    };
    let unit_dec = unit_cost.to_decimal();
    let gross_dec = gross.to_decimal();
    if unit_dec <= zero || gross_dec <= zero {
        return Ok(zero_qty);
    }
    let full_gross = (unit_dec * return_qty.to_decimal()).round_dp(2);
    if gross_dec == full_gross {
        return Ok(return_qty);
    }
    let est = (gross_dec / unit_dec).round_dp(4).min(return_qty.to_decimal()).max(zero);
    Ok(Quantity::try_from(est)?)
}

// 按 `post_purchase_return_out_line` 相同的优先扣减残次品规则，拆分本次退货出库的不合格隔离区份额与可用库存份额。
fn split_purchase_return_out_quantities(
    return_qty: Quantity,
    defective_before: Quantity,
    prefer_defective_first: bool,
) -> Result<(Quantity, Quantity)> {
    let zero = Amount::zero().to_decimal();
    let total_dec = return_qty.to_decimal();
    let defective_take_dec = if prefer_defective_first && defective_before.to_decimal() > zero {
        total_dec.min(defective_before.to_decimal())
    } else {
        zero
    };
    let available_take_dec = total_dec - defective_take_dec;
    Ok((Quantity::try_from(defective_take_dec)?, Quantity::try_from(available_take_dec)?))
}

// 计算关联「退公司仓」销售退货单已通过 `sales_return_in` 冲减的各销售行剩余额度（扣除既往已退回供应商的可用库存出库份额），
// 防止「客户退回公司仓（sales_return_in）」+「公司仓退回供应商（purchase_return_out）」在同一销售单上重复写两次 `CostStage::Reduction`。
async fn load_already_reversed_warehouse_return_qty(
    db: &Database,
    order: &PurchaseReturnOrder,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, erp_core::money::Quantity>> {
    let Some(case_id) = order.sales_return_case_id.as_ref() else {
        return Ok(HashMap::new());
    };
    let Some(case) = db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await? else {
        return Ok(HashMap::new());
    };
    if case.return_route != erp_returns::entity::returns::ReturnRoute::CompanyWarehouse {
        return Ok(HashMap::new());
    }
    let zero = Amount::zero().to_decimal();
    let case_lines =
        db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(case_id), executor).await?;
    let mut restocked_by_so_line = HashMap::new();
    for line in case_lines {
        if let Some(restocked) = line.restockable_quantity
            && restocked.to_decimal() > zero
        {
            *restocked_by_so_line.entry(line.sales_order_line_id.to_string()).or_insert(zero) +=
                restocked.to_decimal();
        }
    }
    if restocked_by_so_line.is_empty() {
        return Ok(HashMap::new());
    }

    // 扣除同一销售退货单下既往已出库/已完结的公司仓退货单实际消耗的「已重入库」抵扣量（残次品份额在出库时已自行冲减成本，不得扣减可用库存已冲减额度）。
    let prior_orders: Vec<PurchaseReturnOrderId> = db
        .purchase_return_orders()
        .find_by_sales_return_case(case_id, executor)
        .await?
        .into_iter()
        .filter(|pr| {
            pr.base.id != order.base.id
                && pr.return_mode == ReturnMode::CompanyWarehouseToSupplier
                && matches!(
                    pr.stable.status(),
                    erp_returns::entity::returns::PurchaseReturnStatus::Returned
                        | erp_returns::entity::returns::PurchaseReturnStatus::Completed
                )
        })
        .map(|pr| PurchaseReturnOrderId::new(pr.base.id))
        .collect();
    if !prior_orders.is_empty() {
        let mut prior_reduction_gross: HashMap<String, Amount> = HashMap::new();
        for pr_id in &prior_orders {
            let entries = db
                .cost_entries()
                .list_product_reductions_by_source("purchase_return_out", pr_id.as_ref(), executor)
                .await?;
            for entry in entries {
                prior_reduction_gross.insert(entry.source_line_id, entry.gross_amount);
            }
        }
        let prior_lines = db.purchase_return_lines().find_lines_by_orders(&prior_orders, executor).await?;
        let po_line_ids: Vec<String> =
            prior_lines.iter().map(|l| l.purchase_order_revision_line_id.to_string()).collect();
        let po_lines: HashMap<String, (erp_core::ids::SalesOrderLineId, Option<erp_core::money::UnitPrice>)> =
            db.purchase_order_revision_lines()
                .list_active_by_ids(&po_line_ids, executor)
                .await?
                .into_iter()
                .filter_map(|l| l.sales_order_line_id.map(|so| (l.base.id, (so, l.unit_cost_gross))))
                .collect();
        for pl in prior_lines {
            if let Some((so_line, unit_cost)) = po_lines.get(pl.purchase_order_revision_line_id.as_ref())
                && let Some(rem) = restocked_by_so_line.get_mut(so_line.as_ref())
            {
                let posted_reduced = estimate_cost_reduced_qty(
                    pl.return_quantity,
                    prior_reduction_gross.get(&pl.base.id).copied(),
                    *unit_cost,
                )?;
                let available_consumed =
                    (pl.return_quantity.to_decimal() - posted_reduced.to_decimal()).max(zero);
                *rem = (*rem - available_consumed).max(zero);
            }
        }
    }

    let mut result = HashMap::with_capacity(restocked_by_so_line.len());
    for (so_line, qty) in restocked_by_so_line {
        if qty > zero {
            result.insert(so_line, erp_core::money::Quantity::try_from(qty)?);
        }
    }
    Ok(result)
}

// 计算本次采购退货出库需要写入 `CostStage::Reduction` 的数量：
// - 残次隔离库存（`defective_take`）在销售退货入仓时未曾冲减成本，必须全额写入成本冲减；
// - 可用库存（`available_take`）仅扣除已通过 `sales_return_in` 冲减的额度，超出部分再写入成本冲减。
fn consume_unreversed_purchase_return_qty(
    sales_order_line_id: Option<&str>,
    defective_take: erp_core::money::Quantity,
    available_take: erp_core::money::Quantity,
    already_reversed_by_so_line: &mut HashMap<String, erp_core::money::Quantity>,
) -> Result<Option<erp_core::money::Quantity>> {
    let zero = Amount::zero().to_decimal();
    let defective_dec = defective_take.to_decimal();
    let available_dec = available_take.to_decimal();
    let unreversed_available_dec = if available_dec <= zero {
        zero
    } else if let Some(so_line_id) = sales_order_line_id
        && let Some(already) = already_reversed_by_so_line.get_mut(so_line_id)
    {
        let already_dec = already.to_decimal();
        if already_dec >= available_dec {
            *already = erp_core::money::Quantity::try_from(already_dec - available_dec)?;
            zero
        } else {
            *already = erp_core::money::Quantity::from_str("0")?;
            available_dec - already_dec
        }
    } else {
        available_dec
    };
    let total_to_reduce = defective_dec + unreversed_available_dec;
    if total_to_reduce <= zero {
        Ok(None)
    } else {
        Ok(Some(erp_core::money::Quantity::try_from(total_to_reduce)?))
    }
}

/// 在审批终审通过事务内推进采购退货单进入待执行/已退货状态并派发下游待办与成本冲减。
pub(super) async fn apply_purchase_return_order_final_approve(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order_id: &str,
    expected_subject_version: u32,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut order = db.purchase_return_orders().find_by_id(order_id, executor).await?.ok_or_else(|| {
        Error::NotFound(crate::errors::messages::reverse_flow::PURCHASE_RETURN_NOT_FOUND.to_string())
    })?;
    ensure_approval_subject_version(order.approval_subject_version, expected_subject_version)?;
    execute_purchase_return_domain_action(&mut order, ApprovalDomainAction::PurchaseReturnOrderApprove)?;

    let po = db.purchase_orders().find_by_id(order.purchase_order_id.as_ref(), executor).await?.ok_or_else(
        || Error::NotFound(crate::errors::messages::reverse_flow::PURCHASE_ORDER_NOT_FOUND.to_string()),
    )?;
    let order_id_typed = PurchaseReturnOrderId::new(order.base.id.clone());
    let lines = db
        .purchase_return_lines()
        .find_lines_by_orders(std::slice::from_ref(&order_id_typed), executor)
        .await?;

    if lines.is_empty() {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::PURCHASE_RETURN_LINE_MISSING_DISALLOWED.into(),
        ));
    }
    ensure_purchase_return_supplier_evidence(db, &order, executor).await?;
    match order.return_mode {
        ReturnMode::CompanyWarehouseToSupplier => {
            validate_po_revision_lines(db, &po, &lines, executor).await?;
            validate_warehouse_return_capacity(db, &po, &lines, Some(&order.base.id), executor).await?;
            order.mark_pending_execution(actor.id())?;
            db.purchase_return_orders().update(&mut order, executor).await?;
            assign_purchase_return_outbound_task(db, &po, &order, &lines, executor).await?;
            if let Some(case_id) = order.sales_return_case_id.as_ref() {
                complete_purchase_return_arrange_task_for_po(
                    db,
                    case_id.as_ref(),
                    &po.base.id,
                    actor.id(),
                    executor,
                )
                .await?;
                sync_sales_return_finance(db, &po.sales_order_id, actor, executor).await?;
            }
        },
        ReturnMode::DirectToSupplier | ReturnMode::NoPhysicalReturn => {
            if order.return_mode == ReturnMode::NoPhysicalReturn {
                ensure_no_physical_capacity(db, &po, &lines, Some(&order.base.id), executor).await?;
            }
            order.mark_returned(actor.id())?;
            let now = Instant::now();
            let mut already_reversed = if order.return_mode == ReturnMode::NoPhysicalReturn {
                Some(load_no_physical_reversed_cost(db, &order, &po, executor).await?)
            } else {
                None
            };
            let (source_tag, note_prefix) = if order.return_mode == ReturnMode::NoPhysicalReturn {
                ("purchase_return_no_physical", "采购无实物退回成本冲减")
            } else if order.direct_return.is_some() {
                ("sales_return_direct", "客户直退供应商成本冲减")
            } else {
                ("purchase_return_direct", "采购直退成本冲减")
            };
            for line in &lines {
                if let Some(po_rev_line) = db
                    .purchase_order_revision_lines()
                    .find_by_id(line.purchase_order_revision_line_id.as_ref(), executor)
                    .await?
                    && let Some(unit_cost) = po_rev_line.unit_cost_gross
                {
                    let cost_quantity = if let Some(reversed) = already_reversed.as_mut() {
                        let Some(quantity) = reversed.consume(&po_rev_line, line.return_quantity)? else {
                            continue;
                        };
                        quantity
                    } else {
                        line.return_quantity
                    };
                    let rate = po_rev_line
                        .input_tax_rate
                        .unwrap_or_else(|| Rate::from_str("0").expect("零税率合法"));
                    record_return_or_reship_cost(
                        db,
                        CostStage::Reduction,
                        Some(po.supplier_id.clone()),
                        &po.sales_order_id,
                        po_rev_line.sales_order_line_id.as_ref(),
                        unit_cost,
                        cost_quantity,
                        rate,
                        now,
                        source_tag,
                        &order.base.id,
                        &line.base.id,
                        Some(format!("{note_prefix}（{}）", order.purchase_return_no)),
                        executor,
                    )
                    .await?;
                }
            }
            let amount = order.debit_amount.ok_or_else(|| {
                Error::BusinessLogicError(
                    crate::errors::messages::reverse_flow::PURCHASE_RETURN_APPROVAL_MISSING.into(),
                )
            })?;
            post_purchase_debit(db, &mut order, &po, amount, actor, executor).await?;
            db.purchase_return_orders().update(&mut order, executor).await?;
            if let Some(case_id) = order.sales_return_case_id.as_ref() {
                complete_purchase_return_arrange_task_for_po(
                    db,
                    case_id.as_ref(),
                    &po.base.id,
                    actor.id(),
                    executor,
                )
                .await?;
                if order.return_mode == ReturnMode::DirectToSupplier {
                    post_confirmed_direct_sales_credit(db, rbac, case_id, &po, actor, executor).await?;
                } else if order.return_mode == ReturnMode::NoPhysicalReturn {
                    sync_sales_return_finance(db, &po.sales_order_id, actor, executor).await?;
                }
            }
            sync_posted_purchase_debit(db, rbac, &order, &po, actor, executor).await?;
        },
    }

    let audit = actor.clone().resource_log(
        "purchase_return_order.approve",
        "purchase_return_order",
        order.base.id,
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

async fn ensure_purchase_return_supplier_evidence(
    db: &Database,
    order: &PurchaseReturnOrder,
    executor: &mut dyn Executor,
) -> Result<()> {
    if order.supplier_confirmation.is_some() {
        return Ok(());
    }
    if order.return_mode != ReturnMode::CompanyWarehouseToSupplier {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::PURCHASE_RETURN_APPROVAL_BLOCKED.into(),
        ));
    }
    let amount = order.debit_amount.unwrap_or_else(Amount::zero);
    if amount > Amount::zero()
        && let Some(account) =
            db.payable_accounts().find_by_purchase_order(&order.purchase_order_id, executor).await?
        && amount > account.open_total
    {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::PURCHASE_RETURN_PAYMENT_BLOCKED.into(),
        ));
    }
    Ok(())
}

async fn post_confirmed_direct_sales_credit(
    db: &Database,
    rbac: &ReverseFlowPorts,
    case_id: &SalesReturnCaseId,
    purchase: &PurchaseOrder,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut case = db
        .sales_return_cases()
        .find_by_id(case_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound(crate::errors::messages::reverse_flow::HANDLE_NOT_FOUND.into()))?;
    if case.sales_order_id != purchase.sales_order_id {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::PROCUREMENT_SALES_ORDER_MISMATCH.into(),
        ));
    }
    if case.return_route != ReturnRoute::DirectToSupplier
        || case.resolution_mode != ResolutionMode::ReturnRefund
    {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::PROCUREMENT_CUSTOMER_BLOCKED.into(),
        ));
    }
    if case.credit_posted_at.is_some() {
        return Ok(());
    }
    if !matches!(
        case.stable.status(),
        SalesReturnCaseStatus::PendingProcurement | SalesReturnCaseStatus::PendingFinance
    ) {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::HANDLE_CUSTOMER_BLOCKED.into(),
        ));
    }
    let mut lines =
        db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(case_id), executor).await?;
    if lines.is_empty() {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::HANDLE_LINE_MISSING.into(),
        ));
    }
    for line in &mut lines {
        line.update(SalesReturnLineUpdate {
            received_quantity: Some(line.requested_quantity),
            ..Default::default()
        })?;
        db.sales_return_lines().update(line, executor).await?;
    }
    case.update(
        SalesReturnCaseUpdate { status: Some(SalesReturnCaseStatus::PendingFinance), ..Default::default() },
        actor.id(),
    )?;
    if let Some(amount) = case.credit_amount {
        post_sales_credit(db, &mut case, amount, actor, executor).await?;
        db.sales_return_cases().update(&mut case, executor).await?;
        sync_posted_sales_credit(db, rbac, &case, actor, executor).await?;
    } else if case.approval_subject_version == 0 {
        db.sales_return_cases().update(&mut case, executor).await?;
        let order =
            db.sales_orders().find_by_id(case.sales_order_id.as_ref(), executor).await?.ok_or_else(|| {
                Error::NotFound(crate::errors::messages::reverse_flow::SOURCE_SALES_ORDER_NOT_FOUND.into())
            })?;
        assign_sales_return_finance_tasks(db, rbac, &order, &case, executor).await?;
    } else {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::POST_CONFIRMED_DIRECT_SALES_CREDIT_APPROVAL_AMOUNT_MISSING
                .into(),
        ));
    }
    Ok(())
}

async fn sync_posted_purchase_debit(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: &PurchaseReturnOrder,
    purchase: &PurchaseOrder,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    refresh_warehouse_receipt_progress(db, &order.purchase_order_id, actor.id(), executor).await?;
    sync_return_finance(db, rbac.finance_responsibility.as_ref(), order.purchase_order_id.as_ref(), executor)
        .await?;
    sync_procurement_coverage_after_return(db, &purchase.sales_order_id, executor).await?;
    sync_purchase_return_completion(db, &order.purchase_order_id, actor, executor).await
}

// 构造采购退货单绑定命令，组织上下文取自原销售单结算主体，单据业务事实取自原采购单。
fn purchase_return_bind_command(
    order: &PurchaseReturnOrder,
    po: &PurchaseOrder,
    responsible_org_id: &str,
    creator_id: &str,
) -> Result<BindPublishedDefinitionCommand> {
    let scope_owner_user_id =
        po.owner_user_id.as_deref().map(str::trim).filter(|id| !id.is_empty()).map(ToOwned::to_owned);
    Ok(BindPublishedDefinitionCommand {
        document_type: DocumentType::PurchaseReturnOrder,
        business_object_id: order.base.id.clone(),
        business_object_version: order.base.version,
        context: BindingRevalidationContext::new(
            purchase_return_responsible_org_id(responsible_org_id)?,
            creator_id.to_string(),
        )
        .with_order_source(Some(OrderTaskSource::Purchase(po.base.id.clone())))
        .with_business_org_unit_id(Some(po.business_org_unit_id.clone()))
        .with_scope_owner_user_id(scope_owner_user_id),
    })
}

async fn persist_bound_purchase_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let _ = purchase_return_object_readable(
        &bind_command.context.organization_id,
        &bind_command.context.creator_id,
    )?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    let binding = binding.ok_or_else(|| {
        Error::Internal(crate::errors::messages::reverse_flow::PURCHASE_RETURN_BINDING_REQUIRED.to_string())
    })?;
    attach_published_binding(&mut document, binding)?;
    db.business_documents().create(&document, executor).await?;
    Ok(())
}

// 为已构造采购退货单登记 `BusinessDocument` 并绑定已发布 BPM 审批定义。
pub(super) async fn register_created_purchase_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: &PurchaseReturnOrder,
    po: &PurchaseOrder,
    actor: &AuditActor,
    responsible_org_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let bind_command = purchase_return_bind_command(order, po, responsible_org_id, actor.id())?;
    let document = new_registered_document(
        &order.base.id,
        DocumentType::PurchaseReturnOrder,
        order.purchase_return_no.clone(),
    )
    .map_err(crate::Error::from)?;
    persist_bound_purchase_return_document(db, rbac, document, &bind_command, actor, executor).await
}

async fn validate_po_revision_lines(
    db: &Database,
    po: &PurchaseOrder,
    lines: &[PurchaseReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    let rev_id = po.stable.current_revision_id.clone().ok_or_else(|| {
        Error::ValidationError(
            crate::errors::messages::reverse_flow::PURCHASE_ORDER_PURCHASE_RETURN_NOT_EFFECTIVE.to_string(),
        )
    })?;
    let rev_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&[rev_id.into()], executor).await?;
    let valid_po_lines: HashSet<&str> = rev_lines.iter().map(|l| l.base.id.as_str()).collect();
    for line in lines {
        if !valid_po_lines.contains(line.purchase_order_revision_line_id.as_ref()) {
            return Err(Error::ValidationError(
                crate::errors::messages::reverse_flow::PURCHASE_RETURN_LINE_INVALID.to_string(),
            ));
        }
    }
    Ok(())
}

async fn validate_warehouse_return_capacity(
    db: &Database,
    po: &PurchaseOrder,
    lines: &[PurchaseReturnLine],
    exclude_order_id: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let zero = Quantity::from_str("0")?.to_decimal();
    let po_id_typed = PurchaseOrderId::new(po.base.id.clone());
    let received_by_po_line =
        db.fulfillment().qualified_received_totals_by_purchase_revision_line(&po_id_typed, executor).await?;
    if received_by_po_line.is_empty() || received_by_po_line.values().all(|qty| qty.to_decimal() <= zero) {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::PURCHASE_ORDER_WAREHOUSE_MISSING.to_string(),
        ));
    }

    let all_revisions = db.purchase_order().list_revisions_by_order(&po_id_typed, executor).await?;
    let all_rev_ids: Vec<_> =
        all_revisions.into_iter().map(|r| erp_core::ids::PurchaseOrderRevisionId::new(r.base.id)).collect();
    let all_po_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&all_rev_ids, executor).await?;
    let sales_line_of_po_line: HashMap<String, String> = all_po_lines
        .iter()
        .filter_map(|l| l.sales_order_line_id.as_ref().map(|so| (l.base.id.clone(), so.to_string())))
        .collect();
    let mut received_by_key = HashMap::new();
    for (po_line_id, qty) in &received_by_po_line {
        let key =
            sales_line_of_po_line.get(po_line_id.as_ref()).cloned().unwrap_or_else(|| po_line_id.to_string());
        *received_by_key.entry(key).or_insert(zero) += qty.to_decimal();
    }

    let prior_orders = active_warehouse_returns(db, &po.base.id, executor).await?;
    let prior_ids: Vec<PurchaseReturnOrderId> = prior_orders
        .into_iter()
        .filter(|o| {
            Some(o.base.id.as_str()) != exclude_order_id
                && !matches!(o.stable.status(), PurchaseReturnStatus::Rejected | PurchaseReturnStatus::Voided)
        })
        .map(|o| PurchaseReturnOrderId::new(o.base.id))
        .collect();
    let prior_lines = db.purchase_return_lines().find_lines_by_orders(&prior_ids, executor).await?;
    let mut prior_by_key = HashMap::new();
    for pl in prior_lines {
        let key = sales_line_of_po_line
            .get(pl.purchase_order_revision_line_id.as_ref())
            .cloned()
            .unwrap_or_else(|| pl.purchase_order_revision_line_id.to_string());
        *prior_by_key.entry(key).or_insert(zero) += pl.return_quantity.to_decimal();
    }

    let receipt_mappings = db.fulfillment().posted_receipt_line_mappings(&po_id_typed, executor).await?;
    let po_line_of_receipt_line: HashMap<String, String> = receipt_mappings
        .iter()
        .map(|(receipt_line_id, po_rev_line_id)| (receipt_line_id.to_string(), po_rev_line_id.to_string()))
        .collect();
    let receipt_line_ids: Vec<_> =
        receipt_mappings.into_iter().map(|(receipt_line_id, _)| receipt_line_id).collect();
    let active_reservations =
        db.inventory().operable_reservations_for_purchase_receipt_lines(&receipt_line_ids, executor).await?;
    let mut reserved_by_key = HashMap::new();
    for reservation in active_reservations {
        if let Some(source_receipt_line_id) = reservation.source_receipt_line_id
            && let Some(po_line_id) = po_line_of_receipt_line.get(source_receipt_line_id.as_ref())
        {
            let key = sales_line_of_po_line.get(po_line_id).cloned().unwrap_or_else(|| po_line_id.clone());
            *reserved_by_key.entry(key).or_insert(zero) += reservation.reserved_quantity.to_decimal();
        }
    }

    let mut requested_by_key = HashMap::new();
    for line in lines {
        let key = sales_line_of_po_line
            .get(line.purchase_order_revision_line_id.as_ref())
            .cloned()
            .unwrap_or_else(|| line.purchase_order_revision_line_id.to_string());
        let total_req = *requested_by_key
            .entry(key.clone())
            .and_modify(|v| *v += line.return_quantity.to_decimal())
            .or_insert_with(|| line.return_quantity.to_decimal());
        check_unreserved_return_capacity(
            Quantity::try_from(total_req)?,
            Quantity::try_from(received_by_key.get(&key).copied().unwrap_or(zero))?,
            Quantity::try_from(prior_by_key.get(&key).copied().unwrap_or(zero))?,
            Quantity::try_from(reserved_by_key.get(&key).copied().unwrap_or(zero))?,
        )?;
    }
    Ok(())
}

fn check_unreserved_return_capacity(
    total_req: Quantity,
    received: Quantity,
    prior: Quantity,
    reserved: Quantity,
) -> Result<()> {
    let zero = Quantity::from_str("0")?.to_decimal();
    let total_req = total_req.to_decimal();
    let reserved = reserved.to_decimal();
    let raw_available = (received.to_decimal() - prior.to_decimal()).max(zero);
    let max_allowed = (raw_available - reserved).max(zero);
    if total_req > max_allowed {
        if reserved > zero && total_req <= raw_available {
            return Err(Error::BusinessLogicError(
                "该采购入库库存仍被销售预占，请先释放对应预占后再发起或过账采购退货".to_string(),
            ));
        }
        return Err(Error::ValidationError(crate::errors::formatting::reverse_flow!(
            purchase_return_quantity_exceeded,
            max_allowed,
            total_req = total_req
        )));
    }
    Ok(())
}

const PURCHASE_RETURN_AMOUNT_LABELS: ReturnAmountLabels = ReturnAmountLabels {
    negative_line: "行拟红字应付冲减金额不能为负数",
    exceed_line: "行拟红字应付冲减金额不得超过原采购明细的退货含税金额",
    exceed_header: "拟红字应付冲减金额不得超过原采购明细的退货含税金额",
    sum_mismatch: "采购退货明细拟红字金额合计必须与整单拟红字金额一致",
    reason_required: "修改拟红字应付冲减金额与参考合计不一致时，必须填写金额调整说明",
};

/// 按当前生效采购版本计算每行采购参考含税单价与默认应付冲减总额；保证表头与逐行拟红字金额一致，修改总额时校验调整说明。
pub(super) async fn apply_purchase_return_pricing(
    db: &Database,
    po: &PurchaseOrder,
    order: &mut PurchaseReturnOrder,
    lines: &mut [PurchaseReturnLine],
    reallocate_lines_to_header: bool,
    executor: &mut dyn Executor,
) -> Result<()> {
    let rev_id =
        po.stable.current_revision_id.clone().ok_or_else(|| {
            Error::ValidationError(crate::errors::messages::reverse_flow::PURCHASE_ORDER_PURCHASE_RETURN_AMOUNT_NOT_EFFECTIVE_DISALLOWED.to_string())
        })?;
    let rev_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&[rev_id.into()], executor).await?;
    let rev_map: HashMap<String, _> = rev_lines.into_iter().map(|l| (l.base.id.clone(), l)).collect();

    let mut line_defaults = Vec::with_capacity(lines.len());
    let mut line_inputs = Vec::with_capacity(lines.len());
    for line in lines.iter_mut() {
        let unit_cost =
            rev_map.get(line.purchase_order_revision_line_id.as_ref()).and_then(|l| l.unit_cost_gross);
        line.reference_unit_cost_gross = unit_cost;
        let line_default = match unit_cost {
            Some(cost) => {
                Amount::try_from((cost.to_decimal() * line.return_quantity.to_decimal()).round_dp(2))?
            },
            None => Amount::zero(),
        };
        line_defaults.push(line_default);
        line_inputs.push(line.line_debit_amount);
    }
    let (final_header, final_lines) = reconcile_return_amounts(
        &line_defaults,
        &line_inputs,
        order.debit_amount,
        reallocate_lines_to_header,
        order.amount_adjustment_reason.as_deref(),
        &PURCHASE_RETURN_AMOUNT_LABELS,
    )?;
    order.debit_amount = Some(final_header);
    for (line, amount) in lines.iter_mut().zip(final_lines) {
        if line.reference_unit_cost_gross.is_some()
            || line.line_debit_amount.is_some()
            || amount > Amount::zero()
        {
            line.line_debit_amount = Some(amount);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn dispatch_purchase_return_order_start(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: PurchaseReturnOrder,
    lines: &[PurchaseReturnLine],
    po: &PurchaseOrder,
    sales: &SalesOrder,
    actor: &AuditActor,
    command_receipt: Option<CommandReceipt>,
    idempotency_key: &str,
    resubmission_reason: Option<String>,
    executor: &mut dyn Executor,
) -> Result<()> {
    let adapter = purchase_return_adapter()?;
    ensure_purchase_return_supplier_evidence(db, &order, executor).await?;
    let id = order.base.id.clone();
    let binding = find_approval_binding(db, &id, executor).await?;
    let binding = require_purchase_return_binding(binding.as_ref())?.clone();
    let subject = purchase_return_subject_ref(&id)?;
    let organization_id = purchase_return_responsible_org_id(sales.settlement_party_id.as_ref())?;
    let now = Instant::now();
    let snapshot_payload = build_purchase_return_snapshot(
        &order,
        lines,
        po.supplier_id.clone(),
        &organization_id,
        actor.id(),
        now,
    )?;

    let existing_receipt = load_purchase_return_start_receipt(
        db,
        &subject,
        order.approval_subject_version,
        idempotency_key,
        executor,
    )
    .await?;
    let graph = load_start_graph(
        db,
        rbac,
        DocumentType::PurchaseReturnOrder,
        &binding,
        actor.id(),
        existing_receipt.as_ref(),
        executor,
    )
    .await?;
    let prepared =
        prepare_start(build_purchase_return_start_input(super::start_approval::ReverseStartInput {
            resubmission_reason: resubmission_reason.clone(),
            graph,
            binding: &binding,
            subject,
            subject_version: order.approval_subject_version,
            actor_id: actor.id(),
            organization_id: &organization_id,
            idempotency_key,
            receipt: existing_receipt,
            now,
        })?)?;

    persist_purchase_return_start(
        db,
        rbac,
        PurchaseReturnStartPersistInput {
            command_receipt,
            resubmission_reason,
            order,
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

// 在创建事务内校验采购来源、关联销售退货单、仓库入库上限、推进并发守卫、绑定 BPM 并写入草稿退货单与明细；
// 当 `submit_for_approval == true` 时直接发起 BPM 审批。
async fn persist_created_purchase_return_order(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut req: CreatePurchaseReturnOrderRequest,
    actor: AuditActor,
    executor: &mut dyn Executor,
) -> Result<PurchaseReturnOrderView> {
    rbac.identity
        .require(
            &actor,
            &internal::PURCHASE_RETURN_SOURCE,
            AccessTarget::record(req.purchase_order_id.as_ref())?,
            executor,
        )
        .await?;

    let submit_for_approval = req.submit_for_approval;
    let submit_key = req.idempotency_key.clone();
    if submit_for_approval {
        rbac.identity
            .require(
                &actor,
                &returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_SUBMIT,
                AccessTarget::Operation,
                executor,
            )
            .await?;
    }

    let command = build_create_pr_command_receipt(&req, &actor)?;
    if let Some(cmd) = command.as_ref()
        && let Some(committed_id) =
            ReturnsCommandReceiptService::new(db.clone()).committed_resource_id(cmd, executor).await?
    {
        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
            .load_purchase_return_order_view(&committed_id, executor)
            .await?);
    }

    let mut po =
        db.purchase_orders().find_by_id(req.purchase_order_id.as_ref(), executor).await?.ok_or_else(
            || Error::NotFound(crate::errors::messages::reverse_flow::PURCHASE_ORDER_NOT_FOUND.to_string()),
        )?;

    let normalized_no =
        req.sales_return_no.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(ToOwned::to_owned);
    if let Some(return_no) = normalized_no {
        let case_by_no =
            db.sales_return_cases().find_by_return_no(&return_no, executor).await?.ok_or_else(|| {
                Error::NotFound(crate::errors::formatting::reverse_flow!(
                    number_handle_not_found,
                    return_no = return_no
                ))
            })?;
        if let Some(explicit_id) = req.sales_return_case_id.as_ref()
            && explicit_id.as_ref() != case_by_no.base.id
        {
            return Err(Error::ValidationError(
                crate::errors::messages::reverse_flow::HANDLE_ORDER_NO_MISMATCH.to_string(),
            ));
        }
        req.sales_return_case_id = Some(SalesReturnCaseId::new(case_by_no.base.id));
    }
    if req.return_mode == ReturnMode::DirectToSupplier {
        return Err(Error::BusinessLogicError(
            crate::errors::messages::reverse_flow::CUSTOMER_SUPPLIER_PROCUREMENT_BLOCKED.into(),
        ));
    }
    if let Some(case_id) = req.sales_return_case_id.as_ref() {
        let mut case =
            db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await?.ok_or_else(|| {
                Error::NotFound(crate::errors::messages::reverse_flow::HANDLE_NOT_FOUND.to_string())
            })?;
        if case.sales_order_id != po.sales_order_id {
            return Err(Error::ValidationError(
                crate::errors::messages::reverse_flow::HANDLE_PURCHASE_ORDER_INVALID.to_string(),
            ));
        }
        if matches!(
            case.stable.status(),
            SalesReturnCaseStatus::Draft
                | SalesReturnCaseStatus::InApproval
                | SalesReturnCaseStatus::Rejected
                | SalesReturnCaseStatus::Voided
        ) {
            return Err(Error::BusinessLogicError(
                crate::errors::messages::reverse_flow::HANDLE_APPROVAL_ALREADY_VOIDED.into(),
            ));
        }
        if case.keep_in_warehouse_confirmed_at.is_some() {
            return Err(Error::BusinessLogicError(
                crate::errors::messages::reverse_flow::RETURN_CREATE_DISALLOWED.into(),
            ));
        }
        if case.supplier_recovery_waived_at.is_some() {
            return Err(Error::BusinessLogicError(
                crate::errors::messages::reverse_flow::SUPPLIER_CREATE_DISALLOWED.into(),
            ));
        }
        if case.return_route == ReturnRoute::DirectToSupplier {
            return Err(Error::BusinessLogicError(
                crate::errors::messages::reverse_flow::CUSTOMER_SUPPLIER_PROCUREMENT_BLOCKED.into(),
            ));
        }
        if req.return_mode == ReturnMode::CompanyWarehouseToSupplier {
            if case.return_route != ReturnRoute::CompanyWarehouse
                || case.resolution_mode != ResolutionMode::ReturnRefund
            {
                return Err(Error::BusinessLogicError(
                    crate::errors::messages::reverse_flow::PURCHASE_RETURN_RETURN_BLOCKED.into(),
                ));
            }
            if case.approval_subject_version > 0 && case.credit_posted_at.is_none() {
                return Err(Error::BusinessLogicError(
                    crate::errors::messages::reverse_flow::RETURN_ACCEPTANCE_BLOCKED.into(),
                ));
            }
        }
        if req.return_mode == ReturnMode::NoPhysicalReturn
            && (case.return_route != ReturnRoute::NoPhysicalReturn
                || case.resolution_mode != ResolutionMode::ReturnRefund)
        {
            return Err(Error::BusinessLogicError(
                crate::errors::messages::reverse_flow::PURCHASE_RETURN_RETURN_REFUND_BLOCKED.into(),
            ));
        }
        case.stable.touch(actor.id());
        db.sales_return_cases().update(&mut case, executor).await?;
    }

    let reallocate_lines_to_header =
        req.debit_amount.is_some() && !req.lines.iter().any(|l| l.line_debit_amount.is_some());
    let (_, mut order, mut lines) = build_purchase_return_order_and_lines(req, actor.id())?;
    validate_po_revision_lines(db, &po, &lines, executor).await?;
    if order.return_mode == ReturnMode::CompanyWarehouseToSupplier {
        validate_warehouse_return_capacity(db, &po, &lines, None, executor).await?;
    }
    if order.return_mode == ReturnMode::NoPhysicalReturn {
        ensure_no_physical_capacity(db, &po, &lines, None, executor).await?;
    }
    apply_purchase_return_pricing(db, &po, &mut order, &mut lines, reallocate_lines_to_header, executor)
        .await?;

    let mut sales =
        db.sales_orders().find_by_id(po.sales_order_id.as_ref(), executor).await?.ok_or_else(|| {
            Error::NotFound(crate::errors::messages::reverse_flow::SOURCE_SALES_ORDER_NOT_FOUND.to_string())
        })?;
    sales.advance_procurement_guard(actor.id())?;
    db.sales_orders().update(&mut sales, executor).await?;
    db.purchase_orders().update(&mut po, executor).await?;

    let audit = actor.clone().resource_log(
        "purchase_return_order.create",
        "purchase_return_order",
        order.base.id.clone(),
    )?;
    let mut creation = MongoCreation {
        db,
        rbac,
        order: &order,
        po: &po,
        lines: &lines,
        responsible_org_id: sales.settlement_party_id.as_ref(),
        actor: &actor,
        audit: &audit,
    };
    persist_creation(&mut creation, executor).await?;
    if let Some(cmd) = command.as_ref() {
        ReturnsCommandReceiptService::new(db.clone())
            .save_resource(cmd, order.base.id.clone(), audit.base.id.clone(), executor)
            .await?;
    }

    if submit_for_approval {
        let key = submit_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("create-submit-{}", order.base.id));
        let normalized = normalize_idempotency_key(&key)?.as_str().to_string();
        start_purchase_return_order_approval(&mut order)?;
        dispatch_purchase_return_order_start(
            db,
            rbac,
            order.clone(),
            &lines,
            &po,
            &sales,
            &actor,
            None,
            &normalized,
            None,
            executor,
        )
        .await?;
    }

    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
        .load_purchase_return_order_view(&order.base.id, executor)
        .await?)
}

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
    order: &'a PurchaseReturnOrder,
    po: &'a PurchaseOrder,
    lines: &'a [PurchaseReturnLine],
    responsible_org_id: &'a str,
    actor: &'a AuditActor,
    audit: &'a erp_audit::AuditLog,
}

#[async_trait::async_trait]
impl CreationSteps for MongoCreation<'_> {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
        register_created_purchase_return_document(
            self.db,
            self.rbac,
            self.order,
            self.po,
            self.actor,
            self.responsible_org_id,
            executor,
        )
        .await
    }
    async fn persist_return(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_purchase_return_order_with_lines(self.db, self.order, self.lines, executor).await?;
        Ok(())
    }
    async fn audit(&mut self, executor: &mut dyn Executor) -> Result<()> {
        persist_log(self.db, self.audit, executor).await?;
        Ok(())
    }
}

#[cfg(test)]
mod purchase_return_approval_binding_tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use erp_core::common::time::Instant;
    use erp_core::ids::{
        PurchaseOrderId, PurchaseReturnOrderId, SalesOrderId, SalesOrderRevisionId, SupplierAccountId,
        WarehouseId,
    };
    use erp_procurement::entity::facts::PaymentTermFact;
    use erp_procurement::entity::purchase_order::{
        FulfillmentResponsibility, PurchaseOrder, PurchaseOrderData, PurchaseType,
    };
    use erp_returns::entity::returns::{PurchaseReturnOrderData, ReturnMode};
    use erp_workflow::ports::OrderTaskSource;
    use erp_workflow::service::approval::binding::{
        BindingDecision, attach_published_binding, binding_decision, binding_from_published,
    };
    use erp_workflow::service::approval::policy::{DocumentApprovalPolicy, policy_of};
    use erp_workflow::service::document_registry::new_registered_document;

    use super::{DocumentType, PurchaseReturnOrder, purchase_return_adapter, purchase_return_bind_command};

    fn draft_order() -> PurchaseReturnOrder {
        PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: None,
                return_mode: ReturnMode::CompanyWarehouseToSupplier,
            },
            "admin-1",
        )
        .expect("草稿必须可构造")
    }

    fn sample_purchase_order() -> PurchaseOrder {
        PurchaseOrder::new(
            PurchaseOrderId::new("po-1"),
            PurchaseOrderData {
                business_org_unit_id: "dept-procurement-1".into(),
                purchase_no: "PO-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                sales_order_revision_id: SalesOrderRevisionId::new("sor-1"),
                creation_basis_id: "basis-1".into(),
                supplier_id: SupplierAccountId::new("sup-1"),
                purchase_type: PurchaseType::Physical,
                payment_term_code: "NET-30".into(),
                fulfillment_responsibility: FulfillmentResponsibility::Warehouse,
                owner_user_id: "buyer-1".into(),
                target_warehouse_id: Some(WarehouseId::new("wh-1")),
            },
            "admin-1",
            |code| Ok(PaymentTermFact::new(code)),
        )
        .expect("采购单必须可构造")
    }

    #[test]
    fn purchase_return_policy_and_adapter_require_bpm_approval() {
        let policy = policy_of(DocumentType::PurchaseReturnOrder).expect("采购退货政策必须存在");
        let DocumentApprovalPolicy::ProcessRequired(required) = &policy else {
            panic!("采购退货必须是 PROCESS_REQUIRED");
        };
        assert_eq!(required.document_type, DocumentType::PurchaseReturnOrder);
        assert_eq!(required.process_kind, ProcessKind::PurchaseReturnOrder);
        assert_eq!(binding_decision(policy.requirement()), BindingDecision::RequirePublished);
        purchase_return_adapter().expect("采购退货单必须已注册完整审批适配器");
    }

    #[test]
    fn create_binds_published_definition_with_order_facts_against_settlement_org() {
        let order = draft_order();
        let po = sample_purchase_order();
        let command =
            purchase_return_bind_command(&order, &po, "org-settlement-1", "admin-1").expect("绑定命令");
        assert_eq!(command.document_type, DocumentType::PurchaseReturnOrder);
        assert_eq!(command.business_object_id, order.base.id);
        assert_eq!(command.context.organization_id, "org-settlement-1");
        assert_eq!(command.context.order_source, Some(OrderTaskSource::Purchase("po-1".into())));
        assert_eq!(command.context.business_org_unit_id.as_deref(), Some("dept-procurement-1"));
        assert_eq!(command.context.scope_owner_user_id.as_deref(), Some("buyer-1"));
        command
            .context
            .ensure_order_facts(command.document_type)
            .expect("采购退货绑定上下文必须通过订单事实校验");

        let mut document = new_registered_document(
            &order.base.id,
            DocumentType::PurchaseReturnOrder,
            order.purchase_return_no.clone(),
        )
        .expect("可注册");
        let binding =
            binding_from_published(ApprovalProcessDefinitionId::new("def-1"), 1, Instant::from_unix_secs(10))
                .expect("测试绑定");
        attach_published_binding(&mut document, binding.clone()).expect("绑定成功");
        assert_eq!(document.approval_binding, Some(binding));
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
mod creation_authorization_tests {
    use persistence_core::testing::SnapshotExecutor;

    use super::super::testing::{actor, denied, process};
    use super::*;

    // 统一来源授权失败必须先于注册、写入、审计及命令回包读取。
    #[tokio::test]
    async fn creation_authorizes_the_purchase_source_before_any_business_io() {
        let process = process().await;
        let actor = actor();
        let request: CreatePurchaseReturnOrderRequest = serde_json::from_value(serde_json::json!({
            "purchase_return_no": "PR-test",
            "purchase_order_id": "purchase-source",
            "return_mode": "company_warehouse_to_supplier",
            "lines": [{"purchase_order_revision_line_id": "line", "return_quantity": "1", "warehouse_id": "wh-1"}]
        }))
        .unwrap();
        denied(
            persist_created_purchase_return_order(
                &process.db,
                &process.rbac,
                request,
                actor,
                &mut SnapshotExecutor::default(),
            )
            .await,
        );
    }

    // 回归检查：公司仓退货入库（sales_return_in）仅冲减了合格可重入库数量（restockable_quantity）；
    // 当公司仓退供应商出库扣减残次品隔离库存时，残次品部分从未在入仓时冲减成本，必须全额写入 CostStage::Reduction，
    // 且不得抵扣可用库存的已冲减额度；仅有可用库存部分才抵扣 sales_return_in 已冲减额度。
    #[test]
    fn purchase_return_outbound_cost_always_reduces_defective_stock_and_deducts_available_stock() {
        let qty = |s: &str| erp_core::money::Quantity::from_str(s).unwrap();

        // 精确场景：退仓验收 10 件（6 件合格可重入库已冲减成本 + 4 件残次品进隔离区未冲减成本）。
        // 退回 4 件（优先全额从残次品隔离区出库）→ 必须写入 4 件 CostStage::Reduction，且 6 件合格已冲减额度保持不变。
        let (defective_take, available_take) =
            split_purchase_return_out_quantities(qty("4"), qty("4"), true).unwrap();
        assert_eq!((defective_take, available_take), (qty("4"), qty("0")));
        let mut reversed = HashMap::from([("sol-1".to_string(), qty("6"))]);
        assert_eq!(
            consume_unreversed_purchase_return_qty(
                Some("sol-1"),
                defective_take,
                available_take,
                &mut reversed
            )
            .unwrap(),
            Some(qty("4"))
        );
        assert_eq!(reversed.get("sol-1").copied(), Some(qty("6")));

        // 随后第二张采购退货单再退 6 件（隔离区已空，全额从可用库存出库）→ 已由 sales_return_in 冲减，不重复写 Reduction。
        let (defective_take_2, available_take_2) =
            split_purchase_return_out_quantities(qty("6"), qty("0"), true).unwrap();
        assert_eq!((defective_take_2, available_take_2), (qty("0"), qty("6")));
        assert_eq!(
            consume_unreversed_purchase_return_qty(
                Some("sol-1"),
                defective_take_2,
                available_take_2,
                &mut reversed
            )
            .unwrap(),
            None
        );
        assert_eq!(reversed.get("sol-1").copied(), Some(qty("0")));

        // 混合单次出库：退 8 件（4 件残次 + 4 件可用）→ 仅对 4 件残次写 Reduction，可用已冲减额度剩余 2。
        let (d_mix, a_mix) = split_purchase_return_out_quantities(qty("8"), qty("4"), true).unwrap();
        assert_eq!((d_mix, a_mix), (qty("4"), qty("4")));
        let mut mixed = HashMap::from([("sol-1".to_string(), qty("6"))]);
        assert_eq!(
            consume_unreversed_purchase_return_qty(Some("sol-1"), d_mix, a_mix, &mut mixed).unwrap(),
            Some(qty("4"))
        );
        assert_eq!(mixed.get("sol-1").copied(), Some(qty("2")));

        // 无关联销售退货单的独立采购退货（prefer_defective_first=false）→ 全额冲减。
        let (d_standalone, a_standalone) =
            split_purchase_return_out_quantities(qty("5"), qty("4"), false).unwrap();
        assert_eq!((d_standalone, a_standalone), (qty("0"), qty("5")));
        let mut standalone = HashMap::new();
        assert_eq!(
            consume_unreversed_purchase_return_qty(
                Some("sol-1"),
                d_standalone,
                a_standalone,
                &mut standalone
            )
            .unwrap(),
            Some(qty("5"))
        );

        // 既往采购退货行已写入成本冲减量反推（避免后续批次误扣可用额度）。
        let unit_cost = erp_core::money::UnitPrice::from_str("25.00").unwrap();
        assert_eq!(
            estimate_cost_reduced_qty(qty("4"), Some(Amount::from_str("100.00").unwrap()), Some(unit_cost))
                .unwrap(),
            qty("4")
        );
        assert_eq!(estimate_cost_reduced_qty(qty("6"), None, Some(unit_cost)).unwrap(), qty("0"));
    }

    #[test]
    fn restore_warehouse_arrangement_never_resurrects_terminal_case_and_ignores_unapproved_peers() {
        use erp_core::ids::SalesOrderId;
        use erp_returns::entity::returns::{
            CaseType, PurchaseReturnOrderData, SalesReturnCase, SalesReturnCaseData,
        };

        let make_case = |status: SalesReturnCaseStatus| {
            let mut case = SalesReturnCase::new(
                SalesReturnCaseId::new("src-1"),
                SalesReturnCaseData {
                    return_no: "SR-1".into(),
                    sales_order_id: SalesOrderId::new("so-1"),
                    acceptance_id: None,
                    case_type: CaseType::Return,
                    resolution_mode: ResolutionMode::ReturnRefund,
                    reason: "退货".into(),
                    discovered_at: Instant::from_unix_secs(100),
                    return_route: ReturnRoute::CompanyWarehouse,
                    evidence_attachment_ids: vec![],
                },
                "sales-1",
            )
            .unwrap();
            case.credit_posted_at = Some(Instant::from_unix_secs(200));
            case.stable.status = status;
            case
        };
        let make_pro = |id: &str, status: PurchaseReturnStatus| {
            let mut pro = PurchaseReturnOrder::new(
                PurchaseReturnOrderId::new(id),
                PurchaseReturnOrderData {
                    purchase_return_no: format!("PR-{id}"),
                    purchase_order_id: PurchaseOrderId::new("po-1"),
                    sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                    return_mode: ReturnMode::CompanyWarehouseToSupplier,
                },
                "buyer-1",
            )
            .unwrap();
            pro.stable.status = status;
            pro
        };

        let voided = make_pro("pro-1", PurchaseReturnStatus::Voided);
        // 终态 Completed / Voided 售后单绝不能被拉回 PendingProcurement。
        assert!(!should_restore_warehouse_arrangement(
            &voided,
            &make_case(SalesReturnCaseStatus::Completed),
            std::slice::from_ref(&voided)
        ));
        assert!(!should_restore_warehouse_arrangement(
            &voided,
            &make_case(SalesReturnCaseStatus::Voided),
            std::slice::from_ref(&voided)
        ));

        // 仅剩草稿/驳回/审批中的兄弟采购退货单不算有效处置，PendingFinance 应恢复安排任务。
        let peer_draft = make_pro("pro-2", PurchaseReturnStatus::Draft);
        let peer_rejected = make_pro("pro-3", PurchaseReturnStatus::Rejected);
        assert!(should_restore_warehouse_arrangement(
            &voided,
            &make_case(SalesReturnCaseStatus::PendingFinance),
            &[voided.clone(), peer_draft, peer_rejected]
        ));

        // 存在已审批生效（PendingExecution / Returned / Completed）的兄弟采购退货单时无需恢复。
        let peer_approved = make_pro("pro-4", PurchaseReturnStatus::PendingExecution);
        assert!(!should_restore_warehouse_arrangement(
            &voided,
            &make_case(SalesReturnCaseStatus::PendingFinance),
            &[voided.clone(), peer_approved]
        ));
    }

    #[test]
    fn update_and_outbound_command_receipts_include_lines_and_supplier_confirmation() {
        use erp_core::ids::{PurchaseOrderRevisionLineId, WarehouseId};
        use erp_returns::dto::CreatePurchaseReturnLineRequest;

        let actor = actor();
        let line_a = CreatePurchaseReturnLineRequest {
            purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("porl-1"),
            return_quantity: Quantity::from_str("2").unwrap(),
            warehouse_id: Some(WarehouseId::new("wh-1")),
            line_debit_amount: Some(Amount::from_str("20.00").unwrap()),
        };
        let mut line_b = line_a.clone();
        line_b.return_quantity = Quantity::from_str("3").unwrap();
        let req_1 = UpdatePurchaseReturnOrderDraftRequest {
            expected_version: 1,
            return_mode: None,
            debit_amount: None,
            amount_adjustment_reason: None,
            supplier_confirmation: None,
            lines: Some(vec![line_a]),
            idempotency_key: Some("k-pr-upd-1".into()),
        };
        let req_2 = UpdatePurchaseReturnOrderDraftRequest { lines: Some(vec![line_b]), ..req_1.clone() };
        assert_ne!(
            build_update_pr_command_receipt("pro-1", &req_1, &actor).unwrap(),
            build_update_pr_command_receipt("pro-1", &req_2, &actor).unwrap()
        );

        let out_1 = OutboundPurchaseReturnOrderRequest {
            expected_version: 2,
            note: None,
            supplier_confirmation: Some("供应商确认单-A".into()),
            idempotency_key: Some("k-pr-out-1".into()),
        };
        let out_2 = OutboundPurchaseReturnOrderRequest {
            supplier_confirmation: Some("供应商确认单-B".into()),
            ..out_1.clone()
        };
        assert_ne!(
            build_outbound_pr_command_receipt("pro-1", &out_1, &actor).unwrap(),
            build_outbound_pr_command_receipt("pro-1", &out_2, &actor).unwrap()
        );
    }

    #[test]
    fn warehouse_return_capacity_blocks_reserved_po_receipt_stock() {
        let q = |s: &str| Quantity::from_str(s).unwrap();
        assert!(check_unreserved_return_capacity(q("5"), q("10"), q("2"), q("3")).is_ok());
        let err = check_unreserved_return_capacity(q("6"), q("10"), q("2"), q("3")).unwrap_err();
        assert!(matches!(err, Error::BusinessLogicError(msg) if msg.contains("预占")));
    }
}
