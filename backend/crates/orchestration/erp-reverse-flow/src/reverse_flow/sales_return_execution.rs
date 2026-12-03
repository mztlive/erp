//! 销售异常/退货处理单执行命令：补发/重做、仓储退货入仓验收、结案与作废，及客户验收任务联动。
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use application_core::{AuditActor, CommandReceipt};
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::AccountKind;
use erp_core::common::source::SourceType;
use erp_core::common::time::Instant;
use erp_core::ids::{
    DeliveryId, DeliveryLineId, ElectronicDeliveryId, SalesOrderId, SalesReturnCaseId, SalesReturnLineId,
    ServiceFulfillmentId, SkuId, WarehouseId, WorkItemId,
};
use erp_core::money::Quantity;
use erp_finance::entity::cost::CostStage;
use erp_fulfillment::entity::fulfillment::{
    Delivery, DeliveryData, DeliveryLine, DeliveryLineData, DeliveryTrackingEntry, DeliveryType,
    ElectronicDelivery, ElectronicDeliveryData, FulfillmentFactType, FulfillmentResult, ServiceFulfillment,
    ServiceFulfillmentData,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_fulfillment::service::document_number::next_delivery_no;
use erp_identity::entity::authorization::{FactValue, ObjectFacts};
use erp_identity::{AccessTarget, Error as IdentityError};
use erp_inventory::service::returns::{
    SalesReturnInLine, WarehouseReshipLine, post_sales_return_in_line, post_warehouse_reship_line,
};
use erp_permissions::{internal, purchase_order, returns, sales_order};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::PurchaseOrderRepositoryExt;
use erp_procurement::repository::purchase_source_update::find_open_for_purchase;
use erp_read_models::fulfillment_center::repository::{
    AcceptanceFulfillmentProgress, load_customer_acceptance_progress,
};
use erp_read_models::returns_center::enrich_sales_return_case_views;
use erp_read_models::returns_center::sales_return_disposition::purchase_return_arrange_targets;
use erp_read_models::sales_money_progress::SalesMoneyProgressReader;
use erp_returns::dto::{
    CompleteSalesReturnCaseRequest, ReshipSalesReturnCaseRequest, SalesReturnCaseView,
    VoidSalesReturnCaseRequest, WarehouseInspectSalesReturnRequest,
};
use erp_returns::entity::returns::{
    PurchaseReturnStatus, ResolutionMode, ReturnMode, ReturnRoute, SalesReturnCase, SalesReturnCaseStatus,
    SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::ReturnsService;
use erp_returns::service::command_receipt::ReturnsCommandReceiptService;
use erp_returns::service::direct_return_completion::evaluate_customer_settlement_coverage;
use erp_sales::entity::sales_order::{BusinessType, FulfillmentProgress};
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_sales::service::sales_order::progress::update_sales_order_money_progress;
use erp_workflow::WorkItemExt;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::work_item::{
    AssignmentSource, WorkItem, WorkItemData, WorkItemPriority, WorkItemType,
};
use erp_workflow::repository::prelude::*;
use erp_workflow::service::document_registry::{new_registered_document, persist_registered_document};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsProcess;
use super::reship_completion::{reship_accepted, sync_reship_return_completion};
use super::return_closure::{guard_sales_order, refresh_sales_money_progress};
use super::return_cost::{
    record_return_or_reship_cost, record_warehouse_return_cost, resolve_sales_line_unit_cost,
};
use super::return_posting::{post_sales_credit, sync_posted_sales_credit};
use super::return_tasks::{
    assign_purchase_return_arrange_tasks, assign_sales_return_finance_tasks, close_voided_sales_return_tasks,
    complete_all_open_sales_return_tasks, complete_sales_return_tasks,
};
use super::sales_return::parse_fact_type;
use crate::{Error, Result, ReverseFlowPorts};

const ACCEPTANCE_OBJECT_TYPE: &str = "sales_order";
const ACCEPTANCE_OWNER_ROLE: &str = "sales_order_owner";

impl ReturnsProcess {
    /// 对「补发/重做」模式的处理单执行一次补发或重做：
    /// - 仓发补发：生成补发 `Delivery`（`WarehouseShip`），直接从目标仓可用库存扣减并写 `WarehouseShipOut`（库存不足直接阻断，不产生负库存也不自动采购）；
    /// - 供应商直发补发：生成补发 `Delivery`（`SupplierDirect`），不改自有库存、不改采购应付；
    /// - 电子交付/服务重做：生成新的已确认重做记录并标记 `RESHIP`；
    /// - 完成后唤醒/保持销售负责人的客户验收登记任务，让客户对补发批次正向签收。
    pub async fn reship_sales_return_case(
        &self,
        id: &str,
        req: ReshipSalesReturnCaseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::SALES_RETURN_SALES_RETURN_CASE_RESHIP,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let command = build_reship_command_receipt(&case_id, &req, &actor)?;
                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::return_handle_failed)?;
                    let sales_order_authorized =
                        has_sales_order_detail_access(&rbac, &actor, case.sales_order_id.as_ref(), executor)
                            .await?;

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let mut lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;

                    // 幂等重放前先只读解析目标明细索引并完成仓库/采购单/销售单记录级授权，
                    // 不提前调用 `record_reship`，避免全额补发后的幂等重试被误判为超额补发。
                    let target_indices = resolve_reship_target_indices(&lines, &req)?;
                    authorize_reship_targets(
                        &db,
                        &rbac,
                        &actor,
                        sales_order_authorized,
                        &lines,
                        &target_indices,
                        &req,
                        executor,
                    )
                    .await?;

                    // 幂等重放：同操作人同幂等键同载荷直接返回当前视图，不重复出库、补发或记账。
                    if let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                        .committed_resource_id(&command, executor)
                        .await?
                    {
                        let mut view = ReturnsService::new(db.clone())
                            .load_sales_return_case_view(&committed_id, executor)
                            .await?;
                        view.can_view_sales_order = sales_order_authorized;
                        enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor)
                            .await?;
                        return Ok(view);
                    }

                    ensure_reship_preconditions(&case, req.expected_version)?;

                    // 并发守卫：推进销售单采购守卫版本，与验收、采购变更、建单串行化。
                    let mut sales_order = db
                        .sales_orders()
                        .find_by_id(case.sales_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::confirm_sales_order_not_found)?;
                    sales_order.advance_procurement_guard(actor.id())?;
                    db.sales_orders().update(&mut sales_order, executor).await?;

                    let applied_indices = apply_reship_inputs(&mut lines, &req)?;
                    let sku_by_sales_line = load_sales_line_skus(&db, &case.sales_order_id, executor).await?;
                    let now = Instant::now();

                    type WarehouseReshipItem = (usize, Quantity, WarehouseId, Option<String>, Option<String>);
                    type DirectReshipLine =
                        (usize, Quantity, Option<erp_core::ids::PurchaseLineSalesAllocationId>);
                    type DirectReshipGroup = (Option<String>, Option<String>, Vec<DirectReshipLine>);
                    type WarehouseReshipGroup = (Option<String>, Option<String>, Vec<(usize, Quantity)>);

                    let mut warehouse_items: Vec<WarehouseReshipItem> = Vec::new();
                    let mut direct_groups: HashMap<String, DirectReshipGroup> = HashMap::new();
                    let mut electronic_items: Vec<(usize, Quantity)> = Vec::new();
                    let mut service_items: Vec<(usize, Quantity)> = Vec::new();

                    for (idx, qty) in &applied_indices {
                        let line = &lines[*idx];
                        let fact_type = parse_fact_type(line.source_fulfillment_fact_type.as_deref())?;
                        match fact_type {
                            FulfillmentFactType::Delivery => {
                                let source_delivery = match line.source_delivery_id.as_deref() {
                                    Some(delivery_id) => {
                                        db.deliveries().find_by_id(delivery_id, executor).await?
                                    },
                                    None => None,
                                };
                                let source_line = match line.source_fulfillment_line_id.as_deref() {
                                    Some(line_id) => {
                                        db.delivery_lines().find_by_id(line_id, executor).await?
                                    },
                                    None => None,
                                };
                                let addr_enc = source_delivery
                                    .as_ref()
                                    .and_then(|d| d.address_snapshot_encrypted.clone());
                                let addr_fp = source_delivery
                                    .as_ref()
                                    .and_then(|d| d.address_snapshot_fingerprint.clone());
                                match source_delivery.as_ref().map(|d| d.delivery_type) {
                                    Some(DeliveryType::SupplierDirect) => {
                                        let po_id = source_delivery
                                            .as_ref()
                                            .and_then(|d| d.purchase_order_id.as_ref())
                                            .map(ToString::to_string)
                                            .ok_or_else(crate::errors::messages::reverse_flow::supplier_procurement_missing)?;
                                        let entry = direct_groups.entry(po_id).or_insert_with(|| {
                                            (addr_enc.clone(), addr_fp.clone(), Vec::new())
                                        });
                                        if entry.0.is_none() {
                                            entry.0 = addr_enc;
                                            entry.1 = addr_fp;
                                        }
                                        entry.2.push((
                                            *idx,
                                            *qty,
                                            source_line.and_then(|l| l.purchase_line_sales_allocation_id),
                                        ));
                                    },
                                    _ => {
                                        let warehouse_id = req
                                            .warehouse_id
                                            .clone()
                                            .or_else(|| {
                                                source_delivery.as_ref().and_then(|d| d.warehouse_id.clone())
                                            })
                                            .ok_or_else(crate::errors::messages::reverse_flow::warehouse_required)?;
                                        warehouse_items.push((*idx, *qty, warehouse_id, addr_enc, addr_fp));
                                    },
                                }
                            },
                            FulfillmentFactType::ElectronicDelivery => {
                                electronic_items.push((*idx, *qty));
                            },
                            FulfillmentFactType::ServiceFulfillment => {
                                service_items.push((*idx, *qty));
                            },
                        }
                    }

                    // 1) 仓发补发（按仓库分组校验仓库范围、生成补发发货单、扣减可用库存并写成本事实）
                    let mut by_warehouse: HashMap<String, WarehouseReshipGroup> = HashMap::new();
                    for (idx, qty, wh_id, addr_enc, addr_fp) in warehouse_items {
                        let entry = by_warehouse
                            .entry(wh_id.to_string())
                            .or_insert_with(|| (addr_enc.clone(), addr_fp.clone(), Vec::new()));
                        if entry.0.is_none() {
                            entry.0 = addr_enc;
                            entry.1 = addr_fp;
                        }
                        entry.2.push((idx, qty));
                    }
                    for (wh_id, (addr_enc, addr_fp, group)) in by_warehouse {
                        rbac.identity
                            .require(
                                &actor,
                                &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES,
                                AccessTarget::record(&wh_id)?,
                                executor,
                            )
                            .await?;
                        let warehouse_id = WarehouseId::new(wh_id);
                        let delivery_id = DeliveryId::new(next_id());
                        let delivery_no = next_delivery_no(&db).await?;
                        let tracking_entries = build_reship_tracking_entries(&lines, &group, &req);
                        let mut delivery = Delivery::new_reship(
                            delivery_id.clone(),
                            DeliveryData {
                                delivery_no: delivery_no.clone(),
                                delivery_type: DeliveryType::WarehouseShip,
                                sales_order_id: case.sales_order_id.clone(),
                                purchase_order_id: None,
                                warehouse_id: Some(warehouse_id.clone()),
                                tracking_entries,
                                address_snapshot_encrypted: addr_enc,
                                address_snapshot_fingerprint: addr_fp,
                            },
                            case_id_typed.clone(),
                        )?;
                        let mut delivery_lines = Vec::with_capacity(group.len());
                        for (pos, (idx, qty)) in group.iter().enumerate() {
                            let return_line = &lines[*idx];
                            let dline = DeliveryLine::new_reship(
                                DeliveryLineId::new(next_id()),
                                DeliveryLineData {
                                    delivery_id: delivery_id.clone(),
                                    line_no: (pos + 1) as u32,
                                    sales_order_line_id: return_line.sales_order_line_id.clone(),
                                    quantity: *qty,
                                    stock_reservation_id: None,
                                    purchase_line_sales_allocation_id: None,
                                },
                                DeliveryType::WarehouseShip,
                                SalesReturnLineId::new(return_line.base.id.clone()),
                            )?;
                            let sku_id = sku_by_sales_line
                                .get(return_line.sales_order_line_id.as_ref())
                                .cloned()
                                .ok_or_else(crate::errors::messages::reverse_flow::sku_line_missing)?;
                            post_warehouse_reship_line(
                                &db,
                                executor,
                                &WarehouseReshipLine {
                                    delivery_id: delivery_id.to_string(),
                                    delivery_line_id: dline.base.id.clone(),
                                    return_case_no: case.return_no.clone(),
                                    warehouse_id: warehouse_id.clone(),
                                    sku_id,
                                    quantity: *qty,
                                },
                                now,
                                actor.id(),
                            )
                            .await?;
                            if let Some((unit_cost, rate, supplier_id)) = resolve_sales_line_unit_cost(
                                &db,
                                &case.sales_order_id,
                                &return_line.sales_order_line_id,
                                executor,
                            )
                            .await?
                            {
                                record_return_or_reship_cost(
                                    &db,
                                    CostStage::Actual,
                                    supplier_id,
                                    &case.sales_order_id,
                                    Some(&return_line.sales_order_line_id),
                                    unit_cost,
                                    *qty,
                                    rate,
                                    now,
                                    "sales_return_reship",
                                    delivery_id.as_ref(),
                                    &dline.base.id,
                                    Some(format!("履约异常补发仓发出库成本（{}）", case.return_no)),
                                    executor,
                                )
                                .await?;
                            }
                            delivery_lines.push(dline);
                        }
                        delivery.mark_shipped(now)?;
                        let doc =
                            new_registered_document(&delivery.base.id, DocumentType::Delivery, delivery_no)?;
                        persist_registered_document(&db, &doc, executor).await?;
                        db.fulfillment()
                            .create_delivery_with_lines(&delivery, &delivery_lines, executor)
                            .await?;
                    }

                    // 2) 供应商直发补发（不扣自有库存，不改采购应付，保留原发货地址快照）
                    for (po_id, (addr_enc, addr_fp, group)) in direct_groups {
                        let delivery_id = DeliveryId::new(next_id());
                        let delivery_no = next_delivery_no(&db).await?;
                        let simple_group: Vec<(usize, Quantity)> =
                            group.iter().map(|(i, q, _)| (*i, *q)).collect();
                        let tracking_entries = build_reship_tracking_entries(&lines, &simple_group, &req);
                        let mut delivery = Delivery::new_reship(
                            delivery_id.clone(),
                            DeliveryData {
                                delivery_no: delivery_no.clone(),
                                delivery_type: DeliveryType::SupplierDirect,
                                sales_order_id: case.sales_order_id.clone(),
                                purchase_order_id: Some(po_id.into()),
                                warehouse_id: None,
                                tracking_entries,
                                address_snapshot_encrypted: addr_enc,
                                address_snapshot_fingerprint: addr_fp,
                            },
                            case_id_typed.clone(),
                        )?;
                        let mut delivery_lines = Vec::with_capacity(group.len());
                        for (pos, (idx, qty, alloc_id)) in group.iter().enumerate() {
                            let return_line = &lines[*idx];
                            let dline = DeliveryLine::new_reship(
                                DeliveryLineId::new(next_id()),
                                DeliveryLineData {
                                    delivery_id: delivery_id.clone(),
                                    line_no: (pos + 1) as u32,
                                    sales_order_line_id: return_line.sales_order_line_id.clone(),
                                    quantity: *qty,
                                    stock_reservation_id: None,
                                    purchase_line_sales_allocation_id: alloc_id.clone(),
                                },
                                DeliveryType::SupplierDirect,
                                SalesReturnLineId::new(return_line.base.id.clone()),
                            )?;
                            delivery_lines.push(dline);
                        }
                        delivery.mark_shipped(now)?;
                        let doc =
                            new_registered_document(&delivery.base.id, DocumentType::Delivery, delivery_no)?;
                        persist_registered_document(&db, &doc, executor).await?;
                        db.fulfillment()
                            .create_delivery_with_lines(&delivery, &delivery_lines, executor)
                            .await?;
                    }

                    // 3) 电子交付重做
                    for (idx, qty) in electronic_items {
                        let return_line = &lines[idx];
                        let source_id = return_line
                            .source_fulfillment_line_id
                            .as_deref()
                            .ok_or_else(crate::errors::messages::reverse_flow::source_record_missing)?;
                        let source = db
                            .electronic_deliveries()
                            .find_by_id(source_id, executor)
                            .await?
                            .ok_or_else(crate::errors::messages::reverse_flow::reship_sales_return_case_source_record_not_found)?;
                        let mut record = ElectronicDelivery::new(
                            ElectronicDeliveryId::new(next_id()),
                            ElectronicDeliveryData {
                                fulfillment_no: format!("ED-RS-{}", next_id()),
                                sales_order_line_id: return_line.sales_order_line_id.clone(),
                                purchase_order_id: source.purchase_order_id.clone(),
                                purchase_line_sales_allocation_id: source
                                    .purchase_line_sales_allocation_id
                                    .clone(),
                                recipient_snapshot: source.recipient_snapshot.clone(),
                                recipient_snapshot_fingerprint: source.recipient_snapshot_fingerprint.clone(),
                                quantity: qty,
                                result: FulfillmentResult::Success,
                                evidence_attachment_id: req
                                    .evidence_attachment_id
                                    .clone()
                                    .or(source.evidence_attachment_id.clone()),
                                fact_no: format!("RESHIP-{}", next_id()),
                                occurred_at: now,
                                recorded_at: now,
                                recorded_by: actor.id().to_string(),
                                source_type: SourceType::Erp,
                                source_reference: Some(case.base.id.clone()),
                                reason_code: Some("RESHIP".to_string()),
                                reason_text: req.note.clone(),
                            },
                        )?;
                        record.confirm()?;
                        db.electronic_deliveries().create(&record, executor).await?;
                    }

                    // 4) 线下服务重做
                    for (idx, qty) in service_items {
                        let return_line = &lines[idx];
                        let source_id = return_line
                            .source_fulfillment_line_id
                            .as_deref()
                            .ok_or_else(crate::errors::messages::reverse_flow::service_source_missing)?;
                        let source = db
                            .service_fulfillments()
                            .find_by_id(source_id, executor)
                            .await?
                            .ok_or_else(crate::errors::messages::reverse_flow::source_service_fulfillment_not_found)?;
                        let mut record = ServiceFulfillment::new(
                            ServiceFulfillmentId::new(next_id()),
                            ServiceFulfillmentData {
                                fulfillment_no: format!("SF-RS-{}", next_id()),
                                sales_order_line_id: return_line.sales_order_line_id.clone(),
                                purchase_order_id: source.purchase_order_id.clone(),
                                purchase_line_sales_allocation_id: source
                                    .purchase_line_sales_allocation_id
                                    .clone(),
                                recipient_snapshot: source.recipient_snapshot.clone(),
                                recipient_snapshot_fingerprint: source.recipient_snapshot_fingerprint.clone(),
                                quantity: qty,
                                result: FulfillmentResult::Success,
                                evidence_attachment_id: req
                                    .evidence_attachment_id
                                    .clone()
                                    .or(source.evidence_attachment_id.clone()),
                                service_location_encrypted: source.service_location_encrypted.clone(),
                                service_location_fingerprint: source.service_location_fingerprint.clone(),
                                service_started_at: source.service_started_at,
                                service_ended_at: source.service_ended_at,
                                completion_note: req.note.clone().or(source.completion_note.clone()),
                                fact_no: format!("RESHIP-{}", next_id()),
                                occurred_at: now,
                                recorded_at: now,
                                recorded_by: actor.id().to_string(),
                                source_type: SourceType::Erp,
                                source_reference: Some(case.base.id.clone()),
                                reason_code: Some("RESHIP".to_string()),
                                reason_text: req.note.clone(),
                            },
                        )?;
                        record.confirm()?;
                        db.service_fulfillments().create(&record, executor).await?;
                    }

                    // 持久化明细补发进度并等待客户重新验收。
                    for (idx, _) in &applied_indices {
                        db.sales_return_lines().update(&mut lines[*idx], executor).await?;
                    }
                    let all_inspected = lines.iter().all(SalesReturnLine::is_warehouse_inspected);
                    let all_fully_received = lines.iter().all(SalesReturnLine::is_warehouse_fully_received);
                    let all_reshipped = lines.iter().all(SalesReturnLine::is_fully_reshipped);
                    case.stable.status =
                        case.derive_next_status_with_receipt(all_inspected, all_fully_received, false);
                    case.stable.touch(actor.id());
                    db.sales_return_cases().update(&mut case, executor).await?;

                    if all_reshipped {
                        complete_sales_return_tasks(
                            &db,
                            WorkItemType::SalesReturnReshipExecution,
                            &case.base.id,
                            actor.id(),
                            executor,
                        )
                        .await?;
                    }

                    // 6) 唤醒销售客户验收待办（客户需对补发批次正向签收）
                    sync_sales_order_acceptance_after_return_change(
                        &db,
                        &rbac,
                        &case.sales_order_id,
                        actor.id(),
                        true,
                        executor,
                    )
                    .await?;

                    let audit = actor.clone().resource_log(
                        "sales_return_case.reship",
                        "sales_return_case",
                        case.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    ReturnsCommandReceiptService::new(db.clone())
                        .save_resource(&command, case.base.id.clone(), audit.base.id.clone(), executor)
                        .await?;

                    let mut view = ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?;
                    view.can_view_sales_order = sales_order_authorized;
                    enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor).await?;
                    Ok(view)
                })
            })
            .await
    }

    /// 仓储对「退公司仓」销售退货处理单执行收货质检（支持分包裹累计收货）；
    /// 合格可重入库数量入可用库存并写成本冲减，不合格品入残次/隔离区库存桶供后续采购退货出库优先扣减。
    pub async fn warehouse_inspect_sales_return_case(
        &self,
        id: &str,
        req: WarehouseInspectSalesReturnRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::SALES_RETURN_SALES_RETURN_CASE_INSPECT,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;
                    rbac.identity
                        .require(
                            &actor,
                            &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES,
                            AccessTarget::record(req.warehouse_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    let command = build_warehouse_inspect_command_receipt(&case_id, &req, &actor)?;
                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::return_handle_failed)?;

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let mut lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;

                    // 同时核验来源发货仓库的数据范围，防止无权仓库操作他仓退货单。
                    let mut checked_source_warehouses: HashSet<String> =
                        HashSet::from([req.warehouse_id.to_string()]);
                    for input in &req.lines {
                        if let Some(line) =
                            lines.iter().find(|l| l.base.id == input.sales_return_line_id.as_ref())
                            && let Some(delivery_id) = line.source_delivery_id.as_deref()
                            && let Some(delivery) = db.deliveries().find_by_id(delivery_id, executor).await?
                            && let Some(src_wh) = delivery.warehouse_id
                            && checked_source_warehouses.insert(src_wh.to_string())
                        {
                            rbac.identity
                                .require(
                                    &actor,
                                    &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES,
                                    AccessTarget::record(src_wh.as_ref())?,
                                    executor,
                                )
                                .await?;
                        }
                    }

                    let sales_order_authorized =
                        has_sales_order_detail_access(&rbac, &actor, case.sales_order_id.as_ref(), executor)
                            .await?;

                    if let Some(cmd) = command.as_ref()
                        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                    {
                        let mut view = ReturnsService::new(db.clone())
                            .load_sales_return_case_view(&committed_id, executor)
                            .await?;
                        view.can_view_sales_order = sales_order_authorized;
                        enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor)
                            .await?;
                        return Ok(view);
                    }

                    ensure_warehouse_inspect_preconditions(&case, req.expected_version)?;

                    let sku_by_sales_line = load_sales_line_skus(&db, &case.sales_order_id, executor).await?;
                    let now = Instant::now();
                    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");

                    let applied_lines = apply_warehouse_inspect_inputs(&mut lines, &req)?;
                    if applied_lines.iter().any(|line| line.restockable_quantity > zero) {
                        guard_sales_order(&db, &case.sales_order_id, actor.id(), executor).await?;
                    }
                    for applied in &applied_lines {
                        let line = &lines[applied.index];
                        if applied.received_quantity > zero
                            && (applied.restockable_quantity > zero || applied.parcel_unqualified > zero)
                        {
                            let sku_id = sku_by_sales_line
                                .get(line.sales_order_line_id.as_ref())
                                .cloned()
                                .ok_or_else(
                                crate::errors::messages::reverse_flow::sku_line_product_missing_unavailable,
                            )?;
                            post_sales_return_in_line(
                                &db,
                                executor,
                                &SalesReturnInLine {
                                    sales_return_case_id: case.base.id.clone(),
                                    sales_return_line_id: line.base.id.clone(),
                                    warehouse_id: req.warehouse_id.clone(),
                                    sku_id,
                                    quantity: applied.restockable_quantity,
                                    unqualified_quantity: applied.parcel_unqualified,
                                    inspection_batch_seq: Some(applied.batch_seq),
                                },
                                now,
                                actor.id(),
                            )
                            .await?;
                            if applied.restockable_quantity > zero {
                                record_warehouse_return_cost(
                                    &db,
                                    &case,
                                    line,
                                    applied.restockable_quantity,
                                    applied.batch_seq,
                                    now,
                                    executor,
                                )
                                .await?;
                            }
                        }

                        if applied.mutated {
                            db.sales_return_lines().update(&mut lines[applied.index], executor).await?;
                        }
                    }
                    let all_inspected = lines.iter().all(SalesReturnLine::is_warehouse_inspected);
                    let all_fully_received = lines.iter().all(SalesReturnLine::is_warehouse_fully_received);
                    let modern_refund = case.resolution_mode == ResolutionMode::ReturnRefund
                        && (case.approval_subject_version > 0 || case.credit_amount.is_some());
                    let waiting_more_parcels = req.expect_more_parcels && !all_fully_received;
                    let needs_procurement = if case.resolution_mode == ResolutionMode::ReturnRefund
                        && !waiting_more_parcels
                        && (all_fully_received || (!modern_refund && all_inspected))
                    {
                        !purchase_return_arrange_targets(&db, &case, &lines, executor).await?.is_empty()
                    } else {
                        true
                    };
                    let (next_status, close_inspection_task, post_credit) = derive_warehouse_inspect_outcome(
                        &case,
                        all_inspected,
                        all_fully_received,
                        modern_refund,
                        req.expect_more_parcels,
                        needs_procurement,
                    );

                    case.record_inspection_note(req.note.as_deref())?;
                    case.stable.status = next_status;
                    case.stable.touch(actor.id());
                    if post_credit {
                        let amount = case
                            .credit_amount
                            .ok_or_else(crate::errors::messages::reverse_flow::approval_amount_missing)?;
                        post_sales_credit(&db, &mut case, amount, &actor, executor).await?;
                    }
                    db.sales_return_cases().update(&mut case, executor).await?;

                    if close_inspection_task {
                        complete_sales_return_tasks(
                            &db,
                            WorkItemType::SalesReturnWarehouseInspection,
                            &case.base.id,
                            actor.id(),
                            executor,
                        )
                        .await?;
                    }
                    if case.stable.status() == SalesReturnCaseStatus::PendingProcurement {
                        assign_purchase_return_arrange_tasks(&db, &case, &lines, executor).await?;
                    }
                    if !modern_refund
                        && !waiting_more_parcels
                        && case.resolution_mode == ResolutionMode::ReturnRefund
                        && all_inspected
                        && let Some(order) =
                            db.sales_orders().find_by_id(case.sales_order_id.as_ref(), executor).await?
                    {
                        assign_sales_return_finance_tasks(&db, &rbac, &order, &case, executor).await?;
                    }

                    let audit = actor.clone().resource_log_with_message(
                        "sales_return_case.warehouse_inspect",
                        "sales_return_case",
                        case.base.id.clone(),
                        req.note.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, case.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    if post_credit {
                        sync_posted_sales_credit(&db, &rbac, &case, &actor, executor).await?;
                    } else if case.resolution_mode == ResolutionMode::Reship && all_fully_received {
                        sync_reship_return_completion(&db, &case.sales_order_id, &actor, executor).await?;
                    }
                    let mut view = ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?;
                    view.can_view_sales_order = sales_order_authorized;
                    enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor).await?;
                    Ok(view)
                })
            })
            .await
    }

    /// 确认销售异常/退货处理单结案（检查必经仓储验收、补发进度、关联采购退货及财务/变更闭环）。
    pub async fn complete_sales_return_case(
        &self,
        id: &str,
        req: CompleteSalesReturnCaseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::SALES_RETURN_SALES_RETURN_CASE_COMPLETE,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let command = build_complete_case_command_receipt(&case_id, &req, &actor)?;
                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::return_handle_failed)?;
                    rbac.identity
                        .require(
                            &actor,
                            &sales_order::DETAIL,
                            AccessTarget::record(case.sales_order_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    if let Some(cmd) = command.as_ref()
                        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                    {
                        let mut view = ReturnsService::new(db.clone())
                            .load_sales_return_case_view(&committed_id, executor)
                            .await?;
                        view.can_view_sales_order = true;
                        enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor)
                            .await?;
                        return Ok(view);
                    }

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;
                    let linked_purchase_returns = db
                        .purchase_return_orders()
                        .find_by_sales_return_case(&case_id_typed, executor)
                        .await?;

                    ensure_completable(&case, req.expected_version, &lines, &linked_purchase_returns)?;
                    ensure_return_refund_closure(&db, &case, &lines, &linked_purchase_returns, executor)
                        .await?;
                    if case.resolution_mode == ResolutionMode::Reship
                        && !reship_accepted(&db, &case, &lines, executor).await?
                    {
                        return Err(crate::errors::messages::reverse_flow::customer_acceptance_incomplete());
                    }
                    guard_sales_order(&db, &case.sales_order_id, actor.id(), executor).await?;
                    case.mark_completed_with_note(actor.id(), req.note.as_deref())?;
                    db.sales_return_cases().update(&mut case, executor).await?;
                    complete_all_open_sales_return_tasks(&db, &case.base.id, actor.id(), executor).await?;
                    refresh_sales_money_progress(&db, &case.sales_order_id, &actor, executor).await?;

                    let audit = actor.clone().resource_log_with_message(
                        "sales_return_case.complete",
                        "sales_return_case",
                        case.base.id.clone(),
                        req.note.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, case.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    let mut view = ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?;
                    view.can_view_sales_order = true;
                    enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor).await?;
                    Ok(view)
                })
            })
            .await
    }

    /// 作废尚未发生仓储验收、补发或关联采购退货的处理单，关闭关联待办并恢复原履约批次的可验收数量与验收待办。
    pub async fn void_sales_return_case(
        &self,
        id: &str,
        req: VoidSalesReturnCaseRequest,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseView> {
        req.validate()?;
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let case_id = id.to_string();
        let actor = actor.clone();
        let client = db.client().clone();
        client
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &returns::SALES_RETURN_SALES_RETURN_CASE_VOID,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let command = build_void_case_command_receipt(&case_id, &req, &actor)?;
                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::return_handle_failed)?;
                    rbac.identity
                        .require(
                            &actor,
                            &sales_order::DETAIL,
                            AccessTarget::record(case.sales_order_id.as_ref())?,
                            executor,
                        )
                        .await?;

                    if let Some(cmd) = command.as_ref()
                        && let Some(committed_id) = ReturnsCommandReceiptService::new(db.clone())
                            .committed_resource_id(cmd, executor)
                            .await?
                    {
                        let mut view = ReturnsService::new(db.clone())
                            .load_sales_return_case_view(&committed_id, executor)
                            .await?;
                        view.can_view_sales_order = true;
                        enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor)
                            .await?;
                        return Ok(view);
                    }

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;
                    let linked_purchase_returns = db
                        .purchase_return_orders()
                        .find_by_sales_return_case(&case_id_typed, executor)
                        .await?;

                    ensure_voidable(&case, req.expected_version, &lines, &linked_purchase_returns)?;
                    let approval_released_quantity = !matches!(
                        case.stable.status(),
                        SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::Rejected
                    );
                    guard_sales_order(&db, &case.sales_order_id, actor.id(), executor).await?;
                    case.mark_voided_with_reason(actor.id(), Some(&req.reason))?;
                    db.sales_return_cases().update(&mut case, executor).await?;
                    super::sales_return_direct::close_voided_task(&db, &case, &actor, executor).await?;
                    close_voided_sales_return_tasks(&db, &case.base.id, &actor, executor).await?;

                    if approval_released_quantity {
                        sync_sales_order_acceptance_after_return_change(
                            &db,
                            &rbac,
                            &case.sales_order_id,
                            actor.id(),
                            true,
                            executor,
                        )
                        .await?;
                    }
                    refresh_sales_money_progress(&db, &case.sales_order_id, &actor, executor).await?;

                    let audit = actor.clone().resource_log_with_message(
                        "sales_return_case.void",
                        "sales_return_case",
                        case.base.id.clone(),
                        Some(req.reason.clone()),
                    )?;
                    persist_log(&db, &audit, executor).await?;
                    if let Some(cmd) = command.as_ref() {
                        ReturnsCommandReceiptService::new(db.clone())
                            .save_resource(cmd, case.base.id.clone(), audit.base.id.clone(), executor)
                            .await?;
                    }

                    let mut view = ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?;
                    view.can_view_sales_order = true;
                    enrich_sales_return_case_views(&db, std::slice::from_mut(&mut view), executor).await?;
                    Ok(view)
                })
            })
            .await
    }
}

