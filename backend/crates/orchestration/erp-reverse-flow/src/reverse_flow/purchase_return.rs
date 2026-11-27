//! PurchaseReturnOrder 无审批登记、业务创建、仓库退货出库、结案、作废与审计的原子流程。
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use application_core::{AuditActor, CommandReceipt};
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId, SalesReturnCaseId};
use erp_core::money::Rate;
use erp_finance::entity::cost::CostStage;
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_inventory::service::returns::{PurchaseReturnOutLine, post_purchase_return_out_line};
use erp_permissions::{internal, purchase_order, returns};
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_procurement::repository::purchase_source_update::find_open_for_purchase;
use erp_read_models::returns_center::dto::{PurchaseReturnLineView, PurchaseReturnOrderView};
use erp_read_models::returns_center::{ReturnsReadService, enrich_purchase_return_order_views};
use erp_returns::dto::{
    CompletePurchaseReturnOrderRequest, CreatePurchaseReturnOrderRequest, OutboundPurchaseReturnOrderRequest,
    VoidPurchaseReturnOrderRequest,
};
use erp_returns::entity::returns::{
    PurchaseReturnLine, PurchaseReturnOrder, PurchaseReturnStatus, ReturnMode, SalesReturnCaseStatus,
    SalesReturnCaseUpdate,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::active_warehouse_returns;
use erp_returns::repository::prelude::*;
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::purchase_return::{
    build_purchase_return_order_and_lines, persist_purchase_return_order_with_lines,
};
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::document_registry::business_document::ApprovalDefinitionBinding;
use erp_workflow::entity::document_registry::{BusinessDocument, DocumentType};
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::prelude::*;
use erp_workflow::service::approval::binding::{
    BindPublishedDefinitionCommand, BindingDecision, binding_decision,
};
use erp_workflow::service::approval::business_adapter::{BindingRevalidationContext, adapter_spec_of};
use erp_workflow::service::approval::policy::{DocumentApprovalPolicy, policy_of};
use erp_workflow::service::document_registry::{new_registered_document, persist_registered_document};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsProcess;
use super::return_cost::record_return_or_reship_cost;
use super::return_tasks::{
    assign_purchase_return_outbound_task, assign_sales_return_finance_tasks,
    close_voided_purchase_return_outbound_tasks, complete_purchase_return_arrange_task_for_po,
    complete_purchase_return_outbound_tasks,
};
use crate::{Error, Result, ReverseFlowPorts};

impl ReturnsProcess {
    /// 建立采购退货单与全部明细行（跨集合事务写入）。
    ///
    /// 同一事务解析 `sales_return_no` / `sales_return_case_id` 并校验归属、阻断无入库直发单走公司仓退货、
    /// 校验累计退货上限、推进来源销售并发守卫、注册 `BusinessDocument`（`NO_APPROVAL`）、写入退货单与全部明细并派发仓储出库待办。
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
                        .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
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
                        let current = db
                            .purchase_return_orders()
                            .find_by_id(&committed_id, executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
                        let current_lines = db
                            .purchase_return_lines()
                            .find_lines_by_orders(&[PurchaseReturnOrderId::new(current.base.id.clone())], executor)
                            .await?;
                        return build_enriched_purchase_return_view(&db, current, current_lines, executor).await;
                    }
                    order
                        .ensure_outbound_executable(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    let po = db
                        .purchase_orders()
                        .find_by_id(order.purchase_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("原采购单不存在".to_string()))?;

                    let order_id_typed = PurchaseReturnOrderId::new(order.base.id.clone());
                    let lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(std::slice::from_ref(&order_id_typed), executor)
                        .await?;
                    if lines.is_empty() {
                        return Err(Error::ValidationError("采购退货单缺少明细行，无法执行出库".to_string()));
                    }

                    // 校验每一处出库仓库的数据范围
                    let mut checked_warehouses: HashSet<String> = HashSet::new();
                    for line in &lines {
                        let warehouse_id = line.warehouse_id.as_ref().ok_or_else(|| {
                            Error::ValidationError("公司仓采购退货明细缺少出库仓库".to_string())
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

                    let mut already_reversed_by_so_line = load_already_reversed_warehouse_return_qty(
                        &db,
                        &order,
                        executor,
                    )
                    .await?;
                    let now = Instant::now();
                    for line in &lines {
                        let warehouse_id = line.warehouse_id.clone().ok_or_else(|| {
                            Error::ValidationError("公司仓采购退货明细缺少出库仓库".to_string())
                        })?;
                        let po_rev_line = db
                            .purchase_order_revision_lines()
                            .find_by_id(line.purchase_order_revision_line_id.as_ref(), executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("原采购明细版本不存在".to_string()))?;
                        let sku_id = po_rev_line.sku_id.ok_or_else(|| {
                            Error::ValidationError(
                                "原采购明细不是商品行（缺少 SKU），无法执行仓库退货出库".to_string(),
                            )
                        })?;
                        post_purchase_return_out_line(
                            &db,
                            executor,
                            &PurchaseReturnOutLine {
                                purchase_return_order_id: order.base.id.clone(),
                                purchase_return_line_id: line.base.id.clone(),
                                warehouse_id,
                                sku_id,
                                quantity: line.return_quantity,
                                prefer_defective_first: order.sales_return_case_id.is_some(),
                            },
                            now,
                            actor.id(),
                        )
                        .await?;

                        if let Some(unit_cost) = po_rev_line.unit_cost_gross {
                            let cost_qty = consume_unreversed_purchase_return_qty(
                                po_rev_line.sales_order_line_id.as_ref().map(AsRef::as_ref),
                                line.return_quantity,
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
                                    Some(format!("公司仓采购退货出库成本冲减（{}）", order.purchase_return_no)),
                                    executor,
                                )
                                .await?;
                            }
                        }
                    }

                    order.mark_returned_with_note(actor.id(), req.note.as_deref())?;
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    complete_purchase_return_outbound_tasks(&db, &order.base.id, actor.id(), executor).await?;
                    advance_linked_sales_return_to_pending_finance(
                        &db,
                        &rbac,
                        order.sales_return_case_id.as_ref(),
                        actor.id(),
                        executor,
                    )
                    .await?;
                    sync_return_finance(
                        &db,
                        rbac.finance_responsibility.as_ref(),
                        order.purchase_order_id.as_ref(),
                        executor,
                    )
                    .await?;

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

                    build_enriched_purchase_return_view(&db, order, lines, executor).await
                })
            })
            .await
    }

    /// 确认采购退货单结案（直退单需通过采购变更单生效自动结案；公司仓退货单需已完成出库且无未完结退货款票任务）。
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
                        .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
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
                        let current = db
                            .purchase_return_orders()
                            .find_by_id(&committed_id, executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
                        let current_lines = db
                            .purchase_return_lines()
                            .find_lines_by_orders(&[PurchaseReturnOrderId::new(current.base.id.clone())], executor)
                            .await?;
                        return build_enriched_purchase_return_view(&db, current, current_lines, executor).await;
                    }
                    if order.return_mode == ReturnMode::DirectToSupplier {
                        return Err(Error::BusinessLogicError(
                            "客户直退供应商单须待关联采购变更单生效后自动结案，不能手动确认完成".into(),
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
                            "关联采购单尚有未完成的采购依据更新，请待采购变更生效后自动结案".into(),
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
                            "关联采购单尚有未完成的退货退款或红票待办，不能手动结案".into(),
                        ));
                    }

                    order.mark_completed_with_note(actor.id(), req.note.as_deref())?;
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    advance_linked_sales_return_to_pending_finance(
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

                    let lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(&[PurchaseReturnOrderId::new(order.base.id.clone())], executor)
                        .await?;
                    build_enriched_purchase_return_view(&db, order, lines, executor).await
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
                        .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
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
                        let current = db
                            .purchase_return_orders()
                            .find_by_id(&committed_id, executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("采购退货单不存在".to_string()))?;
                        let current_lines = db
                            .purchase_return_lines()
                            .find_lines_by_orders(&[PurchaseReturnOrderId::new(current.base.id.clone())], executor)
                            .await?;
                        return build_enriched_purchase_return_view(&db, current, current_lines, executor).await;
                    }
                    order
                        .ensure_voidable(req.expected_version)
                        .map_err(|err| Error::ConflictError(err.to_string()))?;

                    order.mark_voided_with_reason(actor.id(), Some(&req.reason))?;
                    db.purchase_return_orders().update(&mut order, executor).await?;
                    close_voided_purchase_return_outbound_tasks(&db, &order.base.id, &actor, executor).await?;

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

                    let lines = db
                        .purchase_return_lines()
                        .find_lines_by_orders(&[PurchaseReturnOrderId::new(order.base.id.clone())], executor)
                        .await?;
                    build_enriched_purchase_return_view(&db, order, lines, executor).await
                })
            })
            .await
    }
}

