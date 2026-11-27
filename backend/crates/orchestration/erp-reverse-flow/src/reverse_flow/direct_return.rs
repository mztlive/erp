//! 已生效销售减量的客户直退登记：原发货保留，数量凭据与双向退货单原子追加。
use std::str::FromStr;

use application_core::AuditActor;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_core::common::time::Instant;
use erp_core::ids::{
    DeliveryId, PurchaseReturnLineId, PurchaseReturnOrderId, SalesReturnCaseId, SalesReturnLineId,
};
use erp_core::money::{Quantity, Rate};
use erp_finance::entity::cost::CostStage;
use erp_finance::repository::PayableExt;
use erp_finance::repository::prelude::*;
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::AccessTarget;
use erp_permissions::internal;
use erp_procure_to_pay::procure_to_pay::return_finance::sync_return_finance;
use erp_procurement::entity::purchase_order::{PurchaseOrder, ReturnSettlementDecision};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::{find_open_for_purchase, purchase_source_updates};
use erp_read_models::purchase_center::direct_return::{DirectReturnPlan, direct_return_plan};
use erp_returns::entity::returns::{
    CaseType, DirectReturnEvidence, DirectReturnRequest, PurchaseReturnLine, PurchaseReturnLineData,
    PurchaseReturnOrder, PurchaseReturnOrderData, PurchaseReturnStatus, ResolutionMode, ReturnMode,
    ReturnRoute, SalesReturnCase, SalesReturnCaseData, SalesReturnCaseStatus, SalesReturnLine,
    SalesReturnLineData, SupplierRefundStatus,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::{direct_return_command, purchase_settlements};
use erp_sales::repository::SalesOrderExt;
use erp_workflow::WorkItemType;
use erp_workflow::repository::WorkItemExt;
use erp_workflow::repository::prelude::*;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};

use super::ReturnsProcess;
use super::purchase_return::register_created_purchase_return_document;
use super::sales_return::register_created_sales_return_document;
use crate::{Error, Result, ReverseFlowPorts};

impl ReturnsProcess {
    /// 保存采购确认的剩余款项方案并原子交接财务任务。
    ///
    /// `id` 为采购身份；`actor` 为采购经办人。已有开放任务复用，不登记资金或票据。无权修改采购、责任配置缺失或并发冲突时拒绝。
    pub async fn reconcile_return_finance(
        &self,
        id: &str,
        decision: ReturnSettlementDecision,
        actor: &AuditActor,
    ) -> Result<()> {
        let db = self.db.clone();
        let rbac = self.rbac.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &internal::PURCHASE_RETURN_SOURCE,
                            AccessTarget::record(&id)?,
                            executor,
                        )
                        .await?;

                    let mut order = db
                        .purchase_orders()
                        .find_by_id(&id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("采购单不存在".into()))?;
                    if !save_settlement_decision(&db, &order, &decision, executor).await? {
                        return Ok(());
                    }

                    db.purchase_orders().update(&mut order, executor).await?;
                    sync_return_finance(&db, rbac.finance_responsibility.as_ref(), &id, executor).await?;

                    let log = actor.resource_log("purchase_return_finance.sync", "purchase_order", id)?;
                    persist_log(&db, &log, executor).await?;
                    Ok(())
                })
            })
            .await
    }

    /// 采购经办核实客户直接退给供应商后，按原采购版本和实际数量写入退回凭据，保留采购依据待办至改单生效。
    /// 按原幂等键和相同载荷查证时返回稳定退货身份，不追加事实；无采购写资格、同键异载荷、版本过期、超量或缺收货依据时拒绝。
    pub async fn confirm_direct_return(
        &self,
        id: &str,
        req: DirectReturnRequest,
        actor: &AuditActor,
    ) -> Result<String> {
        req.validate()?;
        let id = id.to_owned();
        let actor = actor.clone();
        let db = self.db.clone();
        let rbac = self.rbac.clone();

        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    rbac.identity
                        .require(
                            &actor,
                            &internal::PURCHASE_RETURN_SOURCE,
                            AccessTarget::record(&id)?,
                            executor,
                        )
                        .await?;

                    let order = db
                        .purchase_orders()
                        .find_by_id(&id, executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("采购单不存在".into()))?;

                    let number = format!("PR-{}", req.idempotency_key);
                    if let Some(existing) = direct_return_command(&db, &number, executor).await? {
                        ensure_replay(&existing, &id, &req, &actor)?;
                        return Ok(existing.base.id);
                    }
                    let pending =
                        db.work_items().list_active_by_object("purchase_order", &id, executor).await?;
                    if pending.iter().any(|task| task.work_item_type == WorkItemType::PurchaseDirectReturn) {
                        return Err(Error::ConflictError(
                            "本采购有待核实的售后直退，请从客户直退确认待办办理".into(),
                        ));
                    }

                    let plan = prepare(&db, &order, &req, &actor, executor).await?;
                    let sales = db
                        .sales_orders()
                        .find_by_id(order.sales_order_id.as_ref(), executor)
                        .await?
                        .ok_or_else(|| Error::NotFound("来源销售单不存在".into()))?;
                    let (return_order, sales_case) = build_heads(&order, &req, &plan, &actor, number)?;

                    register_direct_return_documents(
                        &db,
                        &rbac,
                        &return_order,
                        &sales_case,
                        sales.settlement_party_id.as_ref(),
                        &actor,
                        executor,
                    )
                    .await?;
                    persist(
                        &db,
                        DirectReturnPersistRefs {
                            purchase_order: &order,
                            order: &return_order,
                            case: &sales_case,
                        },
                        &plan,
                        &req,
                        &actor,
                        executor,
                    )
                    .await?;

                    sync_return_finance(&db, rbac.finance_responsibility.as_ref(), &id, executor).await?;
                    Ok(return_order.base.id)
                })
            })
            .await
    }
}

