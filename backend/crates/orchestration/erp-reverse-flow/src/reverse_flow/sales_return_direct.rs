//! 将供应商直退的售后单交给原采购负责人，按同一张售后单登记实收。
use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{PurchaseReturnLineId, PurchaseReturnOrderId, SalesReturnCaseId, WorkItemId};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::{DeliveryType, FulfillmentFactType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_permissions::internal;
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_read_models::purchase_center::change_bounds::shipped_rows;
use erp_returns::dto::ConfirmSalesDirectReturnRequest;
use erp_returns::entity::returns::{
    DirectReturnEvidence, DirectReturnLine, DirectReturnRequest, PurchaseReturnLine, PurchaseReturnLineData,
    PurchaseReturnOrder, PurchaseReturnOrderData, PurchaseReturnStatus, ResolutionMode, ReturnMode,
    ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnCaseUpdate, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::{confirmed_direct_returns, direct_return_command};
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use erp_workflow::entity::work_item::{
    AssignmentSource, WorkItem, WorkItemCloseData, WorkItemData, WorkItemPriority, WorkItemStatus,
    WorkItemType,
};
use erp_workflow::repository::WorkItemExt;
use erp_workflow::repository::prelude::*;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use super::ReturnsProcess;
use super::purchase_return::register_created_purchase_return_document;
use super::sales_return::parse_fact_type;
use crate::{Error, Result, ReverseFlowPorts};

pub(super) async fn assign(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    if case.return_route != ReturnRoute::DirectToSupplier {
        return Ok(());
    }
    if case.resolution_mode != ResolutionMode::ReturnRefund {
        return Err(Error::ValidationError("客户直退供应商须选择退货 / 减量".into()));
    }
    let purchase_id = source_purchase_id(db, case, lines, executor).await?;
    let purchase = db
        .purchase_orders()
        .find_by_id(&purchase_id, executor)
        .await?
        .filter(|order| order.sales_order_id == case.sales_order_id)
        .ok_or_else(|| Error::NotFound("找不到原采购单".into()))?;
    let (_, purchase_lines) = receipt_lines(db, &purchase, lines, executor).await?;
    if purchase_lines.len() > 100 {
        return Err(Error::ValidationError("一张直退售后单最多关联 100 条采购明细，请分单登记".into()));
    }
    let owner = purchase
        .owner_user_id
        .ok_or_else(|| Error::BusinessLogicError("原采购单缺少负责人，请先分配采购负责人".into()))?;
    let task = WorkItem::new_with_responsibility_key(
        WorkItemId::new(next_id()),
        WorkItemData {
            work_item_type: WorkItemType::PurchaseDirectReturn,
            business_object_type: "purchase_order".into(),
            business_object_id: purchase_id,
            subject_version: case.base.version.to_string(),
            owner_role: "role-procurement".into(),
            owner_organization_id: purchase.business_org_unit_id,
            owner_user_id: owner,
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::Normal,
            due_at: None,
            reason_code: None,
            impact_summary: Some(format!("售后处理单 {}", case.return_no)),
        },
        format!("purchase_direct_return:{}", case.base.id),
    )?
    .with_link("sales_order", case.sales_order_id.to_string())?
    .with_link("sales_return_case", case.base.id.clone())?;
    db.work_items().create(&task, executor).await?;
    Ok(())
}

pub(super) async fn close_voided_task(
    db: &Database,
    case: &SalesReturnCase,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    if case.return_route != ReturnRoute::DirectToSupplier {
        return Ok(());
    }
    let tasks = db
        .work_items()
        .list_open_by_link(WorkItemType::PurchaseDirectReturn, "sales_return_case", &case.base.id, executor)
        .await?;
    for mut task in tasks {
        task.close(
            actor.id(),
            WorkItemCloseData { close_reason: "销售售后处理单已作废".into() },
            Instant::now(),
        )?;
        db.work_items().update(&mut task, executor).await?;
    }
    Ok(())
}

impl ReturnsProcess {
    /// 从采购待办确认原售后单全部直退商品已由供应商接收，原子写入凭据、采购退货单和任务结果。
    /// 按原提交标识和凭据重试时返回原退货单。权限、版本、业务来源或可退数量变化时拒绝。
    pub async fn confirm_sales_direct_return(
        &self,
        task_id: &str,
        req: ConfirmSalesDirectReturnRequest,
        actor: &AuditActor,
    ) -> Result<String> {
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let task_id = task_id.to_owned();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { confirm(&db, &rbac, &task_id, &req, &actor, executor).await })
            })
            .await
    }
}

