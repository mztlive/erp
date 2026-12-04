//! 按原事务阶段顺序落地供给计划，所有读写使用调用方 Executor。

use erp_procurement::entity::purchase_order::{BasisGroup, SourcingDraftPlan};
use erp_sales::entity::sales_order::SalesOrder;
use erp_workflow::entity::work_item::WorkItem;
use mongodb::Database;

use super::access::authorize_planned_orders;
use super::{
    CREATE_SOURCING_ACTION, CREATE_SOURCING_ITEM_PREFIX, CreateBasisCommand, CreateFromSourcingApplyInput,
    CreatePurchaseOrderFromBasisRequest, CreatePurchaseOrderLineRequest, CreatePurchaseOrderResult,
    CreatePurchaseOrdersFromSourcingResult, Error, Executor, ExistingStockReservationResult,
    PurchaseCommandReceipt, PurchaseCreationEventSequence, Result, SalesOrderExt, SourcingEventSequencePlan,
    SourcingOrderReceipt, SourcingPlan, SourcingReceipt, VerifiedBasisInput, WorkItemExt,
    basis_groups_and_facts, basis_id_for, create_stock_delivery_drafts, load_effective_sales_order,
    load_owned_open_procurement_task, map_sourcing_plan_error, persist_basis_draft,
    persist_stock_allocations, replay_sourcing, sales_order_basis_fact, sourcing_groups_for_order,
    sourcing_work_item_status, stock_basis_groups_for_order, sync_procurement_tasks_for_sales_order,
    validate_requested_quantities, write_sourcing_receipt,
};
use crate::procure_to_pay::PurchaseOrderPorts;

// 按任务、计划、guard、库存、采购和收据的原顺序执行事务内命令。
//
// `input` 为已规范化请求、授权、审计和幂等上下文；`executor` 为本次事务的原执行器。返回首次执行或事务内幂等回放结果。
//
// 首个任务、计划、版本、库存、采购、审批或持久化错误原样传播。
pub(super) async fn create_from_sourcing_apply(
    db: &Database,
    ports: &PurchaseOrderPorts,
    input: CreateFromSourcingApplyInput<'_>,
    executor: &mut dyn Executor,
) -> Result<CreatePurchaseOrdersFromSourcingResult> {
    let replay = super::SourcingTransactionInput {
        req: input.req,
        sales_order_id: input.sales_order_id,
        receipt_identity: input.receipt_identity,
        request_fingerprint: input.request_fingerprint,
        actor: input.actor,
    };
    if let Some(result) = replay_sourcing(db, input.rbac, replay, executor).await? {
        return Ok(result);
    }

    let (task, order, plan, sequences) = prepare_plan(db, &input, executor).await?;
    authorize_planned_orders(db, ports, &input, &order, &plan, executor).await?;

    let stock_reservations = reserve_stock(db, ports, &input, &task, &order, &plan, executor).await?;
    let writes = SourcingWriteContext { db, ports, input: &input };
    let orders = writes.create_orders(&task, &order, &plan, sequences, executor).await?;
    writes.finish_sourcing(&order, orders, stock_reservations, sequences, executor).await
}

// guard 前形成计划，再按原顺序推进一次销售单供给 guard。
async fn prepare_plan(
    db: &Database,
    input: &CreateFromSourcingApplyInput<'_>,
    executor: &mut dyn Executor,
) -> Result<(WorkItem, SalesOrder, SourcingPlan, SourcingEventSequencePlan)> {
    let task = load_owned_open_procurement_task(
        db,
        input.rbac,
        &input.req.work_item_id,
        input.sales_order_id,
        input.actor,
        executor,
    )
    .await?;
    let mut order = load_effective_sales_order(db, input.sales_order_id, executor).await?;

    let (groups, stock_groups) = sourcing_groups_for_order(
        &crate::coverage::DatabaseCoverageSource::new(db),
        db,
        &order,
        task.responsibility_scope_ids(),
        executor,
    )
    .await?;
    let plan = SourcingPlan::plan(
        &sales_order_basis_fact(&order),
        &groups,
        &stock_groups,
        &input.req.work_item_id,
        input.assignments,
    )
    .map_err(map_sourcing_plan_error)?;
    let sequences = SourcingEventSequencePlan::new(plan.purchase_plans().len())?;

    order.advance_procurement_guard(input.actor.id())?;
    db.sales_orders().update(&mut order, executor).await?;
    Ok((task, order, plan, sequences))
}