// 按销售退货、采购退货的原顺序注册同一退回凭据的两份单据。
async fn register_direct_return_documents(
    db: &Database,
    rbac: &ReverseFlowPorts,
    return_order: &PurchaseReturnOrder,
    sales_case: &SalesReturnCase,
    responsible_org_id: &str,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    register_created_sales_return_document(db, rbac, sales_case, actor, responsible_org_id, executor).await?;
    register_created_purchase_return_document(db, rbac, return_order, actor, responsible_org_id, executor)
        .await?;
    Ok(())
}

fn ensure_replay(
    existing: &PurchaseReturnOrder,
    order_id: &str,
    req: &DirectReturnRequest,
    actor: &AuditActor,
) -> Result<()> {
    if existing.purchase_order_id.as_ref() != order_id
        || existing.stable.created_by != actor.id()
        || existing.direct_return.as_ref().map(|e| &e.request) != Some(req)
    {
        return Err(Error::ConflictError("本次操作编号已用于其他退货内容，请核对原退货记录".into()));
    }
    Ok(())
}

async fn prepare(
    db: &Database,
    order: &PurchaseOrder,
    req: &DirectReturnRequest,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<DirectReturnPlan> {
    order.revision_id_for_change()?;
    if order.base.version != req.expected_version {
        return Err(Error::ConflictError("采购版本已变化，请刷新后重新核对退货".into()));
    }

    let update = find_open_for_purchase(db, &order.base.id, executor)
        .await?
        .ok_or_else(|| Error::ConflictError("本采购没有待处理的销售依据更新".into()))?;
    let plan = direct_return_plan(db, order, executor).await?;
    if update.sales_order_revision_id != plan.sales_revision_id {
        return Err(Error::ConflictError("销售已再次变更，请刷新采购依据".into()));
    }
    let limits =
        plan.lines.iter().map(|l| (l.purchase_line_id.as_str(), l.max_direct_return)).collect::<Vec<_>>();
    req.check_limits(&limits)?;

    // 与销售变更和采购改单共同竞争来源销售 guard，防止并发超退。
    let mut sales = db
        .sales_orders()
        .find_by_id(order.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("来源销售单不存在".into()))?;
    sales.advance_procurement_guard(actor.id())?;
    db.sales_orders().update(&mut sales, executor).await?;
    let mut guarded_order = order.clone();
    db.purchase_orders().update(&mut guarded_order, executor).await?;
    Ok(plan)
}

fn build_heads(
    order: &PurchaseOrder,
    req: &DirectReturnRequest,
    plan: &DirectReturnPlan,
    actor: &AuditActor,
    number: String,
) -> Result<(PurchaseReturnOrder, SalesReturnCase)> {
    let case_id = SalesReturnCaseId::new(next_id());
    let mut sales_case = SalesReturnCase::new(
        case_id.clone(),
        SalesReturnCaseData {
            return_no: format!("SR-{}", req.idempotency_key),
            sales_order_id: order.sales_order_id.clone(),
            acceptance_id: None,
            case_type: CaseType::Return,
            resolution_mode: ResolutionMode::ReturnRefund,
            reason: req.reason.clone(),
            discovered_at: Instant::now(),
            return_route: ReturnRoute::DirectToSupplier,
            evidence_attachment_ids: Vec::new(),
        },
        actor.id(),
    )?;
    sales_case.stable.status = SalesReturnCaseStatus::PendingFinance;

    let mut purchase = PurchaseReturnOrder::new(
        PurchaseReturnOrderId::new(next_id()),
        PurchaseReturnOrderData {
            purchase_return_no: number,
            purchase_order_id: order.base.id.clone().into(),
            sales_return_case_id: Some(case_id),
            return_mode: ReturnMode::DirectToSupplier,
        },
        actor.id(),
    )?;
    purchase.stable.status = PurchaseReturnStatus::Returned;

    let returned_lines = req
        .lines
        .iter()
        .map(|r| {
            let line = plan
                .lines
                .iter()
                .find(|l| l.purchase_line_id == r.purchase_line_id)
                .ok_or_else(|| Error::ValidationError("退货行不属于当前采购".into()))?;
            Ok((line.sales_line_id.clone(), r.quantity))
        })
        .collect::<Result<Vec<_>>>()?;
    purchase.direct_return = Some(DirectReturnEvidence {
        request: req.clone(),
        sales_revision_id: plan.sales_revision_id.clone(),
        returned_lines,
    });
    Ok((purchase, sales_case))
}

struct DirectReturnPersistRefs<'a> {
    purchase_order: &'a PurchaseOrder,
    order: &'a PurchaseReturnOrder,
    case: &'a SalesReturnCase,
}

