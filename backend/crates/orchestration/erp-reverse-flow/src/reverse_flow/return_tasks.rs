//! 销售退货入仓验收、履约异常补发、采购退货安排/出库与客户侧财务退货待办的统一工作项编排。
use std::collections::HashSet;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_core::ids::{SalesReturnCaseId, WorkItemId};
use erp_core::money::Amount;
use erp_core::validation::normalize_required_text;
use erp_finance::repository::ReceivableExt;
use erp_finance::repository::prelude::*;
use erp_fulfillment::entity::fulfillment::{DeliveryType, FulfillmentFactType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_read_models::returns_center::resolve_warehouse_handler;
use erp_read_models::returns_center::sales_return_disposition::purchase_return_arrange_targets;
use erp_returns::entity::returns::{
    PurchaseReturnLine, PurchaseReturnOrder, PurchaseReturnStatus, ResolutionMode, ReturnMode, ReturnRoute,
    SalesReturnCase, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::service::direct_return_completion::evaluate_customer_settlement_coverage;
use erp_sales::entity::sales_order::SalesOrder;
use erp_workflow::entity::work_item::{
    AssignmentSource, WorkItem, WorkItemCloseData, WorkItemData, WorkItemPriority, WorkItemType,
};
use erp_workflow::repository::WorkItemExt;
use erp_workflow::repository::prelude::*;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use super::return_closure::sales_finance_summary;
use super::sales_return::parse_fact_type;
use crate::{Result, ReverseFlowPorts};

/// 销售退货/异常处理单创建后，按退回路线与处置方式扇出仓储退货验收与补发/重做待办（覆盖多仓库、多采购责任人）。
pub(super) async fn assign_sales_return_tasks(
    db: &Database,
    order: &SalesOrder,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    // 1) 退公司仓：按全部来源发货仓库去重派发仓储退货入仓验收待办
    if case.return_route == ReturnRoute::CompanyWarehouse {
        let warehouses = distinct_delivery_warehouses(db, lines, executor).await?;
        let mut handlers: Vec<(String, String)> = Vec::new();
        let mut seen_handlers: HashSet<(String, String)> = HashSet::new();
        if warehouses.is_empty() {
            if let Some(pair) = resolve_warehouse_handler(db, None, true, executor).await?
                && seen_handlers.insert(pair.clone())
            {
                handlers.push(pair);
            }
        } else {
            for wh_id in warehouses {
                if let Some(pair) = resolve_warehouse_handler(db, Some(&wh_id), true, executor).await?
                    && seen_handlers.insert(pair.clone())
                {
                    handlers.push(pair);
                }
            }
            if handlers.is_empty()
                && let Some(pair) = resolve_warehouse_handler(db, None, true, executor).await?
                && seen_handlers.insert(pair.clone())
            {
                handlers.push(pair);
            }
        }
        let multi = handlers.len() > 1;
        for (owner_user_id, wh_id) in handlers {
            let responsibility_key = if multi {
                format!("sales_return_warehouse_inspection:{}:{wh_id}", case.base.id)
            } else {
                format!("sales_return_warehouse_inspection:{}", case.base.id)
            };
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
                responsibility_key,
            )?
            .with_link("sales_order", order.base.id.clone())?
            .with_link("sales_return_case", case.base.id.clone())?;
            db.work_items().create(&task, executor).await?;
        }
    }

    // 2) 补发/重做：按全部明细行去重扇出履约异常补发执行待办（仓发派仓储，直发/电子/服务派对应采购负责人）
    if case.resolution_mode == ResolutionMode::Reship {
        let owners = resolve_reship_owners(db, order, lines, executor).await?;
        let multi = owners.len() > 1;
        for (owner_role, owner_user_id, owner_org_id) in owners {
            let responsibility_key = if multi {
                format!("sales_return_reship_execution:{}:{owner_user_id}", case.base.id)
            } else {
                format!("sales_return_reship_execution:{}", case.base.id)
            };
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
                responsibility_key,
            )?
            .with_link("sales_order", order.base.id.clone())?
            .with_link("sales_return_case", case.base.id.clone())?;
            db.work_items().create(&task, executor).await?;
        }
    }
    Ok(())
}