// guard 后重新取库存依据，预占并生成仓发草稿，再返回实际登记的结果。
async fn reserve_stock(
    db: &Database,
    ports: &PurchaseOrderPorts,
    input: &CreateFromSourcingApplyInput<'_>,
    task: &WorkItem,
    order: &SalesOrder,
    plan: &SourcingPlan,
    executor: &mut dyn Executor,
) -> Result<Vec<ExistingStockReservationResult>> {
    let latest_stock_groups = stock_basis_groups_for_order(
        &crate::coverage::DatabaseCoverageSource::new(db),
        db,
        order,
        task.responsibility_scope_ids(),
        executor,
    )
    .await?;
    plan.validate_against_latest_stock(&latest_stock_groups).map_err(map_sourcing_plan_error)?;

    let persisted = persist_stock_allocations(
        db,
        plan.stock_plans(),
        &latest_stock_groups,
        input.sales_order_id,
        input.receipt_identity.receipt_id(),
        input.request_fingerprint,
        executor,
    )
    .await?;

    create_stock_delivery_drafts(db, ports, input.sales_order_id, &persisted, executor).await?;
    Ok(persisted.into_iter().map(|allocation| allocation.result).collect())
}

// 构造单张采购命令的收据，再沿原 Executor 登记草稿、冻结和审批。
async fn persist_order(
    db: &Database,
    ports: &PurchaseOrderPorts,
    input: &CreateFromSourcingApplyInput<'_>,
    verified: &VerifiedBasisInput<'_>,
    plan: &SourcingDraftPlan,
    audit_event_sequence: PurchaseCreationEventSequence,
    executor: &mut dyn Executor,
) -> Result<CreatePurchaseOrderResult> {
    let basis_id = basis_id_for(
        &sales_order_basis_fact(verified.sales_order),
        verified.group,
        &input.req.work_item_id,
        plan.target_warehouse_id.as_ref(),
    );
    let item_req = item_request(input, verified.group, plan, &basis_id);
    let identity = PurchaseCommandReceipt::<SourcingReceipt>::identity(
        CREATE_SOURCING_ITEM_PREFIX,
        input.actor.id(),
        CREATE_SOURCING_ACTION,
        Some(basis_id.as_str()),
        &input.req.idempotency_key,
    )?;

    let command = CreateBasisCommand {
        sales_order_id: input.sales_order_id,
        req: &item_req,
        requested_lines: &plan.requested_lines,
        receipt_identity: &identity,
        audit_command_id: input.receipt_identity.receipt_id(),
        audit_event_sequence,
        request_fingerprint: input.request_fingerprint,
        actor: input.actor,
    };
    persist_basis_draft(db, ports, input.rbac, verified, &command, executor).await
}

// 按原字段和行顺序组装单张采购请求，不改变规范化或首错处理。
fn item_request(
    input: &CreateFromSourcingApplyInput<'_>,
    latest: &BasisGroup,
    plan: &SourcingDraftPlan,
    basis_id: &str,
) -> CreatePurchaseOrderFromBasisRequest {
    CreatePurchaseOrderFromBasisRequest {
        work_item_id: input.req.work_item_id.clone(),
        basis_id: basis_id.to_string(),
        purchase_type: latest.scope.purchase_type,
        payment_term_code: latest.scope.payment_term_code.clone(),
        target_warehouse_id: plan.target_warehouse_id.as_ref().map(ToString::to_string),
        lines: plan
            .requested_lines
            .iter()
            .map(|line| CreatePurchaseOrderLineRequest {
                sales_order_line_id: line.sales_order_line_id.clone(),
                quantity: line.quantity.to_string(),
                expected_delivery_date: line.expected_delivery_date.to_string(),
                delivery_allocations: line.delivery_allocations.clone(),
            })
            .collect(),
        idempotency_key: input.req.idempotency_key.clone(),
    }
}