async fn persist(
    db: &Database,
    refs: DirectReturnPersistRefs<'_>,
    plan: &DirectReturnPlan,
    req: &DirectReturnRequest,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let DirectReturnPersistRefs { purchase_order, order, case } = refs;
    db.sales_return_cases().create(case, executor).await?;
    db.purchase_return_orders().create(order, executor).await?;

    // 解析该采购单的非补发供应商直发发货行，填充 SalesReturnLine 来源事实字段，防止重复退货绕过批次数量守卫。
    let direct_delivery_ids: Vec<DeliveryId> = db
        .fulfillment()
        .list_acceptance_eligible_deliveries(&case.sales_order_id, executor)
        .await?
        .into_iter()
        .filter(|d| {
            d.reship_return_case_id.is_none()
                && d.purchase_order_id.as_ref().map(AsRef::as_ref) == Some(purchase_order.base.id.as_str())
        })
        .map(|d| DeliveryId::new(d.base.id))
        .collect();
    let delivery_lines =
        db.fulfillment().delivery_lines_by_delivery_ids(&direct_delivery_ids, executor).await?;
    let now = Instant::now();

    for requested in &req.lines {
        let option = plan
            .lines
            .iter()
            .find(|l| l.purchase_line_id == requested.purchase_line_id)
            .ok_or_else(|| Error::ValidationError("退货行不属于当前采购".into()))?;
        let matching_delivery_line =
            delivery_lines.iter().find(|dl| dl.sales_order_line_id.as_ref() == option.sales_line_id);
        let (fact_type, fact_line_id, delivery_id) = match matching_delivery_line {
            Some(dl) => {
                (Some("DELIVERY".to_string()), Some(dl.base.id.clone()), Some(dl.delivery_id.to_string()))
            },
            None => (None, None, None),
        };
        let sales_line = SalesReturnLine::new(
            SalesReturnLineId::new(next_id()),
            SalesReturnLineData {
                sales_return_case_id: case.base.id.clone().into(),
                sales_order_line_id: option.sales_line_id.clone().into(),
                source_fulfillment_fact_type: fact_type,
                source_fulfillment_line_id: fact_line_id,
                source_delivery_id: delivery_id,
                requested_quantity: requested.quantity,
                received_quantity: Some(requested.quantity),
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: Quantity::from_str("0").expect("字面量 0 必然合法"),
            },
        )?;
        let purchase_line = PurchaseReturnLine::new(
            PurchaseReturnLineId::new(next_id()),
            PurchaseReturnLineData {
                purchase_return_order_id: order.base.id.clone().into(),
                purchase_order_revision_line_id: requested.purchase_line_id.clone().into(),
                return_quantity: requested.quantity,
                warehouse_id: None,
            },
        )?;
        db.sales_return_lines().create(&sales_line, executor).await?;
        db.purchase_return_lines().create(&purchase_line, executor).await?;

        if let Some(po_rev_line) =
            db.purchase_order_revision_lines().find_by_id(&requested.purchase_line_id, executor).await?
            && let Some(unit_cost) = po_rev_line.unit_cost_gross
        {
            let rate = po_rev_line.input_tax_rate.unwrap_or_else(|| Rate::from_str("0").expect("零税率合法"));
            super::return_cost::record_return_or_reship_cost(
                db,
                CostStage::Reduction,
                Some(purchase_order.supplier_id.clone()),
                &case.sales_order_id,
                po_rev_line.sales_order_line_id.as_ref(),
                unit_cost,
                requested.quantity,
                rate,
                now,
                "purchase_direct_return",
                &order.base.id,
                &purchase_line.base.id,
                Some(format!("采购直退成本冲减（{}）", order.purchase_return_no)),
                executor,
            )
            .await?;
        }
    }

    let audit = actor.clone().resource_log(
        "purchase_return_order.confirm_direct",
        "purchase_return_order",
        order.base.id.clone(),
    )?;
    persist_log(db, &audit, executor).await?;
    Ok(())
}