/// 仓储入仓验收推进到「待采购处理」后，为覆盖涉案销售明细的采购单派发采购退货安排待办（防重复）。
pub(super) async fn assign_purchase_return_arrange_tasks(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    if case.resolution_mode != ResolutionMode::ReturnRefund || case.keep_in_warehouse_confirmed_at.is_some() {
        return Ok(());
    }
    let target_pos = purchase_return_arrange_targets(db, case, lines, executor).await?;
    let mut existing_po_ids: HashSet<String> = db
        .work_items()
        .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", &case.base.id, executor)
        .await?
        .into_iter()
        .map(|task| task.business_object_id)
        .collect();

    let case_id = SalesReturnCaseId::new(&case.base.id);
    existing_po_ids.extend(
        db.purchase_return_orders()
            .find_by_sales_return_case(&case_id, executor)
            .await?
            .into_iter()
            .filter(|order| {
                matches!(
                    order.stable.status(),
                    PurchaseReturnStatus::PendingExecution
                        | PurchaseReturnStatus::Returned
                        | PurchaseReturnStatus::Completed
                )
            })
            .map(|order| order.purchase_order_id.to_string()),
    );
    for po in target_pos {
        if existing_po_ids.contains(&po.base.id) {
            continue;
        }
        let Some(owner_user_id) = po.owner_user_id.clone() else {
            continue;
        };
        let task = build_purchase_return_arrange_task(
            case,
            &po,
            owner_user_id,
            format!("售后处理单 {} 已退回公司仓，请安排退回供应商或确认留仓自售", case.return_no),
        )?;
        db.work_items().create(&task, executor).await?;
    }
    Ok(())
}

/// 无实物退回终审通过且存在原采购单时，派发采购无实物退回追偿待办（防重复）。
pub(super) async fn assign_no_physical_purchase_return_arrange_task(
    db: &Database,
    case: &SalesReturnCase,
    executor: &mut dyn Executor,
) -> Result<()> {
    if case.resolution_mode != ResolutionMode::ReturnRefund
        || case.return_route != ReturnRoute::NoPhysicalReturn
    {
        return Ok(());
    }
    let Some(po_id) = case.source_purchase_order_id() else {
        return Ok(());
    };
    if case.supplier_recovery_waived_at.is_some()
        || has_existing_arrange_or_purchase_return(db, &case.base.id, po_id.as_ref(), executor).await?
    {
        return Ok(());
    }

    let po = db
        .purchase_orders()
        .find_by_id(po_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::reverse_flow::assign_no_physical_purchase_return_arrange_task_purchase_order_not_found)?;
    let owner_user_id = po
        .owner_user_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .ok_or_else(crate::errors::messages::reverse_flow::purchase_order_owner_missing)?;

    let task = build_purchase_return_arrange_task(
        case,
        &po,
        owner_user_id,
        format!("无实物售后单 {} 已通过，请发起采购无实物退回追偿或确认内部承担", case.return_no),
    )?;
    db.work_items().create(&task, executor).await?;
    Ok(())
}

async fn has_existing_arrange_or_purchase_return(
    db: &Database,
    case_id: &str,
    po_id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    if db
        .work_items()
        .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", case_id, executor)
        .await?
        .into_iter()
        .any(|task| task.business_object_id == po_id)
    {
        return Ok(true);
    }
    let case_id = SalesReturnCaseId::new(case_id);
    Ok(db.purchase_return_orders().find_by_sales_return_case(&case_id, executor).await?.into_iter().any(
        |order| {
            order.purchase_order_id.as_ref() == po_id
                && matches!(
                    order.stable.status(),
                    PurchaseReturnStatus::PendingExecution
                        | PurchaseReturnStatus::Returned
                        | PurchaseReturnStatus::Completed
                )
        },
    ))
}

fn build_purchase_return_arrange_task(
    case: &SalesReturnCase,
    po: &PurchaseOrder,
    owner_user_id: String,
    impact_summary: String,
) -> Result<WorkItem> {
    Ok(WorkItem::new_with_responsibility_key(
        WorkItemId::new(next_id()),
        WorkItemData {
            work_item_type: WorkItemType::PurchaseReturnArrange,
            business_object_type: "purchase_order".into(),
            business_object_id: po.base.id.clone(),
            subject_version: case.base.version.to_string(),
            owner_role: "role-procurement".into(),
            owner_organization_id: po.business_org_unit_id.clone(),
            owner_user_id,
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::Normal,
            due_at: None,
            reason_code: Some("PURCHASE_RETURN_ARRANGE_REQUIRED".into()),
            impact_summary: Some(impact_summary),
        },
        format!("purchase_return_arrange:{}:{}", case.base.id, po.base.id),
    )?
    .with_link("sales_order", case.sales_order_id.to_string())?
    .with_link("sales_return_case", case.base.id.clone())?
    .with_link("purchase_order", po.base.id.clone())?)
}