/// 同一选源命令的数据库、应用能力与已核验请求；阶段间不重建身份或授权来源。
struct SourcingWriteContext<'a, 'input> {
    db: &'a Database,
    ports: &'a PurchaseOrderPorts,
    input: &'a CreateFromSourcingApplyInput<'input>,
}

impl SourcingWriteContext<'_, '_> {
    // 库存写入后重新取采购依据，逐单保留数量复验及完整持久化顺序。
    async fn create_orders(
        &self,
        task: &WorkItem,
        order: &SalesOrder,
        plan: &SourcingPlan,
        sequences: SourcingEventSequencePlan,
        executor: &mut dyn Executor,
    ) -> Result<Vec<CreatePurchaseOrderResult>> {
        let db = self.db;
        let ports = self.ports;
        let input = self.input;
        let (latest_groups, latest_facts) = basis_groups_and_facts(
            &crate::coverage::DatabaseCoverageSource::new(db),
            db,
            order,
            task.responsibility_scope_ids(),
            executor,
        )
        .await?;
        let verified_groups =
            plan.validate_against_latest_sourcing(&latest_groups).map_err(map_sourcing_plan_error)?;

        let mut orders = Vec::with_capacity(plan.purchase_plans().len());
        for ((draft, latest), sequence) in
            plan.purchase_plans().iter().zip(&verified_groups).zip(sequences.orders())
        {
            let selected_lines = validate_requested_quantities(&draft.requested_lines, latest)?;
            let verified = VerifiedBasisInput {
                sales_order: order,
                group: latest,
                selected_lines: &selected_lines,
                facts: &latest_facts,
            };

            orders.push(persist_order(db, ports, input, &verified, draft, sequence?, executor).await?);
        }
        Ok(orders)
    }

    // 完成任务同步后读取最终状态、登记命令收据，并返回同一份实际写入结果。
    async fn finish_sourcing(
        &self,
        sales_order: &SalesOrder,
        orders: Vec<CreatePurchaseOrderResult>,
        stock_reservations: Vec<ExistingStockReservationResult>,
        sequences: SourcingEventSequencePlan,
        executor: &mut dyn Executor,
    ) -> Result<CreatePurchaseOrdersFromSourcingResult> {
        let db = self.db;
        let ports = self.ports;
        let input = self.input;
        sync_procurement_tasks_for_sales_order(
            db,
            ports.finance_responsibility.as_ref(),
            input.sales_order_id,
            executor,
        )
        .await?;

        let status = db
            .work_items()
            .find_by_id(&input.req.work_item_id, executor)
            .await?
            .ok_or_else(|| {
                Error::ConflictError(crate::errors::messages::procure_to_pay::TASK_NOT_FOUND.to_string())
            })?
            .status;
        let frozen_status = sourcing_work_item_status(status)?;
        let response_status = frozen_status.as_str().to_string();

        let receipt = SourcingReceipt {
            orders: orders
                .iter()
                .map(|order| SourcingOrderReceipt {
                    purchase_order_id: order.purchase_order_id.clone(),
                    purchase_no: order.purchase_no.clone(),
                    lock_version: order.lock_version,
                })
                .collect(),
            stock_reservations: stock_reservations.clone(),
            work_item_status: frozen_status,
        };
        write_sourcing_receipt(db, input, sales_order, &receipt, sequences.main(), executor).await?;

        Ok(CreatePurchaseOrdersFromSourcingResult {
            orders,
            stock_reservations,
            work_item_status: response_status,
            replayed: false,
            reference: input.sales_order_id.to_string(),
        })
    }
}