async fn save_settlement_decision(
    db: &Database,
    order: &PurchaseOrder,
    decision: &ReturnSettlementDecision,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let mut update = find_open_for_purchase(db, &order.base.id, executor)
        .await?
        .ok_or_else(|| Error::ConflictError("采购依据更新已经结束".into()))?;
    if let Some(existing) = &update.return_settlement {
        if existing == decision {
            return Ok(false);
        }
        if existing.idempotency_key == decision.idempotency_key
            || update
                .return_settlement_history
                .iter()
                .any(|row| row.idempotency_key == decision.idempotency_key)
        {
            return Err(Error::ConflictError("本次操作编号已用于其他款项处理方案，请刷新后重新核对".into()));
        }
        if purchase_settlements(db, &order.base.id, executor)
            .await?
            .iter()
            .any(|row| row.status == SupplierRefundStatus::InApproval)
        {
            return Err(Error::ConflictError(
                "财务仍有款项在审批中，请由经办人撤回后再修改剩余款项方案".into(),
            ));
        }
    }

    let plan = direct_return_plan(db, order, executor).await?;
    if !plan.pending_settlement || plan.lines.iter().any(|line| !line.required_return.to_decimal().is_zero())
    {
        return Err(Error::ConflictError("请先确认供应商已收到本次应退货物".into()));
    }

    let account = db
        .payable_accounts()
        .find_by_purchase_order(&order.base.id.clone().into(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("采购应付不存在".into()))?;
    let excess = ReturnSettlementDecision::excess(account.settled_total, plan.target_gross);
    decision.validate(&plan.sales_revision_id, plan.target_gross, excess)?;

    if let Some(previous) = update.return_settlement.replace(decision.clone()) {
        update.return_settlement_history.push(previous);
    }
    purchase_source_updates(db).update(&mut update, executor).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::AccountKind;
    use erp_core::ids::PurchaseOrderId;
    use erp_core::money::Quantity;
    use erp_returns::entity::returns::DirectReturnLine;

    use super::*;
    #[test]
    fn replay_checks_original_actor_order_and_entire_receipt_payload() {
        let actor = AuditActor::new("buyer".into(), "采购".into(), AccountKind::Admin);
        let req = DirectReturnRequest {
            expected_version: 1,
            idempotency_key: "12345678-1234-1234-1234-123456789abc".into(),
            reason: "销售减量".into(),
            receipt_reference: "收货回单".into(),
            lines: vec![DirectReturnLine {
                purchase_line_id: "line".into(),
                quantity: Quantity::from_str("27").unwrap(),
            }],
        };
        let mut order = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("return"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po"),
                sales_return_case_id: None,
                return_mode: ReturnMode::DirectToSupplier,
            },
            actor.id(),
        )
        .unwrap();
        order.direct_return = Some(DirectReturnEvidence {
            request: req.clone(),
            sales_revision_id: "sr2".into(),
            returned_lines: vec![],
        });

        ensure_replay(&order, "po", &req, &actor).unwrap();
        order.stable.status = PurchaseReturnStatus::Completed;
        ensure_replay(&order, "po", &req, &actor).unwrap();

        assert!(ensure_replay(&order, "other", &req, &actor).is_err());
        let other = AuditActor::new("other".into(), "他人".into(), AccountKind::Admin);
        assert!(ensure_replay(&order, "po", &req, &other).is_err());

        let mut changed = req.clone();
        changed.receipt_reference = "另一回单".into();
        assert!(ensure_replay(&order, "po", &changed, &actor).is_err());
        changed = req.clone();
        changed.lines[0].quantity = Quantity::from_str("20").unwrap();
        assert!(ensure_replay(&order, "po", &changed, &actor).is_err());
        changed = req;
        changed.expected_version = 2;
        assert!(ensure_replay(&order, "po", &changed, &actor).is_err());
    }
}
