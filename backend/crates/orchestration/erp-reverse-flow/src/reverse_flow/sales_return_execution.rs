//! 销售异常/退货处理单执行命令：补发/重做、仓储退货入仓验收、结案与作废，及客户验收任务联动。
use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::source::SourceType;
use erp_core::common::time::Instant;
use erp_core::ids::{
    DeliveryId, DeliveryLineId, ElectronicDeliveryId, SalesOrderId, SalesReturnCaseId, SalesReturnLineId,
    ServiceFulfillmentId, SkuId, WarehouseId, WorkItemId,
};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::{
    Delivery, DeliveryData, DeliveryLine, DeliveryLineData, DeliveryTrackingEntry, DeliveryType,
    ElectronicDelivery, ElectronicDeliveryData, FulfillmentFactType, FulfillmentResult, ServiceFulfillment,
    ServiceFulfillmentData,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_fulfillment::service::document_number::next_delivery_no;
use erp_identity::AccessTarget;
use erp_inventory::service::returns::{
    SalesReturnInLine, WarehouseReshipLine, post_sales_return_in_line, post_warehouse_reship_line,
};
use erp_permissions::{returns, sales_order};
use erp_read_models::fulfillment_center::repository::{
    AcceptanceFulfillmentProgress, load_customer_acceptance_progress,
};
use erp_read_models::sales_money_progress::SalesMoneyProgressReader;
use erp_returns::dto::{
    CompleteSalesReturnCaseRequest, ReshipSalesReturnCaseRequest, SalesReturnCaseView,
    VoidSalesReturnCaseRequest, WarehouseInspectSalesReturnRequest,
};
use erp_returns::entity::returns::{
    PurchaseReturnStatus, ResolutionMode, ReturnMode, ReturnRoute, SalesReturnCase, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::ReturnsService;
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
use super::sales_return::parse_fact_type;
use crate::{Error, Result};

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

                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("销售异常/退货处理单不存在".to_string()))?;
                    ensure_reship_preconditions(&case, req.expected_version)?;

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let mut lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;

                    let applied_indices = apply_reship_inputs(&mut lines, &req)?;
                    let sku_by_sales_line = load_sales_line_skus(&db, &case.sales_order_id, executor).await?;
                    let now = Instant::now();

                    let mut warehouse_items: Vec<(usize, Quantity, WarehouseId)> = Vec::new();
                    let mut direct_groups: HashMap<
                        String,
                        Vec<(usize, Quantity, Option<erp_core::ids::PurchaseLineSalesAllocationId>)>,
                    > = HashMap::new();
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
                                match source_delivery.as_ref().map(|d| d.delivery_type) {
                                    Some(DeliveryType::SupplierDirect) => {
                                        let po_id = source_delivery
                                            .as_ref()
                                            .and_then(|d| d.purchase_order_id.as_ref())
                                            .map(ToString::to_string)
                                            .ok_or_else(|| {
                                                Error::ValidationError(
                                                    "原供应商直发单缺少采购来源，无法执行直发补发"
                                                        .to_string(),
                                                )
                                            })?;
                                        direct_groups.entry(po_id).or_default().push((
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
                                            .ok_or_else(|| {
                                                Error::ValidationError("仓发补发必须指定出库仓库".to_string())
                                            })?;
                                        warehouse_items.push((*idx, *qty, warehouse_id));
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

                    // 1) 仓发补发（按仓库分组生成补发发货单，逐行校验并扣减可用库存，不足直接阻断）
                    let mut by_warehouse: HashMap<String, Vec<(usize, Quantity)>> = HashMap::new();
                    for (idx, qty, wh_id) in warehouse_items {
                        by_warehouse.entry(wh_id.to_string()).or_default().push((idx, qty));
                    }
                    for (wh_id, group) in by_warehouse {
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
                                address_snapshot_encrypted: None,
                                address_snapshot_fingerprint: None,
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
                                .ok_or_else(|| {
                                    Error::ValidationError(
                                        "销售明细缺少有效商品 SKU，无法执行仓发补发".to_string(),
                                    )
                                })?;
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

                    // 2) 供应商直发补发（不扣自有库存，不改采购应付）
                    for (po_id, group) in direct_groups {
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
                                address_snapshot_encrypted: None,
                                address_snapshot_fingerprint: None,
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
                            .ok_or_else(|| Error::ValidationError("电子交付重做缺少来源记录".to_string()))?;
                        let source = db
                            .electronic_deliveries()
                            .find_by_id(source_id, executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("来源电子交付记录不存在".to_string()))?;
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
                            .ok_or_else(|| Error::ValidationError("服务重做缺少来源记录".to_string()))?;
                        let source = db
                            .service_fulfillments()
                            .find_by_id(source_id, executor)
                            .await?
                            .ok_or_else(|| Error::NotFound("来源服务履约记录不存在".to_string()))?;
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

                    // 5) 持久化明细补发进度与处理单状态
                    for (idx, _) in &applied_indices {
                        db.sales_return_lines().update(&mut lines[*idx], executor).await?;
                    }
                    let all_inspected = lines.iter().all(SalesReturnLine::is_warehouse_inspected);
                    let all_reshipped = lines.iter().all(SalesReturnLine::is_fully_reshipped);
                    case.stable.status = case.derive_next_status(all_inspected, all_reshipped);
                    case.stable.touch(actor.id());
                    db.sales_return_cases().update(&mut case, executor).await?;

                    // 6) 唤醒销售客户验收待办（客户需对补发批次正向签收）
                    sync_sales_order_acceptance_after_return_change(
                        &db,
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

                    Ok(ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 仓储对「退公司仓」销售退货处理单执行收货质检；合格可重新入库数量原子写入 `SalesReturnIn` 库存流水。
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

                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("销售异常/退货处理单不存在".to_string()))?;
                    ensure_warehouse_inspect_preconditions(&case, req.expected_version)?;

                    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
                    let mut lines = db
                        .sales_return_lines()
                        .find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor)
                        .await?;
                    let sku_by_sales_line = load_sales_line_skus(&db, &case.sales_order_id, executor).await?;
                    let now = Instant::now();
                    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");

                    let mut seen: HashSet<&str> = HashSet::new();
                    let mut updated_indices: Vec<usize> = Vec::with_capacity(req.lines.len());
                    for input in &req.lines {
                        if !seen.insert(input.sales_return_line_id.as_ref()) {
                            return Err(Error::ValidationError("仓储验收明细不能重复提交同一行".to_string()));
                        }
                        let idx = lines
                            .iter()
                            .position(|line| line.base.id == input.sales_return_line_id.as_ref())
                            .ok_or_else(|| Error::NotFound("退货明细行不存在".to_string()))?;
                        lines[idx].record_warehouse_inspection(
                            req.warehouse_id.clone(),
                            input.received_quantity,
                            input.quality_result,
                            input.restockable_quantity,
                        )?;
                        if input.restockable_quantity > zero {
                            let sku_id = sku_by_sales_line
                                .get(lines[idx].sales_order_line_id.as_ref())
                                .cloned()
                                .ok_or_else(|| {
                                    Error::ValidationError(
                                        "销售明细缺少有效商品 SKU，无法执行退货重新入库".to_string(),
                                    )
                                })?;
                            post_sales_return_in_line(
                                &db,
                                executor,
                                &SalesReturnInLine {
                                    sales_return_case_id: case.base.id.clone(),
                                    sales_return_line_id: lines[idx].base.id.clone(),
                                    warehouse_id: req.warehouse_id.clone(),
                                    sku_id,
                                    quantity: input.restockable_quantity,
                                },
                                now,
                                actor.id(),
                            )
                            .await?;
                        }
                        updated_indices.push(idx);
                    }

                    for idx in updated_indices {
                        db.sales_return_lines().update(&mut lines[idx], executor).await?;
                    }
                    let all_inspected = lines.iter().all(SalesReturnLine::is_warehouse_inspected);
                    let all_reshipped = lines.iter().all(SalesReturnLine::is_fully_reshipped);
                    case.stable.status = case.derive_next_status(all_inspected, all_reshipped);
                    case.stable.touch(actor.id());
                    db.sales_return_cases().update(&mut case, executor).await?;

                    let audit = actor.clone().resource_log(
                        "sales_return_case.warehouse_inspect",
                        "sales_return_case",
                        case.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;

                    Ok(ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 确认销售异常/退货处理单结案（检查必经仓储验收、补发进度与关联公司仓采购退货出库状态）。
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

                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("销售异常/退货处理单不存在".to_string()))?;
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
                    case.mark_completed(actor.id())?;
                    db.sales_return_cases().update(&mut case, executor).await?;

                    let audit = actor.clone().resource_log(
                        "sales_return_case.complete",
                        "sales_return_case",
                        case.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;

                    Ok(ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?)
                })
            })
            .await
    }

    /// 作废尚未发生仓储验收、补发或关联采购退货的处理单，并恢复原履约批次的可验收数量与验收待办。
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

                    let mut case = db
                        .sales_return_cases()
                        .find_by_id(&case_id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("销售异常/退货处理单不存在".to_string()))?;
                    rbac.identity
                        .require(
                            &actor,
                            &sales_order::DETAIL,
                            AccessTarget::record(case.sales_order_id.as_ref())?,
                            executor,
                        )
                        .await?;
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
                    case.mark_voided(actor.id())?;
                    db.sales_return_cases().update(&mut case, executor).await?;
                    super::sales_return_direct::close_voided_task(&db, &case, &actor, executor).await?;

                    sync_sales_order_acceptance_after_return_change(
                        &db,
                        &case.sales_order_id,
                        actor.id(),
                        true,
                        executor,
                    )
                    .await?;

                    let audit = actor.clone().resource_log(
                        "sales_return_case.void",
                        "sales_return_case",
                        case.base.id.clone(),
                    )?;
                    persist_log(&db, &audit, executor).await?;

                    Ok(ReturnsService::new(db.clone())
                        .load_sales_return_case_view(&case.base.id, executor)
                        .await?)
                })
            })
            .await
    }
}