/// 异常/退货创建、补发或作废后同步销售单履约进度，并按剩余可验收事实收敛或唤醒客户验收待办。
pub(super) async fn sync_sales_order_acceptance_after_return_change(
    db: &Database,
    rbac: &ReverseFlowPorts,
    sales_order_id: &SalesOrderId,
    actor_id: &str,
    wake_if_eligible: bool,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(progress) = load_customer_acceptance_progress(db, executor, sales_order_id).await? else {
        return Ok(());
    };
    let fulfillment = match progress.progress {
        AcceptanceFulfillmentProgress::NotStarted => FulfillmentProgress::NotStarted,
        AcceptanceFulfillmentProgress::PartiallyFulfilled => FulfillmentProgress::PartiallyFulfilled,
        AcceptanceFulfillmentProgress::Completed => FulfillmentProgress::Completed,
    };
    update_sales_order_money_progress(
        db,
        &SalesMoneyProgressReader::new(db.clone()),
        executor,
        sales_order_id,
        actor_id.to_string(),
        Some(fulfillment),
    )
    .await?;

    let active: Vec<WorkItem> = db
        .work_items()
        .list_active_by_object(ACCEPTANCE_OBJECT_TYPE, sales_order_id.as_ref(), executor)
        .await?
        .into_iter()
        .filter(|item| item.work_item_type == WorkItemType::CustomerAcceptanceRegistration)
        .collect();

    if !progress.has_remaining_eligible {
        for mut task in active {
            task.complete_by_domain_command(actor_id, Instant::now())?;
            db.work_items().update(&mut task, executor).await?;
        }
        return Ok(());
    }

    if wake_if_eligible && active.is_empty() {
        let Some(order) = db.sales_orders().find_by_id(sales_order_id.as_ref(), executor).await? else {
            return Ok(());
        };
        if order.business_type != BusinessType::GoodsService {
            return Ok(());
        }
        ensure_acceptance_owner_eligible(rbac, &order.sales_owner_user_id, executor).await?;
        let task = WorkItem::new_with_responsibility_key(
            WorkItemId::new(next_id()),
            WorkItemData {
                work_item_type: WorkItemType::CustomerAcceptanceRegistration,
                business_object_type: ACCEPTANCE_OBJECT_TYPE.to_string(),
                business_object_id: order.base.id.clone(),
                subject_version: order.base.version.to_string(),
                owner_role: ACCEPTANCE_OWNER_ROLE.to_string(),
                owner_organization_id: order.settlement_party_id.to_string(),
                owner_user_id: order.sales_owner_user_id.clone(),
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: Some("CUSTOMER_ACCEPTANCE_REQUIRED".to_string()),
                impact_summary: Some("不登记则销售明细不能完成履约".to_string()),
            },
            format!("sales_order:{}:customer_acceptance", order.base.id),
        )?
        .with_link("sales_order", order.base.id.clone())?;
        db.work_items().create(&task, executor).await?;
    }
    Ok(())
}