async fn confirm(
    db: &Database,
    rbac: &ReverseFlowPorts,
    task_id: &str,
    input: &ConfirmSalesDirectReturnRequest,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<String> {
    let mut task = db
        .work_items()
        .find_by_id(task_id, executor)
        .await?
        .filter(|task| task.work_item_type == WorkItemType::PurchaseDirectReturn)
        .ok_or_else(|| Error::NotFound("客户直退任务不存在".into()))?;
    let purchase_id = task.business_object_id.clone();
    rbac.identity
        .require(actor, &internal::PURCHASE_RETURN_SOURCE, AccessTarget::record(&purchase_id)?, executor)
        .await?;
    let case_id = task
        .links()
        .iter()
        .find(|link| link.object_type() == "sales_return_case")
        .map(|link| SalesReturnCaseId::new(link.object_id()))
        .ok_or_else(|| Error::Internal("直退任务缺少来源售后单".into()))?;
    let number = format!("PR-{}", input.idempotency_key);
    if let Some(existing) = direct_return_command(db, &number, executor).await? {
        let same = existing.sales_return_case_id.as_ref() == Some(&case_id)
            && existing.purchase_order_id.as_ref() == purchase_id
            && existing.stable.created_by == actor.id()
            && task.completed_by.as_deref() == Some(actor.id())
            && existing
                .direct_return
                .as_ref()
                .is_some_and(|evidence| evidence.request.receipt_reference == input.receipt_reference.trim());
        return if same {
            Ok(existing.base.id)
        } else {
            Err(Error::ConflictError("退货登记提交标识已使用，请刷新后核对结果".into()))
        };
    }
    rbac.identity
        .require(
            actor,
            &internal::WORK_ITEM_EXECUTE,
            AccessTarget::Task { id: task_id.to_owned(), version: input.expected_task_version.clone() },
            executor,
        )
        .await?;
    if task.status != WorkItemStatus::Open || task.base.version.to_string() != input.expected_task_version {
        return Err(Error::ConflictError("直退任务已变更，请刷新后重试".into()));
    }
    let mut case = db
        .sales_return_cases()
        .find_by_id(case_id.as_ref(), executor)
        .await?
        .filter(|case| {
            case.stable.status() == SalesReturnCaseStatus::PendingProcurement
                && case.return_route == ReturnRoute::DirectToSupplier
                && case.resolution_mode == ResolutionMode::ReturnRefund
                && case.base.version.to_string() == task.subject_version
        })
        .ok_or_else(|| Error::ConflictError("原售后处理单已变更，请刷新后核对".into()))?;
    let lines = db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(&case_id), executor).await?;
    if source_purchase_id(db, &case, &lines, executor).await? != purchase_id {
        return Err(Error::ConflictError("售后处理单与原采购单不匹配".into()));
    }

    let mut purchase = db
        .purchase_orders()
        .find_by_id(&purchase_id, executor)
        .await?
        .filter(|purchase| purchase.sales_order_id == case.sales_order_id)
        .ok_or_else(|| Error::NotFound("原采购单不存在".into()))?;
    let mut sales = db
        .sales_orders()
        .find_by_id(case.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("原销售单不存在".into()))?;
    let sales_revision_id = sales
        .stable
        .current_revision_id
        .clone()
        .ok_or_else(|| Error::ConflictError("原销售单没有生效版本".into()))?;
    let (returned_lines, return_items) = receipt_lines(db, &purchase, &lines, executor).await?;
    let request = DirectReturnRequest {
        expected_version: purchase.base.version,
        idempotency_key: input.idempotency_key.clone(),
        reason: "按售后处理单确认供应商收货".into(),
        receipt_reference: input.receipt_reference.trim().to_owned(),
        lines: return_items,
    };
    request.validate()?;

    // 与原直退入口、发货量变化和采购改单竞争同一来源单据。
    sales.advance_procurement_guard(actor.id())?;
    db.sales_orders().update(&mut sales, executor).await?;
    db.purchase_orders().update(&mut purchase, executor).await?;

    let mut order = PurchaseReturnOrder::new(
        PurchaseReturnOrderId::new(next_id()),
        PurchaseReturnOrderData {
            purchase_return_no: number,
            purchase_order_id: purchase_id.clone().into(),
            sales_return_case_id: Some(case_id),
            return_mode: ReturnMode::DirectToSupplier,
        },
        actor.id(),
    )?;
    order.stable.status = PurchaseReturnStatus::Returned;
    for line in &request.lines {
        let line = PurchaseReturnLine::new(
            PurchaseReturnLineId::new(next_id()),
            PurchaseReturnLineData {
                purchase_return_order_id: order.base.id.clone().into(),
                purchase_order_revision_line_id: line.purchase_line_id.clone().into(),
                return_quantity: line.quantity,
                warehouse_id: None,
            },
        )?;
        db.purchase_return_lines().create(&line, executor).await?;
    }
    order.direct_return = Some(DirectReturnEvidence {
        request,
        sales_revision_id: sales_revision_id.to_string(),
        returned_lines,
    });
    register_created_purchase_return_document(db, rbac, &order, actor, executor).await?;
    db.purchase_return_orders().create(&order, executor).await?;

    case.update(
        SalesReturnCaseUpdate { status: Some(SalesReturnCaseStatus::PendingFinance), ..Default::default() },
        actor.id(),
    )?;
    db.sales_return_cases().update(&mut case, executor).await?;
    task.complete_by_domain_command(actor.id(), Instant::now())?;
    db.work_items().update(&mut task, executor).await?;

    sync_return_finance(db, rbac.finance_responsibility.as_ref(), &purchase_id, executor).await?;
    let audit = actor.clone().resource_log(
        "purchase_return_order.confirm_direct",
        "purchase_return_order",
        order.base.id.clone(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(order.base.id)
}

async fn source_purchase_id(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<String> {
    let mut purchase = None;
    for line in lines {
        if parse_fact_type(line.source_fulfillment_fact_type.as_deref())? != FulfillmentFactType::Delivery {
            return Err(Error::ValidationError("客户直退须关联供应商直发批次".into()));
        }
        let source = line
            .source_delivery_id
            .as_deref()
            .ok_or_else(|| Error::ValidationError("客户直退须选择原发货批次".into()))?;
        let delivery = db
            .deliveries()
            .find_by_id(source, executor)
            .await?
            .filter(|delivery| {
                delivery.delivery_type == DeliveryType::SupplierDirect
                    && delivery.sales_order_id == case.sales_order_id
            })
            .ok_or_else(|| Error::ValidationError("客户直退须关联本单的供应商直发批次".into()))?;
        let fact_id = line
            .source_fulfillment_line_id
            .as_deref()
            .ok_or_else(|| Error::ValidationError("客户直退须选择原发货明细".into()))?;
        let fact = db
            .delivery_lines()
            .find_by_id(fact_id, executor)
            .await?
            .ok_or_else(|| Error::ValidationError("原发货明细不存在".into()))?;
        let shipped = delivery.acceptance_quantity(&fact, &case.sales_order_id, &line.sales_order_line_id)?;
        if line.requested_quantity > shipped {
            return Err(Error::ValidationError("申请退回量超过原发货批次的有效发货量".into()));
        }
        let current = delivery
            .purchase_order_id
            .ok_or_else(|| Error::ValidationError("原发货批次缺少采购来源".into()))?;
        if purchase.as_ref().is_some_and(|previous| previous != &current) {
            return Err(Error::ValidationError("请按原采购单分别登记客户直退".into()));
        }
        purchase = Some(current);
    }
    purchase.map(|id| id.to_string()).ok_or_else(|| Error::ValidationError("客户直退缺少明细".into()))
}

type ReceiptLines = (Vec<(String, Quantity)>, Vec<DirectReturnLine>);

async fn receipt_lines(
    db: &Database,
    purchase: &PurchaseOrder,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<ReceiptLines> {
    let revision = purchase.revision_id_for_change()?;
    let purchase_lines =
        db.purchase_order_revision_lines().find_lines_by_revision_ids(&[revision], executor).await?;
    let zero = Quantity::from_str("0")?.to_decimal();
    let mut available = HashMap::new();
    for (line, quantity) in shipped_rows(db, purchase, executor).await? {
        *available.entry(line).or_insert(zero) += quantity.to_decimal();
    }
    for order in confirmed_direct_returns(db, &purchase.base.id, executor).await? {
        if let Some(evidence) = order.direct_return {
            for (line, quantity) in evidence.returned_lines {
                *available.entry(line).or_insert(zero) -= quantity.to_decimal();
            }
        }
    }
    let mut quantities = BTreeMap::new();
    for line in lines {
        *quantities.entry(line.sales_order_line_id.to_string()).or_insert(zero) +=
            line.requested_quantity.to_decimal();
    }

    let mut returned = Vec::with_capacity(quantities.len());
    let mut items = Vec::with_capacity(quantities.len());
    for (sales_line, total) in quantities {
        if total > available.get(&sales_line).copied().unwrap_or_default() {
            return Err(Error::ConflictError("申请退回量超过原采购已发货且尚未退回的数量".into()));
        }
        let mut candidates = purchase_lines
            .iter()
            .filter(|line| line.sales_order_line_id.as_ref().is_some_and(|id| id.as_ref() == sales_line));
        let purchase_line = candidates
            .next()
            .filter(|_| candidates.next().is_none())
            .ok_or_else(|| Error::ConflictError("无法定位唯一的当前采购明细，请核对原采购单".into()))?;
        let quantity = Quantity::try_from(total)?;
        items.push(DirectReturnLine { purchase_line_id: purchase_line.base.id.clone(), quantity });
        returned.push((sales_line, quantity));
    }
    Ok((returned, items))
}