/// 异常/退货创建、补发或作废后同步销售单履约进度，并按剩余可验收事实收敛或唤醒客户验收待办。
pub(super) async fn sync_sales_order_acceptance_after_return_change(
    db: &Database,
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
        )?;
        db.work_items().create(&task, executor).await?;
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
        .ok_or_else(|| Error::NotFound("原销售单不存在".to_string()))?;
    let revision_id = order
        .stable
        .current_revision_id
        .clone()
        .ok_or_else(|| Error::NotFound("原销售单缺少生效版本".to_string()))?;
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
    if case.resolution_mode != ResolutionMode::Reship {
        return Err(Error::ValidationError("只有处置方式为「补发/重做」的处理单可以执行补发".to_string()));
    }
    Ok(())
}

fn ensure_warehouse_inspect_preconditions(case: &SalesReturnCase, expected_version: u64) -> Result<()> {
    case.ensure_mutable_version(expected_version).map_err(|err| Error::ConflictError(err.to_string()))?;
    if case.return_route != ReturnRoute::CompanyWarehouse {
        return Err(Error::ValidationError("只有退货路线为「退公司仓」的处理单需要执行仓储验收".to_string()));
    }
    Ok(())
}

fn apply_reship_inputs(
    lines: &mut [SalesReturnLine],
    req: &ReshipSalesReturnCaseRequest,
) -> Result<Vec<(usize, Quantity)>> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut applied = Vec::with_capacity(req.lines.len());
    for input in &req.lines {
        if !seen.insert(input.sales_return_line_id.as_ref()) {
            return Err(Error::ValidationError("一次补发提交中不能重复包含同一条异常明细".to_string()));
        }
        let idx = lines
            .iter()
            .position(|line| line.base.id == input.sales_return_line_id.as_ref())
            .ok_or_else(|| Error::NotFound("异常明细行不存在".to_string()))?;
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
    if case.return_route == ReturnRoute::DirectToSupplier
        && !linked_purchase_returns.iter().any(|order| {
            order.return_mode == ReturnMode::DirectToSupplier
                && order.direct_return.is_some()
                && order.stable.status() == PurchaseReturnStatus::Completed
        })
    {
        return Err(Error::BusinessLogicError("供应商收货及采购款票处理尚未完成，不能结案".into()));
    }
    if case.return_route == ReturnRoute::CompanyWarehouse
        && !lines.iter().all(SalesReturnLine::is_warehouse_inspected)
    {
        return Err(Error::BusinessLogicError("仍有退货明细尚未完成仓储退货验收，不能结案".to_string()));
    }
    if case.resolution_mode == ResolutionMode::Reship
        && !lines.iter().all(SalesReturnLine::is_fully_reshipped)
    {
        return Err(Error::BusinessLogicError("仍有异常明细尚未完成补发/重做，不能结案".to_string()));
    }
    let has_pending_warehouse_po_return = linked_purchase_returns.iter().any(|po_return| {
        po_return.return_mode == ReturnMode::CompanyWarehouseToSupplier
            && matches!(
                po_return.stable.status(),
                PurchaseReturnStatus::Draft | PurchaseReturnStatus::PendingExecution
            )
    });
    if has_pending_warehouse_po_return {
        return Err(Error::BusinessLogicError("关联的公司仓采购退货单尚未完成出库，不能结案".to_string()));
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
    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    if lines.iter().any(|line| line.received_quantity.is_some()) {
        return Err(Error::BusinessLogicError("已有明细完成仓储退货验收，不能作废本处理单".to_string()));
    }
    if lines.iter().any(|line| line.reshipped_quantity > zero) {
        return Err(Error::BusinessLogicError("已有明细发生补发/重做，不能作废本处理单".to_string()));
    }
    if linked_purchase_returns
        .iter()
        .any(|po_return| po_return.stable.status() != PurchaseReturnStatus::Voided)
    {
        return Err(Error::BusinessLogicError("已关联有效采购退货单，不能作废本处理单".to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesReturnCaseId, SalesReturnLineId};
    use erp_core::money::Quantity;
    use erp_returns::dto::{ReshipSalesReturnCaseRequest, ReshipSalesReturnLineInput};
    use erp_returns::entity::returns::{
        CaseType, ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseData, SalesReturnLine,
        SalesReturnLineData,
    };

    use super::{
        apply_reship_inputs, ensure_completable, ensure_reship_preconditions, ensure_voidable,
        ensure_warehouse_inspect_preconditions,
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
    fn direct_return_cannot_be_closed_when_supplier_receipt_is_unconfirmed() {
        let case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::DirectToSupplier);
        assert!(matches!(
            ensure_completable(&case, 1, &[sample_line("srl-1", "1")], &[]),
            Err(crate::Error::BusinessLogicError(_))
        ));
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
    fn reship_preconditions_and_line_conservation() {
        let return_case = sample_case(ResolutionMode::ReturnRefund, ReturnRoute::CompanyWarehouse);
        assert!(ensure_reship_preconditions(&return_case, 1).is_err());
        assert!(ensure_warehouse_inspect_preconditions(&return_case, 1).is_ok());

        let reship_case = sample_case(ResolutionMode::Reship, ReturnRoute::NoPhysicalReturn);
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
}