async fn ensure_acceptance_owner_eligible(
    rbac: &ReverseFlowPorts,
    owner_user_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let owner_actor = AuditActor::new(owner_user_id.into(), owner_user_id.into(), AccountKind::Admin);
    let candidate = ObjectFacts {
        resource: "work_item".into(),
        subject_type: FactValue::Known(WorkItemType::CustomerAcceptanceRegistration.as_str().into()),
        subject_source_resource: FactValue::Known(ACCEPTANCE_OBJECT_TYPE.into()),
        ..Default::default()
    };
    match rbac
        .identity
        .require(
            &owner_actor,
            &internal::WORK_ITEM_EXECUTION_QUALIFICATION,
            AccessTarget::Candidate(candidate),
            executor,
        )
        .await
    {
        Ok(()) => Ok(()),
        Err(IdentityError::Forbidden(_)) => {
            Err(crate::errors::messages::reverse_flow::customer_acceptance_permission_invalid_missing())
        },
        Err(error) => Err(error.into()),
    }
}

fn build_reship_command_receipt(
    case_id: &str,
    req: &ReshipSalesReturnCaseRequest,
    actor: &AuditActor,
) -> Result<CommandReceipt> {
    let mut parts = vec![
        req.expected_version.to_string(),
        req.warehouse_id.as_ref().map(ToString::to_string).unwrap_or_default(),
        req.carrier.clone().unwrap_or_default(),
        req.tracking_no.clone().unwrap_or_default(),
        req.note.clone().unwrap_or_default(),
        req.evidence_attachment_id.as_ref().map(ToString::to_string).unwrap_or_default(),
    ];
    for line in &req.lines {
        parts.push(format!("{}:{}", line.sales_return_line_id, line.quantity));
    }
    CommandReceipt::from_resource_parts(
        "src-reship-",
        actor.id(),
        "sales_return_case.reship",
        "sales_return_case",
        case_id,
        &req.idempotency_key,
        parts,
    )
    .map_err(Error::from)
}