/// 采购针对指定销售退货处理单创建采购退货单后，自动完成该采购单上的采购退货安排待办。
pub(super) async fn complete_purchase_return_arrange_task_for_po(
    db: &Database,
    case_id: &str,
    purchase_order_id: &str,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let tasks = db
        .work_items()
        .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", case_id, executor)
        .await?;
    let now = Instant::now();
    for mut task in tasks {
        if task.business_object_id == purchase_order_id {
            task.complete_by_domain_command(actor_id, now)?;
            db.work_items().update(&mut task, executor).await?;
        }
    }
    Ok(())
}

/// 退货/减量处理单进入客户侧退款/冲红阶段时，按销售单已收款/已开票事实派发客户侧财务待办（防重复；未配置规则时优雅降级记录日志）。
pub(super) async fn assign_sales_return_finance_tasks(
    db: &Database,
    rbac: &ReverseFlowPorts,
    order: &SalesOrder,
    case: &SalesReturnCase,
    executor: &mut dyn Executor,
) -> Result<()> {
    let modern = case.credit_posted_at.is_some();
    let (refund, invoice) = if modern {
        let Some(account) =
            db.receivable_accounts().find_primary_by_sales_order(&case.sales_order_id, executor).await?
        else {
            return Ok(());
        };
        (account.over_settled_total, account.over_invoiced_total)
    } else {
        let accounts =
            db.receivable_accounts().find_accounts_by_sales_order_id(&case.sales_order_id, executor).await?;
        accounts.iter().fold((Amount::zero(), Amount::zero()), |(refund, invoice), account| {
            (refund.checked_add(account.settled_total), invoice.checked_add(account.invoiced_total))
        })
    };
    let specs = [
        (
            WorkItemType::SalesReturnCustomerRefund,
            refund,
            "role-cashier",
            "SALES_RETURN_CUSTOMER_REFUND_REQUIRED",
            format!("sales_return_customer_refund:{}", case.base.id),
        ),
        (
            WorkItemType::SalesReturnRedInvoice,
            invoice,
            "role-invoice-clerk",
            "SALES_RETURN_RED_INVOICE_REQUIRED",
            format!("sales_return_red_invoice:{}", case.base.id),
        ),
    ];

    for (kind, amount, owner_role, reason_code, responsibility_key) in specs {
        if amount == Amount::zero() {
            continue;
        }
        let open =
            db.work_items().list_open_by_link(kind, "sales_return_case", &case.base.id, executor).await?;
        if !open.is_empty() {
            continue;
        }
        let owner = match rbac
            .finance_responsibility
            .resolve_return_finance_responsibility(kind, order.customer_id.as_ref(), executor)
            .await
        {
            Ok(owner) => owner,
            Err(_) if !modern => continue,
            Err(err) => return Err(err.into()),
        };
        let task = WorkItem::new_with_responsibility_key(
            WorkItemId::new(next_id()),
            WorkItemData {
                work_item_type: kind,
                business_object_type: "sales_order".into(),
                business_object_id: order.base.id.clone(),
                subject_version: case.base.version.to_string(),
                owner_role: owner_role.into(),
                owner_organization_id: order.settlement_party_id.to_string(),
                owner_user_id: owner.owner_user_id,
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::High,
                due_at: None,
                reason_code: Some(reason_code.into()),
                impact_summary: Some(if modern {
                    sales_finance_summary(kind, &case.return_no, amount)
                } else {
                    format!("售后处理单 {} 已退货，请核实客户款票处理", case.return_no)
                }),
            },
            responsibility_key,
        )?
        .with_link("sales_order", order.base.id.clone())?
        .with_link("sales_return_case", case.base.id.clone())?;
        db.work_items().create(&task, executor).await?;
    }
    Ok(())
}

