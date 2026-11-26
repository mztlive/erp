//! 销售退货入仓验收、履约异常补发与公司仓采购退货出库的统一待办工作项编排。
use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::WorkItemId;
use erp_fulfillment::entity::fulfillment::{DeliveryType, FulfillmentFactType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_read_models::returns_center::resolve_warehouse_handler;
use erp_returns::entity::returns::{
    PurchaseReturnLine, PurchaseReturnOrder, ResolutionMode, ReturnMode, ReturnRoute, SalesReturnCase,
    SalesReturnLine,
};
use erp_sales::entity::sales_order::SalesOrder;
use erp_workflow::entity::work_item::{
    AssignmentSource, WorkItem, WorkItemCloseData, WorkItemData, WorkItemPriority, WorkItemType,
};
use erp_workflow::repository::WorkItemExt;
use erp_workflow::repository::prelude::*;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use super::sales_return::parse_fact_type;
use crate::Result;

/// 销售退货/异常处理单创建后，按退回路线与处置方式派发仓储退货验收与补发/重做待办。
pub(super) async fn assign_sales_return_tasks(
    db: &Database,
    order: &SalesOrder,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    // 1) 退公司仓：派发仓储退货入仓验收待办
    if case.return_route == ReturnRoute::CompanyWarehouse {
        let preferred_wh = first_delivery_warehouse(db, lines, executor).await?;
        if let Some((owner_user_id, _wh_id)) =
            resolve_warehouse_handler(db, preferred_wh.as_deref(), true, executor).await?
        {
            let task = WorkItem::new_with_responsibility_key(
                WorkItemId::new(next_id()),
                WorkItemData {
                    work_item_type: WorkItemType::SalesReturnWarehouseInspection,
                    business_object_type: "sales_order".into(),
                    business_object_id: order.base.id.clone(),
                    subject_version: case.base.version.to_string(),
                    owner_role: "role-warehouse".into(),
                    owner_organization_id: order.settlement_party_id.to_string(),
                    owner_user_id,
                    assignment_source: AssignmentSource::SystemRule,
                    priority: WorkItemPriority::Normal,
                    due_at: None,
                    reason_code: Some("SALES_RETURN_WAREHOUSE_INSPECTION_REQUIRED".into()),
                    impact_summary: Some(format!("售后处理单 {} 待入仓验收", case.return_no)),
                },
                format!("sales_return_warehouse_inspection:{}", case.base.id),
            )?
            .with_link("sales_order", order.base.id.clone())?
            .with_link("sales_return_case", case.base.id.clone())?;
            db.work_items().create(&task, executor).await?;
        }
    }

    // 2) 补发/重做：派发履约异常补发执行待办（仓发派仓储，直发/电子/服务派采购）
    if case.resolution_mode == ResolutionMode::Reship
        && let Some((owner_role, owner_user_id, owner_org_id)) =
            resolve_reship_owner(db, order, lines, executor).await?
    {
        let task = WorkItem::new_with_responsibility_key(
            WorkItemId::new(next_id()),
            WorkItemData {
                work_item_type: WorkItemType::SalesReturnReshipExecution,
                business_object_type: "sales_order".into(),
                business_object_id: order.base.id.clone(),
                subject_version: case.base.version.to_string(),
                owner_role: owner_role.into(),
                owner_organization_id: owner_org_id,
                owner_user_id,
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: Some("SALES_RETURN_RESHIP_REQUIRED".into()),
                impact_summary: Some(format!("售后处理单 {} 待执行补发或重做", case.return_no)),
            },
            format!("sales_return_reship_execution:{}", case.base.id),
        )?
        .with_link("sales_order", order.base.id.clone())?
        .with_link("sales_return_case", case.base.id.clone())?;
        db.work_items().create(&task, executor).await?;
    }
    Ok(())
}

/// 完成指定销售退货处理单下特定类型的开放待办工作项。
pub(super) async fn complete_sales_return_tasks(
    db: &Database,
    kind: WorkItemType,
    case_id: &str,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let tasks = db
        .work_items()
        .list_open_by_link(kind, "sales_return_case", case_id, executor)
        .await?;
    let now = Instant::now();
    for mut task in tasks {
        task.complete_by_domain_command(actor_id, now)?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

/// 作废销售退货处理单时关闭关联的仓储验收与补发待办。
pub(super) async fn close_voided_sales_return_tasks(
    db: &Database,
    case_id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let now = Instant::now();
    for kind in [WorkItemType::SalesReturnWarehouseInspection, WorkItemType::SalesReturnReshipExecution] {
        let tasks = db
            .work_items()
            .list_open_by_link(kind, "sales_return_case", case_id, executor)
            .await?;
        for mut task in tasks {
            task.close(
                actor.id(),
                WorkItemCloseData { close_reason: "销售售后处理单已作废".into() },
                now,
            )?;
            db.work_items().update(&mut task, executor).await?;
        }
    }
    Ok(())
}

/// 公司仓采购退货单创建后派发仓储出库待办。
pub(super) async fn assign_purchase_return_outbound_task(
    db: &Database,
    po: &PurchaseOrder,
    return_order: &PurchaseReturnOrder,
    lines: &[PurchaseReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    if return_order.return_mode != ReturnMode::CompanyWarehouseToSupplier {
        return Ok(());
    }
    let warehouse_id = lines.iter().find_map(|line| line.warehouse_id.as_ref().map(|w| w.to_string()));
    let Some((owner_user_id, _)) =
        resolve_warehouse_handler(db, warehouse_id.as_deref(), false, executor).await?
    else {
        return Ok(());
    };
    let mut task = WorkItem::new_with_responsibility_key(
        WorkItemId::new(next_id()),
        WorkItemData {
            work_item_type: WorkItemType::PurchaseReturnOutbound,
            business_object_type: "purchase_order".into(),
            business_object_id: po.base.id.clone(),
            subject_version: return_order.base.version.to_string(),
            owner_role: "role-warehouse".into(),
            owner_organization_id: po.business_org_unit_id.clone(),
            owner_user_id,
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::Normal,
            due_at: None,
            reason_code: Some("PURCHASE_RETURN_OUTBOUND_REQUIRED".into()),
            impact_summary: Some(format!("采购退货单 {} 待退货出库", return_order.purchase_return_no)),
        },
        format!("purchase_return_outbound:{}", return_order.base.id),
    )?
    .with_link("purchase_order", po.base.id.clone())?
    .with_link("purchase_return_order", return_order.base.id.clone())?;
    if let Some(case_id) = return_order.sales_return_case_id.as_ref() {
        task = task.with_link("sales_return_case", case_id.to_string())?;
    }
    db.work_items().create(&task, executor).await?;
    Ok(())
}

/// 完成采购退货出库待办。
pub(super) async fn complete_purchase_return_outbound_tasks(
    db: &Database,
    return_order_id: &str,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let tasks = db
        .work_items()
        .list_open_by_link(
            WorkItemType::PurchaseReturnOutbound,
            "purchase_return_order",
            return_order_id,
            executor,
        )
        .await?;
    let now = Instant::now();
    for mut task in tasks {
        task.complete_by_domain_command(actor_id, now)?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

/// 作废采购退货单时关闭其出库待办。
pub(super) async fn close_voided_purchase_return_outbound_tasks(
    db: &Database,
    return_order_id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let tasks = db
        .work_items()
        .list_open_by_link(
            WorkItemType::PurchaseReturnOutbound,
            "purchase_return_order",
            return_order_id,
            executor,
        )
        .await?;
    let now = Instant::now();
    for mut task in tasks {
        task.close(
            actor.id(),
            WorkItemCloseData { close_reason: "采购退货单已作废".into() },
            now,
        )?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

async fn first_delivery_warehouse(
    db: &Database,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<Option<String>> {
    for line in lines {
        if let Some(delivery_id) = line.source_delivery_id.as_deref()
            && let Some(delivery) = db.deliveries().find_by_id(delivery_id, executor).await?
            && let Some(wh_id) = delivery.warehouse_id
        {
            return Ok(Some(wh_id.to_string()));
        }
    }
    Ok(None)
}

async fn resolve_reship_owner(
    db: &Database,
    order: &SalesOrder,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<Option<(&'static str, String, String)>> {
    let Some(first) = lines.first() else {
        return Ok(None);
    };
    let fact_type = parse_fact_type(first.source_fulfillment_fact_type.as_deref())?;
    match fact_type {
        FulfillmentFactType::Delivery => {
            let delivery = match first.source_delivery_id.as_deref() {
                Some(id) => db.deliveries().find_by_id(id, executor).await?,
                None => None,
            };
            match delivery.as_ref().map(|d| d.delivery_type) {
                Some(DeliveryType::SupplierDirect) => {
                    let Some(po_id) = delivery.and_then(|d| d.purchase_order_id) else {
                        return Ok(None);
                    };
                    let Some(po) = db.purchase_orders().find_by_id(po_id.as_ref(), executor).await? else {
                        return Ok(None);
                    };
                    Ok(po.owner_user_id.map(|uid| ("role-procurement", uid, po.business_org_unit_id)))
                },
                _ => {
                    let wh_id = delivery.and_then(|d| d.warehouse_id).map(|w| w.to_string());
                    Ok(resolve_warehouse_handler(db, wh_id.as_deref(), false, executor)
                        .await?
                        .map(|(uid, _)| ("role-warehouse", uid, order.settlement_party_id.to_string())))
                },
            }
        },
        FulfillmentFactType::ElectronicDelivery => {
            let Some(fact_id) = first.source_fulfillment_line_id.as_deref() else {
                return Ok(None);
            };
            let Some(ed) = db.electronic_deliveries().find_by_id(fact_id, executor).await? else {
                return Ok(None);
            };
            let Some(po) = db.purchase_orders().find_by_id(ed.purchase_order_id.as_ref(), executor).await?
            else {
                return Ok(None);
            };
            Ok(po.owner_user_id.map(|uid| ("role-procurement", uid, po.business_org_unit_id)))
        },
        FulfillmentFactType::ServiceFulfillment => {
            let Some(fact_id) = first.source_fulfillment_line_id.as_deref() else {
                return Ok(None);
            };
            let Some(sf) = db.service_fulfillments().find_by_id(fact_id, executor).await? else {
                return Ok(None);
            };
            let Some(po) = db.purchase_orders().find_by_id(sf.purchase_order_id.as_ref(), executor).await?
            else {
                return Ok(None);
            };
            Ok(po.owner_user_id.map(|uid| ("role-procurement", uid, po.business_org_unit_id)))
        },
    }
}