pub(super) async fn has_sales_order_detail_access(
    rbac: &ReverseFlowPorts,
    actor: &AuditActor,
    sales_order_id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    if !rbac.identity.has_permission(actor, &sales_order::DETAIL, executor).await? {
        return Ok(false);
    }
    match rbac
        .identity
        .require(actor, &sales_order::DETAIL, AccessTarget::record(sales_order_id)?, executor)
        .await
    {
        Ok(()) => Ok(true),
        Err(IdentityError::Forbidden(_)) => Ok(false),
        Err(err) => Err(err.into()),
    }
}

// 按本次补发/重做各明细的来源履约类型执行记录级范围校验：
// - 仓发补发：要求目标出库仓库数据范围（允许纯仓储账号及双岗位账号）；
// - 供应商直发/电子交付/服务重做：满足来源销售单 `sales_order:detail` 或来源采购单 `purchase_order:detail` 任一即可（支持采购负责人直接操作本人采购单的补发）。
#[allow(clippy::too_many_arguments)]
async fn authorize_reship_targets(
    db: &Database,
    rbac: &ReverseFlowPorts,
    actor: &AuditActor,
    sales_order_authorized: bool,
    lines: &[SalesReturnLine],
    target_indices: &[usize],
    req: &ReshipSalesReturnCaseRequest,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut checked_warehouses: HashSet<String> = HashSet::new();
    let mut checked_pos: HashSet<String> = HashSet::new();
    for &idx in target_indices {
        let line = &lines[idx];
        match parse_fact_type(line.source_fulfillment_fact_type.as_deref())? {
            FulfillmentFactType::Delivery => {
                let source_delivery = match line.source_delivery_id.as_deref() {
                    Some(delivery_id) => db.deliveries().find_by_id(delivery_id, executor).await?,
                    None => None,
                };
                match source_delivery.as_ref().map(|d| d.delivery_type) {
                    Some(DeliveryType::SupplierDirect) => {
                        if !sales_order_authorized {
                            let po_id = source_delivery
                                .as_ref()
                                .and_then(|d| d.purchase_order_id.as_ref())
                                .map(ToString::to_string)
                                .ok_or_else(
                                    crate::errors::messages::reverse_flow::supplier_procurement_missing,
                                )?;
                            if checked_pos.insert(po_id.clone()) {
                                rbac.identity
                                    .require(
                                        actor,
                                        &purchase_order::DETAIL,
                                        AccessTarget::record(&po_id)?,
                                        executor,
                                    )
                                    .await?;
                            }
                        }
                    },
                    _ => {
                        let warehouse_id = req
                            .warehouse_id
                            .clone()
                            .or_else(|| source_delivery.as_ref().and_then(|d| d.warehouse_id.clone()))
                            .ok_or_else(crate::errors::messages::reverse_flow::warehouse_required)?;
                        if checked_warehouses.insert(warehouse_id.to_string()) {
                            rbac.identity
                                .require(
                                    actor,
                                    &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES,
                                    AccessTarget::record(warehouse_id.as_ref())?,
                                    executor,
                                )
                                .await?;
                        }
                    },
                }
            },
            FulfillmentFactType::ElectronicDelivery => {
                if !sales_order_authorized {
                    let source_id = line
                        .source_fulfillment_line_id
                        .as_deref()
                        .ok_or_else(crate::errors::messages::reverse_flow::source_record_missing)?;
                    let source = db
                        .electronic_deliveries()
                        .find_by_id(source_id, executor)
                        .await?
                        .ok_or_else(crate::errors::messages::reverse_flow::reship_sales_return_case_source_record_not_found)?;
                    let po_id = source.purchase_order_id.to_string();
                    if checked_pos.insert(po_id.clone()) {
                        rbac.identity
                            .require(actor, &purchase_order::DETAIL, AccessTarget::record(&po_id)?, executor)
                            .await?;
                    }
                }
            },
            FulfillmentFactType::ServiceFulfillment => {
                if !sales_order_authorized {
                    let source_id = line
                        .source_fulfillment_line_id
                        .as_deref()
                        .ok_or_else(crate::errors::messages::reverse_flow::service_source_missing)?;
                    let source =
                        db.service_fulfillments().find_by_id(source_id, executor).await?.ok_or_else(
                            crate::errors::messages::reverse_flow::source_service_fulfillment_not_found,
                        )?;
                    let po_id = source.purchase_order_id.to_string();
                    if checked_pos.insert(po_id.clone()) {
                        rbac.identity
                            .require(actor, &purchase_order::DETAIL, AccessTarget::record(&po_id)?, executor)
                            .await?;
                    }
                }
            },
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedWarehouseInspectLine {
    index: usize,
    received_quantity: Quantity,
    restockable_quantity: Quantity,
    parcel_unqualified: Quantity,
    batch_seq: u32,
    mutated: bool,
}

fn apply_warehouse_inspect_inputs(
    lines: &mut [SalesReturnLine],
    req: &WarehouseInspectSalesReturnRequest,
) -> Result<Vec<AppliedWarehouseInspectLine>> {
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let mut seen: HashSet<&str> = HashSet::new();
    let mut applied: Vec<AppliedWarehouseInspectLine> = Vec::with_capacity(req.lines.len());
    let mut all_previously_inspected = !req.lines.is_empty();
    let mut any_positive_received = false;

    for input in &req.lines {
        if !seen.insert(input.sales_return_line_id.as_ref()) {
            return Err(crate::errors::messages::reverse_flow::acceptance_line_disallowed());
        }
        let idx = lines
            .iter()
            .position(|line| line.base.id == input.sales_return_line_id.as_ref())
            .ok_or_else(crate::errors::messages::reverse_flow::return_line_not_found)?;
        let was_inspected = lines[idx].is_warehouse_inspected();
        if !was_inspected {
            all_previously_inspected = false;
        }
        let is_zero_delta = input.received_quantity == zero;
        if !is_zero_delta {
            any_positive_received = true;
        }
        let (parcel_unqualified, batch_seq) = lines[idx].record_warehouse_inspection(
            req.warehouse_id.clone(),
            input.received_quantity,
            input.quality_result,
            input.restockable_quantity,
        )?;
        applied.push(AppliedWarehouseInspectLine {
            index: idx,
            received_quantity: input.received_quantity,
            restockable_quantity: input.restockable_quantity,
            parcel_unqualified,
            batch_seq,
            mutated: !(was_inspected && is_zero_delta),
        });
    }

    let all_inspected = lines.iter().all(SalesReturnLine::is_warehouse_inspected);
    if all_previously_inspected && !any_positive_received && (req.expect_more_parcels || !all_inspected) {
        return Err(crate::errors::messages::reverse_flow::line_quantity_invalid());
    }
    Ok(applied)
}

fn derive_warehouse_inspect_outcome(
    case: &SalesReturnCase,
    all_inspected: bool,
    all_fully_received: bool,
    modern_refund: bool,
    expect_more_parcels: bool,
    needs_procurement: bool,
) -> (SalesReturnCaseStatus, bool, bool) {
    if expect_more_parcels && !all_fully_received {
        return (SalesReturnCaseStatus::PendingWarehouseAcceptance, false, false);
    }
    let next_status = match (modern_refund, all_inspected, all_fully_received) {
        (true, true, false) => SalesReturnCaseStatus::Processing,
        _ => case.derive_next_status_for_return(all_inspected, all_fully_received, false, needs_procurement),
    };
    let close_inspection_task = (modern_refund && all_inspected) || all_fully_received;
    let post_credit = modern_refund && all_fully_received;
    (next_status, close_inspection_task, post_credit)
}

fn build_warehouse_inspect_command_receipt(
    case_id: &str,
    req: &WarehouseInspectSalesReturnRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut parts = vec![
        req.expected_version.to_string(),
        req.warehouse_id.to_string(),
        req.note.clone().unwrap_or_default(),
        req.expect_more_parcels.to_string(),
    ];
    for line in &req.lines {
        parts.push(format!(
            "{}:{}:{}:{}",
            line.sales_return_line_id,
            line.received_quantity,
            line.quality_result.as_str(),
            line.restockable_quantity
        ));
    }
    CommandReceipt::from_resource_parts(
        "src-inspect-",
        actor.id(),
        "sales_return_case.warehouse_inspect",
        "sales_return_case",
        case_id,
        key,
        parts,
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_complete_case_command_receipt(
    case_id: &str,
    req: &CompleteSalesReturnCaseRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    CommandReceipt::from_resource_parts(
        "src-complete-",
        actor.id(),
        "sales_return_case.complete",
        "sales_return_case",
        case_id,
        key,
        vec![req.expected_version.to_string(), req.note.clone().unwrap_or_default()],
    )
    .map(Some)
    .map_err(Error::from)
}

fn build_void_case_command_receipt(
    case_id: &str,
    req: &VoidSalesReturnCaseRequest,
    actor: &AuditActor,
) -> Result<Option<CommandReceipt>> {
    let Some(key) = req.idempotency_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    CommandReceipt::from_resource_parts(
        "src-void-",
        actor.id(),
        "sales_return_case.void",
        "sales_return_case",
        case_id,
        key,
        vec![req.expected_version.to_string(), req.reason.clone()],
    )
    .map(Some)
    .map_err(Error::from)
}

fn direct_return_purchase_side_settled(
    case: &SalesReturnCase,
    linked_purchase_returns: &[erp_returns::entity::returns::PurchaseReturnOrder],
) -> bool {
    case.stable.status() == SalesReturnCaseStatus::PendingFinance
        && linked_purchase_returns.iter().any(|pr| {
            pr.return_mode == ReturnMode::DirectToSupplier
                && pr.stable.status() == PurchaseReturnStatus::Completed
        })
        && linked_purchase_returns.iter().all(|pr| {
            matches!(pr.stable.status(), PurchaseReturnStatus::Completed | PurchaseReturnStatus::Voided)
        })
}

async fn ensure_return_refund_closure(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    linked_purchase_returns: &[erp_returns::entity::returns::PurchaseReturnOrder],
    executor: &mut dyn Executor,
) -> Result<()> {
    if case.resolution_mode != ResolutionMode::ReturnRefund {
        return Ok(());
    }
    // 直退供应商分支在关联采购退货单尚未随采购改单完成结案前禁止手动结案。
    if case.return_route == ReturnRoute::DirectToSupplier
        && !direct_return_purchase_side_settled(case, linked_purchase_returns)
    {
        return Err(crate::errors::messages::reverse_flow::handle_supplier_blocked());
    }

    // 任意「退货/减量」路线若关联采购单仍存在未完结的采购依据更新，禁止绕过采购变更直接结案。
    let pos = db.purchase_orders().find_covering_by_sales_order(&case.sales_order_id, executor).await?;
    for po in pos {
        if find_open_for_purchase(db, &po.base.id, executor).await?.is_some() {
            return Err(crate::errors::messages::reverse_flow::purchase_order_procurement_incomplete());
        }
    }

    // 退货/减量单必须由客户侧真实足额结算覆盖（涉案销售行生效变更减量/减额，或已过账关联客户退款足额覆盖退货金额）。
    let coverage = evaluate_customer_settlement_coverage(db, case, lines, executor).await?;
    if !coverage.is_covered() {
        return Err(crate::errors::messages::reverse_flow::refund_record_blocked());
    }
    Ok(())
}

async fn load_sales_line_skus(
    db: &Database,
    sales_order_id: &SalesOrderId,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, SkuId>> {
    let order = db
        .sales_orders()
        .find_by_id(sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::confirm_sales_order_not_found)?;
    let revision_id = order
        .stable
        .current_revision_id
        .clone()
        .ok_or_else(crate::errors::messages::reverse_flow::sales_order_effective_revision_missing)?;
    let revision_lines =
        db.sales_order_revision_lines().list_lines_by_revision(&revision_id.into(), executor).await?;
    let rev_ids: Vec<erp_core::ids::SalesOrderRevisionLineId> =
        revision_lines.iter().map(|line| line.base.id.clone().into()).collect();
    let goods_lines =
        db.sales_order_goods_service_line_revisions().list_by_revision_line_ids(&rev_ids, executor).await?;
    let sku_by_rev_line: HashMap<String, SkuId> =
        goods_lines.into_iter().map(|g| (g.revision_line_id.to_string(), g.sku_id)).collect();
    let mut map = HashMap::with_capacity(revision_lines.len());
    for rl in revision_lines {
        if let Some(sku) = sku_by_rev_line.get(&rl.base.id) {
            map.insert(rl.sales_order_line_id.to_string(), sku.clone());
        }
    }
    Ok(map)
}

fn build_reship_tracking_entries(
    lines: &[SalesReturnLine],
    group: &[(usize, Quantity)],
    req: &ReshipSalesReturnCaseRequest,
) -> Vec<DeliveryTrackingEntry> {
    let Some(tracking_no) = req.tracking_no.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let carrier = req.carrier.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(ToOwned::to_owned);
    let mut seen: HashSet<String> = HashSet::new();
    let mut entries = Vec::new();
    for (idx, _) in group {
        let so_line_id = lines[*idx].sales_order_line_id.clone();
        if seen.insert(so_line_id.to_string()) {
            entries.push(DeliveryTrackingEntry {
                sales_order_line_id: so_line_id,
                tracking_no: tracking_no.to_string(),
                carrier: carrier.clone(),
            });
        }
    }
    entries
}

fn ensure_reship_preconditions(case: &SalesReturnCase, expected_version: u64) -> Result<()> {
    case.ensure_mutable_version(expected_version).map_err(|err| Error::ConflictError(err.to_string()))?;
    if matches!(
        case.stable.status(),
        SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::InApproval | SalesReturnCaseStatus::Rejected
    ) {
        return Err(
            crate::errors::messages::reverse_flow::ensure_reship_preconditions_handle_approval_disallowed(),
        );
    }
    if case.resolution_mode != ResolutionMode::Reship {
        return Err(
            crate::errors::messages::reverse_flow::ensure_reship_preconditions_requires_eligible_state(),
        );
    }
    Ok(())
}

fn ensure_warehouse_inspect_preconditions(case: &SalesReturnCase, expected_version: u64) -> Result<()> {
    case.ensure_mutable_version(expected_version).map_err(|err| Error::ConflictError(err.to_string()))?;
    if matches!(
        case.stable.status(),
        SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::InApproval | SalesReturnCaseStatus::Rejected
    ) {
        return Err(crate::errors::messages::reverse_flow::handle_approval_disallowed());
    }
    if case.return_route != ReturnRoute::CompanyWarehouse {
        return Err(crate::errors::messages::reverse_flow::return_handle_invalid());
    }
    if case.credit_posted_at.is_some() || case.keep_in_warehouse_confirmed_at.is_some() {
        return Err(crate::errors::messages::reverse_flow::acceptance_disallowed());
    }
    Ok(())
}

fn resolve_reship_target_indices(
    lines: &[SalesReturnLine],
    req: &ReshipSalesReturnCaseRequest,
) -> Result<Vec<usize>> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut indices = Vec::with_capacity(req.lines.len());
    for input in &req.lines {
        if !seen.insert(input.sales_return_line_id.as_ref()) {
            return Err(crate::errors::messages::reverse_flow::submission_line_disallowed());
        }
        let idx = lines
            .iter()
            .position(|line| line.base.id == input.sales_return_line_id.as_ref())
            .ok_or_else(crate::errors::messages::reverse_flow::line_failed_not_found)?;
        indices.push(idx);
    }
    Ok(indices)
}

fn apply_reship_inputs(
    lines: &mut [SalesReturnLine],
    req: &ReshipSalesReturnCaseRequest,
) -> Result<Vec<(usize, Quantity)>> {
    let indices = resolve_reship_target_indices(lines, req)?;
    let mut applied = Vec::with_capacity(indices.len());
    for (idx, input) in indices.into_iter().zip(&req.lines) {
        lines[idx].record_reship(input.quantity)?;
        applied.push((idx, input.quantity));
    }
    Ok(applied)
}

fn ensure_completable(
    case: &SalesReturnCase,
    expected_version: u64,
    lines: &[SalesReturnLine],
    linked_purchase_returns: &[erp_returns::entity::returns::PurchaseReturnOrder],
) -> Result<()> {
    case.ensure_mutable_version(expected_version).map_err(|err| Error::ConflictError(err.to_string()))?;
    if matches!(
        case.stable.status(),
        SalesReturnCaseStatus::Draft | SalesReturnCaseStatus::InApproval | SalesReturnCaseStatus::Rejected
    ) {
        return Err(crate::errors::messages::reverse_flow::ensure_completable_handle_approval_disallowed());
    }
    if case.resolution_mode == ResolutionMode::ReturnRefund
        && (case.credit_posted_at.is_some() || case.stable.status() == SalesReturnCaseStatus::Processing)
    {
        return Err(crate::errors::messages::reverse_flow::return_handle_blocked());
    }
    if case.return_route == ReturnRoute::DirectToSupplier
        && !direct_return_purchase_side_settled(case, linked_purchase_returns)
    {
        return Err(crate::errors::messages::reverse_flow::handle_supplier_blocked());
    }
    if case.return_route == ReturnRoute::CompanyWarehouse
        && !lines.iter().all(SalesReturnLine::is_warehouse_inspected)
    {
        return Err(crate::errors::messages::reverse_flow::return_line_incomplete());
    }
    if case.resolution_mode == ResolutionMode::Reship
        && !lines.iter().all(SalesReturnLine::is_fully_reshipped)
    {
        return Err(crate::errors::messages::reverse_flow::line_failed());
    }
    let has_incomplete_warehouse_po_return = linked_purchase_returns.iter().any(|po_return| {
        po_return.return_mode == ReturnMode::CompanyWarehouseToSupplier
            && matches!(
                po_return.stable.status(),
                PurchaseReturnStatus::Draft
                    | PurchaseReturnStatus::PendingExecution
                    | PurchaseReturnStatus::Returned
            )
    });
    if has_incomplete_warehouse_po_return {
        return Err(crate::errors::messages::reverse_flow::purchase_return_procurement_incomplete());
    }
    if linked_purchase_returns.iter().any(|po_return| {
        !matches!(po_return.stable.status(), PurchaseReturnStatus::Completed | PurchaseReturnStatus::Voided)
    }) {
        return Err(crate::errors::messages::reverse_flow::purchase_return_incomplete());
    }
    Ok(())
}

fn ensure_voidable(
    case: &SalesReturnCase,
    expected_version: u64,
    lines: &[SalesReturnLine],
    linked_purchase_returns: &[erp_returns::entity::returns::PurchaseReturnOrder],
) -> Result<()> {
    case.ensure_mutable_version(expected_version).map_err(|err| Error::ConflictError(err.to_string()))?;
    if case.credit_posted_at.is_some() || case.keep_in_warehouse_confirmed_at.is_some() {
        return Err(crate::errors::messages::reverse_flow::void_disallowed());
    }
    if case.stable.status() == SalesReturnCaseStatus::InApproval {
        return Err(crate::errors::messages::reverse_flow::approval_handle_blocked());
    }
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    if linked_purchase_returns.iter().any(|po_return| {
        !matches!(po_return.stable.status(), PurchaseReturnStatus::Voided | PurchaseReturnStatus::Rejected)
    }) {
        return Err(crate::errors::messages::reverse_flow::purchase_return_void_disallowed());
    }
    if case.return_route == ReturnRoute::DirectToSupplier
        && (case.stable.status() == SalesReturnCaseStatus::PendingFinance
            || lines.iter().any(|line| line.received_quantity.is_some()))
    {
        return Err(crate::errors::messages::reverse_flow::supplier_receiving_disallowed());
    }
    if lines.iter().any(|line| line.received_quantity.is_some()) {
        return Err(crate::errors::messages::reverse_flow::line_return_disallowed());
    }
    if lines.iter().any(|line| line.reshipped_quantity > zero) {
        return Err(crate::errors::messages::reverse_flow::line_void_disallowed());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{
        PurchaseOrderId, PurchaseReturnOrderId, SalesOrderId, SalesOrderLineId, SalesReturnCaseId,
        SalesReturnLineId, WarehouseId,
    };
    use erp_core::money::Quantity;
    use erp_returns::dto::{ReshipSalesReturnCaseRequest, ReshipSalesReturnLineInput};
    use erp_returns::entity::returns::{
        CaseType, DirectReturnEvidence, DirectReturnLine, DirectReturnRequest, PurchaseReturnOrder,
        PurchaseReturnOrderData, PurchaseReturnStatus, ResolutionMode, ReturnMode, ReturnRoute,
        SalesReturnCase, SalesReturnCaseData, SalesReturnCaseStatus, SalesReturnCaseUpdate, SalesReturnLine,
        SalesReturnLineData,
    };

    use super::{
        apply_reship_inputs, build_reship_command_receipt, ensure_completable, ensure_reship_preconditions,
        ensure_voidable, ensure_warehouse_inspect_preconditions, resolve_reship_target_indices,
    };

    fn sample_case(resolution_mode: ResolutionMode, return_route: ReturnRoute) -> SalesReturnCase {
        SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Shortage,
                resolution_mode,
                reason: "短少 2 盒".into(),
                discovered_at: Instant::from_unix_secs(100),
                return_route,
                evidence_attachment_ids: vec![],
            },
            "sales-1",
        )
        .unwrap()
    }

    fn sample_line(id: &str, requested: &str) -> SalesReturnLine {
        SalesReturnLine::new(
            SalesReturnLineId::new(id),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: Some("DELIVERY".into()),
                source_fulfillment_line_id: Some("dl-1".into()),
                source_delivery_id: Some("del-1".into()),
                requested_quantity: Quantity::from_str(requested).unwrap(),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: Quantity::from_str("0").unwrap(),
            },
        )
        .unwrap()
    }

    #[test]
    fn warehouse_restock_reverses_exact_original_supplier_and_frozen_amounts() {
        use erp_core::ids::{CostEntryId, SupplierAccountId};
        use erp_finance::entity::cost::{CostEntry, CostEntryData, CostScope, CostStage, CostType};
        use erp_finance::service::cost::fulfillment_actual::{CostAmounts, cumulative_cost_delta};

        let case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        let line = sample_line("sales-return-line", "3");
        let quantity = "3".parse().unwrap();
        let now = Instant::from_unix_secs(100);
        for (id, supplier, gross, net, expected_tail_gross, expected_tail_net) in [
            ("cost-1", "supplier-a", "60.01", "50.00", "20.01", "16.67"),
            ("cost-2", "supplier-b", "90.00", "80.00", "30.00", "26.67"),
        ] {
            let total = CostAmounts { gross: gross.parse().unwrap(), net: net.parse().unwrap() };
            let original = CostEntry::new(
                CostEntryId::new(id),
                CostEntryData {
                    cost_type: CostType::Product,
                    cost_stage: CostStage::Actual,
                    cost_scope: CostScope::NonVoucherFulfillment,
                    cost_basis: None,
                    supplier_id: Some(SupplierAccountId::new(supplier)),
                    gross_amount: total.gross,
                    net_amount: total.net,
                    tax_amount: total.gross.checked_sub(total.net),
                    tax_inclusion: true,
                    input_tax_rate: "0.13".parse().unwrap(),
                    occurred_at: now,
                    source_fact_type: "purchase_fulfillment".into(),
                    source_document_id: "po-1".into(),
                    source_line_id: "allocation-1".into(),
                    source_version: "dv:source-1".into(),
                    adjusts_cost_entry_id: None,
                    evidence_attachment_id: None,
                    description: None,
                },
            )
            .unwrap();
            let prior =
                cumulative_cost_delta(quantity, "2".parse().unwrap(), total, CostAmounts::default()).unwrap();
            let tail = cumulative_cost_delta(quantity, quantity, total, prior).unwrap();
            let reduction = crate::reverse_flow::return_cost::prepare_warehouse_reduction(
                &original,
                tail,
                &case,
                &line,
                "sales-return-line:parcel-2".into(),
                now,
            )
            .unwrap();

            assert_eq!(reduction.entry.adjusts_cost_entry_id.as_ref().unwrap().as_ref(), id);
            assert_eq!(reduction.entry.supplier_id.as_ref().unwrap().as_ref(), supplier);
            assert_eq!(reduction.entry.gross_amount, expected_tail_gross.parse().unwrap());
            assert_eq!(reduction.entry.net_amount, expected_tail_net.parse().unwrap());
            assert_eq!(
                reduction.allocations[0].sales_order_line_id.as_ref(),
                Some(&line.sales_order_line_id)
            );
        }
    }

    fn sample_direct_purchase_return(status: PurchaseReturnStatus) -> PurchaseReturnOrder {
        let mut order = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-direct-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-direct-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::DirectToSupplier,
            },
            "buyer",
        )
        .unwrap();
        order.direct_return = Some(DirectReturnEvidence {
            request: DirectReturnRequest {
                expected_version: 1,
                idempotency_key: "12345678-1234-1234-1234-123456789abc".into(),
                reason: "客户直退".into(),
                receipt_reference: "收货回单-1".into(),
                lines: vec![DirectReturnLine {
                    purchase_line_id: "porl-1".into(),
                    quantity: Quantity::from_str("1").unwrap(),
                }],
            },
            sales_revision_id: "sor-1".into(),
            returned_lines: vec![("sol-1".into(), Quantity::from_str("1").unwrap())],
        });
        order.stable.status = status;
        order
    }

    #[test]
    fn direct_return_cannot_bypass_auto_completion_via_manual_complete() {
        let mut case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::DirectToSupplier);
        let line = sample_line("srl-1", "1");

        // 未确认供应商收货时不得手动结案。
        assert!(matches!(
            ensure_completable(&case, case.base.version, std::slice::from_ref(&line), &[]),
            Err(crate::Error::BusinessLogicError(_))
        ));

        // 供应商已收货（PendingFinance + 直退采购单 Returned）等待采购改单时不得手动结案。
        case.update(
            SalesReturnCaseUpdate {
                status: Some(SalesReturnCaseStatus::PendingFinance),
                ..Default::default()
            },
            "buyer",
        )
        .unwrap();
        let returned_po = sample_direct_purchase_return(PurchaseReturnStatus::Returned);
        assert!(matches!(
            ensure_completable(
                &case,
                case.base.version,
                std::slice::from_ref(&line),
                std::slice::from_ref(&returned_po)
            ),
            Err(crate::Error::BusinessLogicError(_))
        ));

        // 采购改单先行结案直退单而客户侧尚待结算（留在 PendingFinance）时，允许后续经手动 /complete 校验客户侧闭环并结案，避免死锁。
        let completed_po = sample_direct_purchase_return(PurchaseReturnStatus::Completed);
        assert!(
            ensure_completable(
                &case,
                case.base.version,
                std::slice::from_ref(&line),
                std::slice::from_ref(&completed_po)
            )
            .is_ok()
        );
    }

    #[test]
    fn unprocessed_legacy_direct_return_without_batch_can_be_voided() {
        let case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::DirectToSupplier);
        let mut line = sample_line("srl-1", "1");
        line.source_fulfillment_fact_type = None;
        line.source_fulfillment_line_id = None;
        line.source_delivery_id = None;

        ensure_voidable(&case, case.base.version, &[line], &[]).unwrap();
    }

    #[test]
    fn direct_return_cannot_be_voided_after_purchase_return_or_supplier_receipt() {
        let mut case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::DirectToSupplier);
        case.update(
            SalesReturnCaseUpdate {
                status: Some(SalesReturnCaseStatus::PendingProcurement),
                ..Default::default()
            },
            "sales-1",
        )
        .unwrap();
        let line = sample_line("srl-1", "1");

        // 尚无有效采购退货单且未确认供应商收货时允许作废（已作废的无凭据采购退货单不阻断）。
        let mut voided_wh_po = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-voided"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-voided".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::CompanyWarehouseToSupplier,
            },
            "buyer",
        )
        .unwrap();
        voided_wh_po.mark_voided("buyer").unwrap();
        ensure_voidable(
            &case,
            case.base.version,
            std::slice::from_ref(&line),
            std::slice::from_ref(&voided_wh_po),
        )
        .unwrap();

        // 一旦存在非作废采购退货单（Returned / Completed / Draft），禁止作废。
        let returned_po = sample_direct_purchase_return(PurchaseReturnStatus::Returned);
        assert!(matches!(
            ensure_voidable(
                &case,
                case.base.version,
                std::slice::from_ref(&line),
                std::slice::from_ref(&returned_po)
            ),
            Err(crate::Error::BusinessLogicError(_))
        ));

        // 即使关联列表为空，只要明细已回写供应商实收数量，禁止作废。
        let mut received_line = line.clone();
        received_line.received_quantity = Some(Quantity::from_str("1").unwrap());
        assert!(matches!(
            ensure_voidable(&case, case.base.version, &[received_line], &[]),
            Err(crate::Error::BusinessLogicError(_))
        ));

        // 即使历史明细未回写 received_quantity，只要直退单已进入 PendingFinance（已确认收货），禁止作废。
        case.update(
            SalesReturnCaseUpdate {
                status: Some(SalesReturnCaseStatus::PendingFinance),
                ..Default::default()
            },
            "buyer",
        )
        .unwrap();
        assert!(matches!(
            ensure_voidable(&case, case.base.version, &[line], &[]),
            Err(crate::Error::BusinessLogicError(_))
        ));
    }

    #[test]
    fn unapproved_cases_cannot_execute_or_complete_and_in_approval_cannot_void() {
        for status in
            [SalesReturnCaseStatus::Draft, SalesReturnCaseStatus::InApproval, SalesReturnCaseStatus::Rejected]
        {
            let mut warehouse_case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
            warehouse_case.stable.status = status;
            assert!(matches!(
                ensure_warehouse_inspect_preconditions(&warehouse_case, 1),
                Err(crate::Error::BusinessLogicError(_))
            ));
            assert!(matches!(
                ensure_completable(&warehouse_case, 1, &[], &[]),
                Err(crate::Error::BusinessLogicError(_))
            ));

            let mut reship_case = sample_case(ResolutionMode::Reship, ReturnRoute::NoPhysicalReturn);
            reship_case.stable.status = status;
            assert!(matches!(
                ensure_reship_preconditions(&reship_case, 1),
                Err(crate::Error::BusinessLogicError(_))
            ));
        }

        let mut in_approval = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::NoPhysicalReturn);
        in_approval.stable.status = SalesReturnCaseStatus::InApproval;
        assert!(matches!(
            ensure_voidable(&in_approval, 1, &[], &[]),
            Err(crate::Error::BusinessLogicError(_))
        ));
    }

    #[test]
    fn reship_preconditions_and_line_conservation() {
        let mut return_case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        return_case.stable.status = SalesReturnCaseStatus::PendingWarehouseAcceptance;
        assert!(ensure_reship_preconditions(&return_case, 1).is_err());
        assert!(ensure_warehouse_inspect_preconditions(&return_case, 1).is_ok());

        let mut reship_case = sample_case(ResolutionMode::Reship, ReturnRoute::NoPhysicalReturn);
        reship_case.stable.status = SalesReturnCaseStatus::Processing;
        assert!(ensure_reship_preconditions(&reship_case, 1).is_ok());
        assert!(ensure_warehouse_inspect_preconditions(&reship_case, 1).is_err());

        let mut lines = vec![sample_line("srl-1", "2")];
        let req = ReshipSalesReturnCaseRequest {
            expected_version: 1,
            warehouse_id: None,
            carrier: Some("顺丰".into()),
            tracking_no: Some("SF001".into()),
            note: None,
            evidence_attachment_id: None,
            lines: vec![ReshipSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-1"),
                quantity: Quantity::from_str("1").unwrap(),
            }],
            idempotency_key: "k1".into(),
        };
        apply_reship_inputs(&mut lines, &req).unwrap();
        assert_eq!(lines[0].reshipped_quantity, Quantity::from_str("1").unwrap());
        // 未全部补发不得结案，且已补发过不得作废。
        assert!(ensure_completable(&reship_case, 1, &lines, &[]).is_err());
        assert!(ensure_voidable(&reship_case, 1, &lines, &[]).is_err());

        // 超额补发拒绝。
        let over_req = ReshipSalesReturnCaseRequest {
            lines: vec![ReshipSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-1"),
                quantity: Quantity::from_str("2").unwrap(),
            }],
            ..req.clone()
        };
        assert!(apply_reship_inputs(&mut lines, &over_req).is_err());

        // 补足剩余 1 盒后可结案。
        apply_reship_inputs(&mut lines, &req).unwrap();
        assert!(ensure_completable(&reship_case, 1, &lines, &[]).is_ok());
    }

    #[test]
    fn warehouse_purchase_return_must_be_completed_before_sales_return_case_can_close() {
        use erp_core::ids::{PurchaseOrderId, PurchaseReturnOrderId};
        use erp_returns::entity::returns::{
            PurchaseReturnOrder, PurchaseReturnOrderData, PurchaseReturnOrderUpdate,
        };

        let mut case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        case.stable.status = SalesReturnCaseStatus::PendingProcurement;
        let mut line = sample_line("srl-1", "2");
        line.received_quantity = Some(Quantity::from_str("2").unwrap());
        let mut pr = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pro-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::CompanyWarehouseToSupplier,
            },
            "buyer",
        )
        .unwrap();
        pr.update(
            PurchaseReturnOrderUpdate { status: Some(PurchaseReturnStatus::Returned), ..Default::default() },
            "wh-1",
        )
        .unwrap();

        // 已出库但尚未完成采购财务/变更闭环（Returned）时，销售退货单不得提前结案。
        assert!(ensure_completable(&case, 1, &[line.clone()], &[pr.clone()]).is_err());

        pr.mark_completed("buyer").unwrap();
        assert!(ensure_completable(&case, 1, &[line], &[pr]).is_ok());
    }

    #[test]
    fn reship_command_receipt_payload_is_deterministic_and_detects_conflicts() {
        let actor = application_core::AuditActor::new(
            "actor-1".into(),
            "warehouse".into(),
            erp_core::AccountKind::Admin,
        );
        let req1 = ReshipSalesReturnCaseRequest {
            expected_version: 2,
            warehouse_id: Some(WarehouseId::new("wh-1")),
            carrier: Some("顺丰".into()),
            tracking_no: Some("SF001".into()),
            note: None,
            evidence_attachment_id: None,
            lines: vec![ReshipSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-1"),
                quantity: Quantity::from_str("1").unwrap(),
            }],
            idempotency_key: "idem-reship-1".into(),
        };
        let r1 = build_reship_command_receipt("src-1", &req1, &actor).unwrap();
        let r2 = build_reship_command_receipt("src-1", &req1, &actor).unwrap();
        assert_eq!(r1, r2);

        let mut req_diff = req1.clone();
        req_diff.lines[0].quantity = Quantity::from_str("2").unwrap();
        let r3 = build_reship_command_receipt("src-1", &req_diff, &actor).unwrap();
        assert_ne!(r1, r3);
    }

    // 回归检查：全额补发后进行幂等重试时，只读索引解析必须放行（让 `committed_resource_id` 命中回放），
    // 而真正变更路径 `apply_reship_inputs` 仍会拦截超额补发。
    #[test]
    fn resolve_reship_target_indices_allows_idempotent_replay_after_full_reship() {
        let mut lines = vec![sample_line("srl-1", "2")];
        let full_req = ReshipSalesReturnCaseRequest {
            expected_version: 1,
            warehouse_id: Some(WarehouseId::new("wh-1")),
            carrier: Some("顺丰".into()),
            tracking_no: Some("SF001".into()),
            note: None,
            evidence_attachment_id: None,
            lines: vec![ReshipSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-1"),
                quantity: Quantity::from_str("2").unwrap(),
            }],
            idempotency_key: "idem-full-reship".into(),
        };
        apply_reship_inputs(&mut lines, &full_req).unwrap();
        assert!(lines[0].is_fully_reshipped());

        // 幂等重放前的只读索引解析成功（不调用 record_reship），随后可进入幂等回执回放。
        assert_eq!(resolve_reship_target_indices(&lines, &full_req).unwrap(), vec![0]);
        // 若非幂等重试（新幂等键）进入实际写入，apply_reship_inputs 仍严格拒绝超额补发。
        assert!(apply_reship_inputs(&mut lines, &full_req).is_err());
    }

    #[test]
    fn warehouse_inspect_expect_more_parcels_keeps_pending_acceptance_and_affects_receipt() {
        let mut case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        case.stable.status = SalesReturnCaseStatus::PendingWarehouseAcceptance;
        case.approval_subject_version = 1;
        case.credit_amount = Some("100.00".parse().unwrap());

        // 部分实收且声明仍有后续包裹：保持 PendingWarehouseAcceptance，不关闭验收待办，不过账红字。
        assert_eq!(
            super::derive_warehouse_inspect_outcome(&case, true, false, true, true, true),
            (SalesReturnCaseStatus::PendingWarehouseAcceptance, false, false)
        );
        // 全部到齐后即便传入 expect_more_parcels=true 也正常推进，无关联采购单时跳过采购直达 PendingFinance。
        assert_eq!(
            super::derive_warehouse_inspect_outcome(&case, true, true, true, true, false),
            (SalesReturnCaseStatus::PendingFinance, true, true)
        );
        // 关联采购单存在且全额到齐：进入 PendingProcurement。
        assert_eq!(
            super::derive_warehouse_inspect_outcome(&case, true, true, true, false, true),
            (SalesReturnCaseStatus::PendingProcurement, true, true)
        );
        // 不再等待后续包裹的少收场景：进入 Processing 并关闭验收待办，等待业务核定红字。
        assert_eq!(
            super::derive_warehouse_inspect_outcome(&case, true, false, true, false, true),
            (SalesReturnCaseStatus::Processing, true, false)
        );

        let actor = application_core::AuditActor::new(
            "wh-1".into(),
            "warehouse".into(),
            erp_core::AccountKind::Admin,
        );
        let req_false = erp_returns::dto::WarehouseInspectSalesReturnRequest {
            expected_version: 1,
            warehouse_id: WarehouseId::new("wh-1"),
            note: None,
            lines: vec![],
            expect_more_parcels: false,
            idempotency_key: Some("k-inspect-1".into()),
        };
        let req_true = erp_returns::dto::WarehouseInspectSalesReturnRequest {
            expect_more_parcels: true,
            ..req_false.clone()
        };
        let r1 =
            super::build_warehouse_inspect_command_receipt("src-1", &req_false, &actor).unwrap().unwrap();
        let r2 = super::build_warehouse_inspect_command_receipt("src-1", &req_true, &actor).unwrap().unwrap();
        assert_ne!(r1, r2);
    }

    // 回归验证（P2-5a）：第 1 包裹部分到货后若第 2 包裹丢件，允许以实退 0 且 expect_more_parcels=false 完结少收验收，
    // 跳过库存/成本写入并关闭待办进入 Processing（解锁 confirm-credit），同时拒绝 expect_more_parcels=true 的全零后续批次。
    #[test]
    fn lost_second_parcel_zero_batch_finalizes_short_receipt_only_when_not_expecting_more() {
        use erp_returns::dto::{WarehouseInspectSalesReturnLineInput, WarehouseInspectSalesReturnRequest};
        use erp_returns::entity::returns::QualityResult;

        let mut case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        case.stable.status = SalesReturnCaseStatus::PendingWarehouseAcceptance;
        case.approval_subject_version = 1;
        case.credit_amount = Some("100.00".parse().unwrap());

        let mut lines = vec![sample_line("srl-1", "10")];
        let wh = WarehouseId::new("wh-1");

        // 包裹 1：实退 6/10，勾选还有后续包裹
        let parcel1 = WarehouseInspectSalesReturnRequest {
            expected_version: 1,
            warehouse_id: wh.clone(),
            note: None,
            expect_more_parcels: true,
            idempotency_key: None,
            lines: vec![WarehouseInspectSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-1"),
                received_quantity: Quantity::from_str("6").unwrap(),
                quality_result: QualityResult::Qualified,
                restockable_quantity: Quantity::from_str("6").unwrap(),
            }],
        };
        let applied1 = super::apply_warehouse_inspect_inputs(&mut lines, &parcel1).unwrap();
        assert_eq!(applied1.len(), 1);
        assert!(applied1[0].mutated);
        assert_eq!(lines[0].received_quantity, Some(Quantity::from_str("6").unwrap()));
        assert_eq!(
            super::derive_warehouse_inspect_outcome(
                &case,
                lines.iter().all(SalesReturnLine::is_warehouse_inspected),
                lines.iter().all(SalesReturnLine::is_warehouse_fully_received),
                true,
                parcel1.expect_more_parcels,
                true,
            ),
            (SalesReturnCaseStatus::PendingWarehouseAcceptance, false, false)
        );

        // 全零后续批次若仍勾选 expect_more_parcels=true，必须拒绝
        let zero_wait = WarehouseInspectSalesReturnRequest {
            expected_version: 2,
            warehouse_id: wh.clone(),
            note: None,
            expect_more_parcels: true,
            idempotency_key: None,
            lines: vec![WarehouseInspectSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-1"),
                received_quantity: Quantity::from_str("0").unwrap(),
                quality_result: QualityResult::Qualified,
                restockable_quantity: Quantity::from_str("0").unwrap(),
            }],
        };
        assert!(matches!(
            super::apply_warehouse_inspect_inputs(&mut lines, &zero_wait),
            Err(crate::Error::ValidationError(_))
        ));

        // 取消勾选 expect_more_parcels=false 提交 0：空操作保留已收 6 件与仓库，推进至 Processing 并关闭验收待办
        let zero_finalize = WarehouseInspectSalesReturnRequest { expect_more_parcels: false, ..zero_wait };
        let applied2 = super::apply_warehouse_inspect_inputs(&mut lines, &zero_finalize).unwrap();
        assert_eq!(applied2.len(), 1);
        assert!(!applied2[0].mutated);
        assert_eq!(applied2[0].received_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(applied2[0].restockable_quantity, Quantity::from_str("0").unwrap());
        assert_eq!(applied2[0].parcel_unqualified, Quantity::from_str("0").unwrap());
        assert_eq!(lines[0].received_quantity, Some(Quantity::from_str("6").unwrap()));
        assert_eq!(lines[0].warehouse_id.as_ref(), Some(&wh));
        assert_eq!(
            super::derive_warehouse_inspect_outcome(
                &case,
                lines.iter().all(SalesReturnLine::is_warehouse_inspected),
                lines.iter().all(SalesReturnLine::is_warehouse_fully_received),
                true,
                zero_finalize.expect_more_parcels,
                true,
            ),
            (SalesReturnCaseStatus::Processing, true, false)
        );
    }

    // 回归验证（P2-5b）：两行退货（L1=5, L2=5）第 1 包裹 L1=3/L2=0，第 2 包裹 L1=2/L2=0 必须放行且跳过 L2 入库写入。
    #[test]
    fn multi_line_second_parcel_allows_zero_delta_line_and_skips_mutation() {
        use erp_returns::dto::{WarehouseInspectSalesReturnLineInput, WarehouseInspectSalesReturnRequest};
        use erp_returns::entity::returns::QualityResult;

        let mut case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        case.stable.status = SalesReturnCaseStatus::PendingWarehouseAcceptance;
        case.approval_subject_version = 1;
        case.credit_amount = Some("100.00".parse().unwrap());

        let mut lines = vec![sample_line("srl-1", "5"), sample_line("srl-2", "5")];
        let wh = WarehouseId::new("wh-1");

        // 包裹 1：L1=3, L2=0, expect_more_parcels=true
        let parcel1 = WarehouseInspectSalesReturnRequest {
            expected_version: 1,
            warehouse_id: wh.clone(),
            note: None,
            expect_more_parcels: true,
            idempotency_key: None,
            lines: vec![
                WarehouseInspectSalesReturnLineInput {
                    sales_return_line_id: SalesReturnLineId::new("srl-1"),
                    received_quantity: Quantity::from_str("3").unwrap(),
                    quality_result: QualityResult::Qualified,
                    restockable_quantity: Quantity::from_str("3").unwrap(),
                },
                WarehouseInspectSalesReturnLineInput {
                    sales_return_line_id: SalesReturnLineId::new("srl-2"),
                    received_quantity: Quantity::from_str("0").unwrap(),
                    quality_result: QualityResult::Qualified,
                    restockable_quantity: Quantity::from_str("0").unwrap(),
                },
            ],
        };
        let applied1 = super::apply_warehouse_inspect_inputs(&mut lines, &parcel1).unwrap();
        assert!(applied1[0].mutated);
        assert!(applied1[1].mutated);
        assert_eq!(lines[0].received_quantity, Some(Quantity::from_str("3").unwrap()));
        assert_eq!(lines[1].received_quantity, Some(Quantity::from_str("0").unwrap()));

        // 包裹 2：L1=2, L2=0, expect_more_parcels=true → 放行，L1 累计至 5 且变更，L2 保持 0 且跳过变更
        let parcel2 = WarehouseInspectSalesReturnRequest {
            expected_version: 2,
            warehouse_id: wh.clone(),
            note: None,
            expect_more_parcels: true,
            idempotency_key: None,
            lines: vec![
                WarehouseInspectSalesReturnLineInput {
                    sales_return_line_id: SalesReturnLineId::new("srl-1"),
                    received_quantity: Quantity::from_str("2").unwrap(),
                    quality_result: QualityResult::Qualified,
                    restockable_quantity: Quantity::from_str("2").unwrap(),
                },
                WarehouseInspectSalesReturnLineInput {
                    sales_return_line_id: SalesReturnLineId::new("srl-2"),
                    received_quantity: Quantity::from_str("0").unwrap(),
                    quality_result: QualityResult::Qualified,
                    restockable_quantity: Quantity::from_str("0").unwrap(),
                },
            ],
        };
        let applied2 = super::apply_warehouse_inspect_inputs(&mut lines, &parcel2).unwrap();
        assert!(applied2[0].mutated);
        assert!(!applied2[1].mutated);
        assert_eq!(lines[0].received_quantity, Some(Quantity::from_str("5").unwrap()));
        assert!(lines[0].is_warehouse_fully_received());
        assert_eq!(lines[1].received_quantity, Some(Quantity::from_str("0").unwrap()));
        assert_eq!(lines[1].inspection_count, 1);

        // 随后确认 L2 不再寄回：仅提交剩余未满行 L2=0 且 expect_more_parcels=false，完结少收进入 Processing
        let finalize_l2 = WarehouseInspectSalesReturnRequest {
            expected_version: 3,
            warehouse_id: wh,
            note: None,
            expect_more_parcels: false,
            idempotency_key: None,
            lines: vec![WarehouseInspectSalesReturnLineInput {
                sales_return_line_id: SalesReturnLineId::new("srl-2"),
                received_quantity: Quantity::from_str("0").unwrap(),
                quality_result: QualityResult::Qualified,
                restockable_quantity: Quantity::from_str("0").unwrap(),
            }],
        };
        let applied3 = super::apply_warehouse_inspect_inputs(&mut lines, &finalize_l2).unwrap();
        assert!(!applied3[0].mutated);
        assert_eq!(
            super::derive_warehouse_inspect_outcome(
                &case,
                lines.iter().all(SalesReturnLine::is_warehouse_inspected),
                lines.iter().all(SalesReturnLine::is_warehouse_fully_received),
                true,
                finalize_l2.expect_more_parcels,
                true,
            ),
            (SalesReturnCaseStatus::Processing, true, false)
        );
    }
}