async fn advance_linked_sales_return_to_pending_finance(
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
    if case.stable.status() != SalesReturnCaseStatus::PendingProcurement {
        return Ok(());
    }
    let linked = db.purchase_return_orders().find_by_sales_return_case(case_id, executor).await?;
    let all_dispatched = !linked.is_empty()
        && linked.iter().all(|pr| {
            matches!(
                pr.stable.status(),
                PurchaseReturnStatus::Returned | PurchaseReturnStatus::Completed | PurchaseReturnStatus::Voided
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
        let lines = db
            .sales_return_lines()
            .find_lines_by_cases(std::slice::from_ref(case_id), executor)
            .await?;
        assign_sales_return_finance_tasks(db, rbac, &order, &case, &lines, executor).await?;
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
    ];
    for line in &req.lines {
        parts.push(format!(
            "{}:{}:{}",
            line.purchase_order_revision_line_id,
            line.return_quantity,
            line.warehouse_id.as_ref().map(ToString::to_string).unwrap_or_default()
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
        vec![req.expected_version.to_string(), req.note.clone().unwrap_or_default()],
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

async fn build_enriched_purchase_return_view(
    db: &Database,
    order: PurchaseReturnOrder,
    lines: Vec<PurchaseReturnLine>,
    executor: &mut dyn Executor,
) -> Result<PurchaseReturnOrderView> {
    let mut views = vec![PurchaseReturnOrderView {
        id: order.base.id,
        purchase_return_no: order.purchase_return_no,
        purchase_order_id: order.purchase_order_id.to_string(),
        purchase_order_no: None,
        supplier_name: None,
        sales_return_case_id: order.sales_return_case_id.map(|id| id.to_string()),
        sales_return_no: None,
        return_mode: order.return_mode,
        void_reason: order.void_reason,
        outbound_note: order.outbound_note,
        completion_note: order.completion_note,
        status: order.stable.status(),
        version: order.base.version,
        created_at: order.base.created_at,
        lines: lines
            .into_iter()
            .map(|line| PurchaseReturnLineView {
                id: line.base.id,
                purchase_order_revision_line_id: line.purchase_order_revision_line_id.to_string(),
                return_quantity: line.return_quantity,
                warehouse_id: line.warehouse_id.map(|w| w.to_string()),
            })
            .collect(),
    }];
    enrich_purchase_return_order_views(db, &mut views, executor).await?;
    Ok(views.pop().expect("单条采购退货视图必存在"))
}

// 计算关联「退公司仓」销售退货单已通过 `sales_return_in` 冲减的各销售行剩余额度（扣除既往已退回供应商的公司仓退货出库量），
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
    let zero = erp_core::money::Quantity::from_str("0")?.to_decimal();
    let case_lines = db
        .sales_return_lines()
        .find_lines_by_cases(std::slice::from_ref(case_id), executor)
        .await?;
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

    // 扣除同一销售退货单下既往已出库/已完结的公司仓退货单已消耗的重复冲减抵扣量。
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
        let prior_lines = db.purchase_return_lines().find_lines_by_orders(&prior_orders, executor).await?;
        let po_line_ids: Vec<String> = prior_lines
            .iter()
            .map(|l| l.purchase_order_revision_line_id.to_string())
            .collect();
        let po_lines: HashMap<String, erp_core::ids::SalesOrderLineId> = db
            .purchase_order_revision_lines()
            .list_active_by_ids(&po_line_ids, executor)
            .await?
            .into_iter()
            .filter_map(|l| l.sales_order_line_id.map(|so| (l.base.id, so)))
            .collect();
        for pl in prior_lines {
            if let Some(so_line) = po_lines.get(pl.purchase_order_revision_line_id.as_ref())
                && let Some(rem) = restocked_by_so_line.get_mut(so_line.as_ref())
            {
                *rem = (*rem - pl.return_quantity.to_decimal()).max(zero);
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

// 消耗已通过 `sales_return_in` 冲减的数量，只返回尚未冲减的差额（例如不可重入库残次品退供应商）。
fn consume_unreversed_purchase_return_qty(
    sales_order_line_id: Option<&str>,
    return_qty: erp_core::money::Quantity,
    already_reversed_by_so_line: &mut HashMap<String, erp_core::money::Quantity>,
) -> Result<Option<erp_core::money::Quantity>> {
    let zero = erp_core::money::Quantity::from_str("0")?.to_decimal();
    let Some(so_line_id) = sales_order_line_id else {
        return Ok(Some(return_qty));
    };
    let Some(already) = already_reversed_by_so_line.get_mut(so_line_id) else {
        return Ok(Some(return_qty));
    };
    let already_dec = already.to_decimal();
    let return_dec = return_qty.to_decimal();
    if already_dec >= return_dec {
        let next = already_dec - return_dec;
        *already = erp_core::money::Quantity::try_from(next)?;
        return Ok(None);
    }
    let delta = return_dec - already_dec;
    *already = erp_core::money::Quantity::from_str("0")?;
    if delta <= zero {
        Ok(None)
    } else {
        Ok(Some(erp_core::money::Quantity::try_from(delta)?))
    }
}

// 采购退货创建必须跳过绑定：政策只能是 `NO_APPROVAL`。返回 `SkipNoApproval`。政策缺失或误登记为必须审批时返回部署不变量错误。
fn purchase_return_create_binding_decision() -> Result<BindingDecision> {
    let policy = policy_of(DocumentType::PurchaseReturnOrder)?;
    match &policy {
        DocumentApprovalPolicy::NoApproval(no_approval) => {
            if no_approval.document_type != DocumentType::PurchaseReturnOrder {
                return Err(Error::Internal("采购退货政策类型不匹配".to_string()));
            }
            Ok(binding_decision(policy.requirement()))
        },
        DocumentApprovalPolicy::ProcessRequired(_) => {
            Err(Error::Internal("采购退货必须是 NO_APPROVAL，不得绑定流程".to_string()))
        },
    }
}

// 确认采购退货创建路径不得查询发布定义。绑定决定不是跳过时返回错误。
fn ensure_purchase_return_skips_approval_binding() -> Result<BindingDecision> {
    let decision = purchase_return_create_binding_decision()?;
    if decision != BindingDecision::SkipNoApproval {
        return Err(Error::Internal("采购退货创建必须跳过审批绑定".to_string()));
    }
    Ok(decision)
}

// 采购退货不得注册空审批适配器。适配器登记存在时返回部署不变量错误。
fn ensure_purchase_return_has_no_adapter() -> Result<()> {
    if adapter_spec_of(DocumentType::PurchaseReturnOrder).is_ok() {
        return Err(Error::Internal("采购退货不得注册审批适配器".to_string()));
    }
    Ok(())
}

// 原采购单作为绑定上下文组织，不得用空串补位。
//
// `order` 为待登记采购退货单。返回非空采购单标识。采购单为空时返回校验错误。
fn purchase_return_binding_organization_id(order: &PurchaseReturnOrder) -> Result<String> {
    let org = order.purchase_order_id.to_string();
    if org.trim().is_empty() {
        return Err(Error::ValidationError("采购退货未关联原采购单，请先核对原单".to_string()));
    }
    Ok(org)
}

// 构造采购退货创建绑定命令。客户端不得提交定义 ID。
//
// `order` 为待登记采购退货单。原采购单为空时返回校验错误。
fn purchase_return_bind_command(
    order: &PurchaseReturnOrder,
    creator_id: &str,
) -> Result<BindPublishedDefinitionCommand> {
    Ok(BindPublishedDefinitionCommand {
        document_type: DocumentType::PurchaseReturnOrder,
        business_object_id: order.base.id.clone(),
        business_object_version: order.base.version,
        context: BindingRevalidationContext::new(
            purchase_return_binding_organization_id(order)?,
            creator_id.to_string(),
        ),
    })
}

// 将绑定端口返回值落实为采购退货注册行：空绑定保持未绑定。
//
// `document` 为采购退货注册行；`binding` 为统一绑定端口返回值。固定返回 `None`。端口返回绑定或注册行已预置绑定时返回错误。
fn apply_purchase_return_create_binding(
    document: &mut BusinessDocument,
    binding: Option<ApprovalDefinitionBinding>,
) -> Result<Option<ApprovalDefinitionBinding>> {
    if binding.is_some() {
        return Err(Error::Internal("采购退货为 NO_APPROVAL，不得写入审批绑定".to_string()));
    }
    if document.approval_binding.is_some() {
        return Err(Error::Internal("采购退货注册行不得预置审批绑定".to_string()));
    }
    if document.document_type != DocumentType::PurchaseReturnOrder {
        return Err(Error::Internal("采购退货创建只能注册 PurchaseReturnOrder 单据".to_string()));
    }
    Ok(None)
}

// 在调用方事务内登记采购退货单据并证明空绑定。
//
// 必须先确认政策跳过，再调用统一绑定端口；不得查询发布定义后假装成功。政策非无审批、端口返回绑定或写入失败时返回错误。
async fn persist_unbound_purchase_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    mut document: BusinessDocument,
    bind_command: &BindPublishedDefinitionCommand,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let _ = ensure_purchase_return_skips_approval_binding()?;
    ensure_purchase_return_has_no_adapter()?;
    let binding = rbac.runtime.bind_document(db, bind_command, actor, executor).await?;
    apply_purchase_return_create_binding(&mut document, binding)?;
    persist_registered_document(db, &document, executor).await.map_err(crate::Error::from)
}

// 为已构造采购退货登记 `BusinessDocument` 并调用统一绑定端口。绑定端口或注册写入失败时返回错误。
pub(super) async fn register_created_purchase_return_document(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: &PurchaseReturnOrder,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let bind_command = purchase_return_bind_command(order, actor.id())?;
    let document = new_registered_document(
        &order.base.id,
        DocumentType::PurchaseReturnOrder,
        order.purchase_return_no.clone(),
    )
    .map_err(crate::Error::from)?;
    persist_unbound_purchase_return_document(db, rbac, document, &bind_command, actor, executor).await
}

// 在创建事务内校验采购来源、关联销售退货单、仓库入库上限、推进并发守卫、写入退货单与明细并派发仓储出库待办。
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

    let command = build_create_pr_command_receipt(&req, &actor)?;
    if let Some(cmd) = command.as_ref()
        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
            .committed_resource_id(cmd, executor)
            .await?
    {
        return Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
            .purchase_return_created_result(&committed_id, req.purchase_order_id.as_ref(), &actor, executor)
            .await?);
    }

    let mut po = db
        .purchase_orders()
        .find_by_id(req.purchase_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("原采购单不存在".to_string()))?;

    // 解析并校验关联的销售退货/异常处理单（支持传 sales_return_case_id 和/或 sales_return_no）。
    let normalized_no = req
        .sales_return_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if let Some(return_no) = normalized_no {
        let case_by_no = db
            .sales_return_cases()
            .find_by_return_no(&return_no, executor)
            .await?
            .ok_or_else(|| Error::NotFound(format!("未找到编号为「{return_no}」的销售售后处理单")))?;
        if let Some(explicit_id) = req.sales_return_case_id.as_ref()
            && explicit_id.as_ref() != case_by_no.base.id
        {
            return Err(Error::ValidationError("销售售后处理单主键与单号不一致，请核对".to_string()));
        }
        req.sales_return_case_id = Some(SalesReturnCaseId::new(case_by_no.base.id));
    }
    if let Some(case_id) = req.sales_return_case_id.as_ref() {
        let case = db
            .sales_return_cases()
            .find_by_id(case_id.as_ref(), executor)
            .await?
            .ok_or_else(|| Error::NotFound("关联的销售售后处理单不存在".to_string()))?;
        if case.sales_order_id != po.sales_order_id {
            return Err(Error::ValidationError("关联的销售售后处理单不属于本采购单对应的销售单".to_string()));
        }
        if case.stable.status() == SalesReturnCaseStatus::Voided {
            return Err(Error::BusinessLogicError("关联的销售售后处理单已作废，不能关联采购退货单".to_string()));
        }
    }

    let (_, order, lines) = build_purchase_return_order_and_lines(req, actor.id())?;
    let rev_id = po
        .stable
        .current_revision_id
        .clone()
        .ok_or_else(|| Error::ValidationError("原采购单尚未生效，不能创建采购退货单".to_string()))?;
    let rev_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&[rev_id.into()], executor).await?;
    let valid_po_lines: HashSet<&str> = rev_lines.iter().map(|l| l.base.id.as_str()).collect();
    for line in &lines {
        if !valid_po_lines.contains(line.purchase_order_revision_line_id.as_ref()) {
            return Err(Error::ValidationError("采购退货明细不属于原采购单当前生效版本".to_string()));
        }
    }

    // 公司仓退供应商模式：阻断无仓收入库的供应商直发采购单，并按「跨版本合格入库 - 既往未作废公司仓退货」校验逐行上限。
    if order.return_mode == ReturnMode::CompanyWarehouseToSupplier {
        let zero = erp_core::money::Quantity::from_str("0")?.to_decimal();
        let po_id_typed = PurchaseOrderId::new(po.base.id.clone());
        let received_by_po_line = db
            .fulfillment()
            .qualified_received_totals_by_purchase_revision_line(&po_id_typed, executor)
            .await?;
        if received_by_po_line.is_empty()
            || received_by_po_line.values().all(|qty| qty.to_decimal() <= zero)
        {
            return Err(Error::BusinessLogicError(
                "该采购单尚无仓库合格入库记录（例如供应商直发单），不能创建公司仓退供应商单".to_string(),
            ));
        }

        // 同时按稳定销售行汇总跨版本合格入库，兼容采购改单后新版本行 ID 变化的情况。
        let all_revisions = db.purchase_order().list_revisions_by_order(&po_id_typed, executor).await?;
        let all_rev_ids: Vec<_> = all_revisions
            .into_iter()
            .map(|r| erp_core::ids::PurchaseOrderRevisionId::new(r.base.id))
            .collect();
        let all_po_lines =
            db.purchase_order_revision_lines().find_lines_by_revision_ids(&all_rev_ids, executor).await?;
        let sales_line_of_po_line: HashMap<String, String> = all_po_lines
            .iter()
            .filter_map(|l| l.sales_order_line_id.as_ref().map(|so| (l.base.id.clone(), so.to_string())))
            .collect();
        let mut received_by_key = HashMap::new();
        for (po_line_id, qty) in &received_by_po_line {
            let key = sales_line_of_po_line
                .get(po_line_id.as_ref())
                .cloned()
                .unwrap_or_else(|| po_line_id.to_string());
            *received_by_key.entry(key).or_insert(zero) += qty.to_decimal();
        }

        let prior_orders = active_warehouse_returns(db, &po.base.id, executor).await?;
        let prior_ids: Vec<PurchaseReturnOrderId> =
            prior_orders.into_iter().map(|o| PurchaseReturnOrderId::new(o.base.id)).collect();
        let prior_lines = db.purchase_return_lines().find_lines_by_orders(&prior_ids, executor).await?;
        let mut prior_by_key = HashMap::new();
        for pl in prior_lines {
            let key = sales_line_of_po_line
                .get(pl.purchase_order_revision_line_id.as_ref())
                .cloned()
                .unwrap_or_else(|| pl.purchase_order_revision_line_id.to_string());
            *prior_by_key.entry(key).or_insert(zero) += pl.return_quantity.to_decimal();
        }

        let mut requested_by_key = HashMap::new();
        for line in &lines {
            let key = sales_line_of_po_line
                .get(line.purchase_order_revision_line_id.as_ref())
                .cloned()
                .unwrap_or_else(|| line.purchase_order_revision_line_id.to_string());
            let total_req = *requested_by_key
                .entry(key.clone())
                .and_modify(|v| *v += line.return_quantity.to_decimal())
                .or_insert_with(|| line.return_quantity.to_decimal());
            let max_allowed = received_by_key.get(&key).copied().unwrap_or(zero)
                - prior_by_key.get(&key).copied().unwrap_or(zero);
            if total_req > max_allowed {
                return Err(Error::ValidationError(format!(
                    "采购退货数量（{total_req}）超过当前可退仓库合格入库余量（{}）",
                    max_allowed.max(zero)
                )));
            }
        }
    }

    // 推进来源销售单守卫并对采购单执行 CAS 更新，防止并发超退。
    let mut sales = db
        .sales_orders()
        .find_by_id(po.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("来源销售单不存在".to_string()))?;
    sales.advance_procurement_guard(actor.id())?;
    db.sales_orders().update(&mut sales, executor).await?;
    db.purchase_orders().update(&mut po, executor).await?;

    let audit = actor.clone().resource_log(
        "purchase_return_order.create",
        "purchase_return_order",
        order.base.id.clone(),
    )?;
    let mut creation = MongoCreation { db, rbac, order: &order, lines: &lines, actor: &actor, audit: &audit };
    persist_creation(&mut creation, executor).await?;
    if let Some(cmd) = command.as_ref() {
        ReturnsCommandReceiptService::new(db.clone())
            .save_resource(cmd, order.base.id.clone(), audit.base.id.clone(), executor)
            .await?;
    }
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
    }

    Ok(ReturnsReadService::new(db.clone(), rbac.identity.clone())
        .purchase_return_created_result(&order.base.id, order.purchase_order_id.as_ref(), &actor, executor)
        .await?)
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
    order: &'a PurchaseReturnOrder,
    lines: &'a [PurchaseReturnLine],
    actor: &'a AuditActor,
    audit: &'a erp_audit::AuditLog,
}

#[async_trait::async_trait]
impl CreationSteps for MongoCreation<'_> {
    async fn register_document(&mut self, executor: &mut dyn Executor) -> Result<()> {
        register_created_purchase_return_document(self.db, self.rbac, self.order, self.actor, executor).await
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
mod purchase_return_no_approval_tests {
    use bpm::ProcessKind;
    use bpm::ids::ApprovalProcessDefinitionId;
    use erp_core::common::time::Instant;
    use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
    use erp_returns::entity::returns::{PurchaseReturnOrderData, ReturnMode};
    use erp_workflow::service::approval::binding::binding_from_published;
    use erp_workflow::service::document_registry::new_registered_document;

    use super::{
        BindingDecision, DocumentApprovalPolicy, DocumentType, PurchaseReturnOrder,
        apply_purchase_return_create_binding, ensure_purchase_return_has_no_adapter,
        ensure_purchase_return_skips_approval_binding, policy_of, purchase_return_bind_command,
        purchase_return_create_binding_decision,
    };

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

    // 验证采购退货只登记 `document_type`、`approval_requirement`、`process_kind`，不为无审批单据注册空适配器。
    #[test]
    fn purchase_return_policy_is_no_approval_identity_only() {
        let policy = policy_of(DocumentType::PurchaseReturnOrder).expect("采购退货政策必须存在");
        let DocumentApprovalPolicy::NoApproval(no_approval) = &policy else {
            panic!("采购退货必须是 NO_APPROVAL");
        };
        assert_eq!(no_approval.document_type, DocumentType::PurchaseReturnOrder);
        assert_eq!(no_approval.process_kind, ProcessKind::PurchaseReturnOrder);
        assert_eq!(
            purchase_return_create_binding_decision().expect("绑定决定"),
            BindingDecision::SkipNoApproval
        );
        assert_eq!(
            ensure_purchase_return_skips_approval_binding().expect("必须跳过"),
            BindingDecision::SkipNoApproval
        );
        ensure_purchase_return_has_no_adapter().expect("不得注册空适配器");
    }

    // 验证创建采购退货仍注册 `BusinessDocument`；统一端口只能返回空绑定，注册行保持未绑定。
    #[test]
    fn create_registers_document_and_returns_empty_binding() {
        let order = draft_order();
        let command = purchase_return_bind_command(&order, "admin-1").expect("绑定命令");
        assert_eq!(command.document_type, DocumentType::PurchaseReturnOrder);
        assert_eq!(command.business_object_id, order.base.id);
        assert_eq!(command.context.organization_id, "po-1");

        let mut document = new_registered_document(
            &order.base.id,
            DocumentType::PurchaseReturnOrder,
            order.purchase_return_no.clone(),
        )
        .expect("可注册");
        assert!(document.approval_binding.is_none());
        let empty = apply_purchase_return_create_binding(&mut document, None).expect("空绑定");
        assert!(empty.is_none());
        assert!(document.approval_binding.is_none());

        let forged =
            binding_from_published(ApprovalProcessDefinitionId::new("def-1"), 1, Instant::from_unix_secs(10))
                .expect("测试绑定");
        assert!(apply_purchase_return_create_binding(&mut document, Some(forged)).is_err());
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

    // 回归检查：公司仓退货入库（sales_return_in）已冲减的成本数量，在公司仓退回供应商（purchase_return_out）时不得二次重复冲减；
    // 仅对未曾冲减的差额（如不可重入库残次品退供应商）或独立采购退货单写成本冲减。
    #[test]
    fn purchase_return_outbound_cost_deducts_already_reversed_sales_return_in_quantity() {
        let qty = |s: &str| erp_core::money::Quantity::from_str(s).unwrap();
        let mut reversed = HashMap::from([("sol-1".to_string(), qty("3"))]);

        // 全部已由 sales_return_in 冲减（退回 3 <= 已重入库 3）→ 不写第二次 Reduction。
        assert_eq!(
            consume_unreversed_purchase_return_qty(Some("sol-1"), qty("3"), &mut reversed).unwrap(),
            None
        );
        assert_eq!(reversed.get("sol-1").copied(), Some(qty("0")));

        // 混合场景（已重入库 3，另有 1 件残次品一并退供应商共 4 件）→ 仅冲减未冲减的 1 件差额。
        let mut mixed = HashMap::from([("sol-1".to_string(), qty("3"))]);
        assert_eq!(
            consume_unreversed_purchase_return_qty(Some("sol-1"), qty("4"), &mut mixed).unwrap(),
            Some(qty("1"))
        );

        // 分批退回供应商（先退 2 件，再退 2 件，共 4 件 > 已重入库 3 件）→ 第一批 0，第二批 1。
        let mut split = HashMap::from([("sol-1".to_string(), qty("3"))]);
        assert_eq!(
            consume_unreversed_purchase_return_qty(Some("sol-1"), qty("2"), &mut split).unwrap(),
            None
        );
        assert_eq!(
            consume_unreversed_purchase_return_qty(Some("sol-1"), qty("2"), &mut split).unwrap(),
            Some(qty("1"))
        );

        // 无关联销售退货单的独立采购退货 → 全额冲减。
        let mut standalone = HashMap::new();
        assert_eq!(
            consume_unreversed_purchase_return_qty(Some("sol-1"), qty("5"), &mut standalone).unwrap(),
            Some(qty("5"))
        );
    }
}