/// 关联客户退款最终过账后，若累计退款已足额覆盖退货金额或原销售应收已清零，则自动完成客户退款待办。
pub(super) async fn sync_sales_return_finance_tasks_on_refund(
    db: &Database,
    case_id: &str,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let Some(case) = db.sales_return_cases().find_by_id(case_id, executor).await? else {
        return Ok(());
    };
    if case.credit_posted_at.is_some()
        || db
            .work_items()
            .list_open_by_link(
                WorkItemType::SalesReturnCustomerRefund,
                "sales_return_case",
                case_id,
                executor,
            )
            .await?
            .is_empty()
    {
        return Ok(());
    }
    let case_id_typed = SalesReturnCaseId::new(case.base.id.clone());
    let case_lines =
        db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(&case_id_typed), executor).await?;
    let coverage = evaluate_customer_settlement_coverage(db, &case, &case_lines, executor).await?;
    let accounts =
        db.receivable_accounts().find_accounts_by_sales_order_id(&case.sales_order_id, executor).await?;
    let mut settled_total = Amount::zero();
    for account in &accounts {
        settled_total = settled_total.checked_add(account.settled_total);
    }
    if coverage.refund_covered || settled_total == Amount::zero() {
        complete_sales_return_tasks(db, WorkItemType::SalesReturnCustomerRefund, case_id, actor_id, executor)
            .await?;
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
    let tasks = db.work_items().list_open_by_link(kind, "sales_return_case", case_id, executor).await?;
    let now = Instant::now();
    for mut task in tasks {
        task.complete_by_domain_command(actor_id, now)?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

/// 销售退货处理单结案时收敛该处理单名下全部仍开放的联动待办。
pub(super) async fn complete_all_open_sales_return_tasks(
    db: &Database,
    case_id: &str,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    for kind in [
        WorkItemType::SalesReturnWarehouseInspection,
        WorkItemType::SalesReturnReshipExecution,
        WorkItemType::PurchaseReturnArrange,
        WorkItemType::SalesReturnCustomerRefund,
        WorkItemType::SalesReturnRedInvoice,
    ] {
        complete_sales_return_tasks(db, kind, case_id, actor_id, executor).await?;
    }
    Ok(())
}

/// 作废销售退货处理单时关闭全部关联待办（仓储验收、补发、采购退货安排与客户侧财务待办）。
pub(super) async fn close_voided_sales_return_tasks(
    db: &Database,
    case_id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let now = Instant::now();
    for kind in [
        WorkItemType::SalesReturnWarehouseInspection,
        WorkItemType::SalesReturnReshipExecution,
        WorkItemType::PurchaseReturnArrange,
        WorkItemType::SalesReturnCustomerRefund,
        WorkItemType::SalesReturnRedInvoice,
    ] {
        let tasks = db.work_items().list_open_by_link(kind, "sales_return_case", case_id, executor).await?;
        for mut task in tasks {
            task.close(actor.id(), WorkItemCloseData { close_reason: "销售售后处理单已作废".into() }, now)?;
            db.work_items().update(&mut task, executor).await?;
        }
    }
    Ok(())
}

/// 采购执行态异常退回销售售后单时，关闭关联的开放直退与补发执行待办。
pub(super) async fn close_procurement_returned_tasks(
    db: &Database,
    case_id: &str,
    actor_id: &str,
    reason: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let close_reason = normalize_required_text(
        reason.to_owned(),
        crate::errors::messages::reverse_flow::CLOSE_REASON_REQUIRED,
        512,
        crate::errors::messages::reverse_flow::CLOSE_REASON_TOO_LONG,
    )?;
    let now = Instant::now();
    for kind in [WorkItemType::PurchaseDirectReturn, WorkItemType::SalesReturnReshipExecution] {
        let tasks = db.work_items().list_open_by_link(kind, "sales_return_case", case_id, executor).await?;
        for mut task in tasks {
            task.close(actor_id, WorkItemCloseData { close_reason: close_reason.clone() }, now)?;
            db.work_items().update(&mut task, executor).await?;
        }
    }
    Ok(())
}

/// 公司仓采购退货单创建后，按明细涉及的全部不同仓库去重扇出仓储出库待办。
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
    let mut warehouse_ids: Vec<String> = Vec::new();
    let mut seen_wh: HashSet<String> = HashSet::new();
    for line in lines {
        if let Some(wh) = line.warehouse_id.as_ref() {
            let id = wh.to_string();
            if seen_wh.insert(id.clone()) {
                warehouse_ids.push(id);
            }
        }
    }

    let mut handlers: Vec<(String, String)> = Vec::new();
    let mut seen_handlers: HashSet<(String, String)> = HashSet::new();
    if warehouse_ids.is_empty() {
        if let Some(pair) = resolve_warehouse_handler(db, None, false, executor).await?
            && seen_handlers.insert(pair.clone())
        {
            handlers.push(pair);
        }
    } else {
        for wh_id in warehouse_ids {
            if let Some(pair) = resolve_warehouse_handler(db, Some(&wh_id), false, executor).await?
                && seen_handlers.insert(pair.clone())
            {
                handlers.push(pair);
            }
        }
    }

    let multi = handlers.len() > 1;
    for (owner_user_id, wh_id) in handlers {
        let responsibility_key = if multi {
            format!("purchase_return_outbound:{}:{wh_id}", return_order.base.id)
        } else {
            format!("purchase_return_outbound:{}", return_order.base.id)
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
            responsibility_key,
        )?
        .with_link("purchase_order", po.base.id.clone())?
        .with_link("purchase_return_order", return_order.base.id.clone())?;
        if let Some(case_id) = return_order.sales_return_case_id.as_ref() {
            task = task.with_link("sales_return_case", case_id.to_string())?;
        }
        db.work_items().create(&task, executor).await?;
    }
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
        task.close(actor.id(), WorkItemCloseData { close_reason: "采购退货单已作废".into() }, now)?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

async fn distinct_delivery_warehouses(
    db: &Database,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    let mut warehouses = Vec::new();
    let mut seen = HashSet::new();
    for line in lines {
        if let Some(delivery_id) = line.source_delivery_id.as_deref()
            && let Some(delivery) = db.deliveries().find_by_id(delivery_id, executor).await?
            && let Some(wh_id) = delivery.warehouse_id
        {
            let id = wh_id.to_string();
            if seen.insert(id.clone()) {
                warehouses.push(id);
            }
        }
    }
    Ok(warehouses)
}

async fn resolve_reship_owners(
    db: &Database,
    order: &SalesOrder,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<Vec<(&'static str, String, String)>> {
    let mut owners: Vec<(&'static str, String, String)> = Vec::new();
    let mut seen: HashSet<(&'static str, String)> = HashSet::new();
    for line in lines {
        let fact_type = parse_fact_type(line.source_fulfillment_fact_type.as_deref())?;
        let candidate = match fact_type {
            FulfillmentFactType::Delivery => {
                let delivery = match line.source_delivery_id.as_deref() {
                    Some(id) => db.deliveries().find_by_id(id, executor).await?,
                    None => None,
                };
                match delivery.as_ref().map(|d| d.delivery_type) {
                    Some(DeliveryType::SupplierDirect) => {
                        if let Some(po_id) = delivery.and_then(|d| d.purchase_order_id)
                            && let Some(po) =
                                db.purchase_orders().find_by_id(po_id.as_ref(), executor).await?
                        {
                            po.owner_user_id.map(|uid| ("role-procurement", uid, po.business_org_unit_id))
                        } else {
                            None
                        }
                    },
                    _ => {
                        let wh_id = delivery.and_then(|d| d.warehouse_id).map(|w| w.to_string());
                        resolve_warehouse_handler(db, wh_id.as_deref(), false, executor)
                            .await?
                            .map(|(uid, _)| ("role-warehouse", uid, order.settlement_party_id.to_string()))
                    },
                }
            },
            FulfillmentFactType::ElectronicDelivery => {
                if let Some(fact_id) = line.source_fulfillment_line_id.as_deref()
                    && let Some(ed) = db.electronic_deliveries().find_by_id(fact_id, executor).await?
                    && let Some(po) =
                        db.purchase_orders().find_by_id(ed.purchase_order_id.as_ref(), executor).await?
                {
                    po.owner_user_id.map(|uid| ("role-procurement", uid, po.business_org_unit_id))
                } else {
                    None
                }
            },
            FulfillmentFactType::ServiceFulfillment => {
                if let Some(fact_id) = line.source_fulfillment_line_id.as_deref()
                    && let Some(sf) = db.service_fulfillments().find_by_id(fact_id, executor).await?
                    && let Some(po) =
                        db.purchase_orders().find_by_id(sf.purchase_order_id.as_ref(), executor).await?
                {
                    po.owner_user_id.map(|uid| ("role-procurement", uid, po.business_org_unit_id))
                } else {
                    None
                }
            },
        };
        if let Some((role, uid, org)) = candidate
            && seen.insert((role, uid.clone()))
        {
            owners.push((role, uid, org));
        }
    }
    Ok(owners)
}
