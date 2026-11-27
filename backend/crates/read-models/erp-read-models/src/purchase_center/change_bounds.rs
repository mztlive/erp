//! 采购改单逐行数量范围的事实装配（第一期 §6.3“实物与服务采购改单执行规则”）。
//!
//! 净履约数量 = 跨版本累计合格入库 + 本采购供应商直发已发货 + 已确认且未失败的
//! 电子交付和服务履约 − 已核实客户直退。可填上限由销售当前覆盖与本采购受影响原因确定。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{
    PurchaseOrderId, PurchaseOrderRevisionId, PurchaseReturnOrderId, SalesOrderId, SalesOrderLineId,
    SalesReturnCaseId,
};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::electronic_delivery::FulfillmentResult;
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::{
    ChangeQuantityBound, PurchaseLineType, PurchaseOrder, PurchaseOrderRevisionLine,
    build_change_quantity_bounds, rollup_by_stable_key,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::prelude::*;
use erp_returns::entity::returns::{
    ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine, net_fulfilled,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::{confirmed_direct_returns, returned_warehouse_returns};
use erp_returns::repository::prelude::*;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::source_impact::{PurchaseSourceState, load_purchase_source_state};
use crate::{Error, Result};

/// 采购改单所需的销售覆盖状态与逐行数量范围。
pub struct ChangeQuantityFacts {
    /// 销售当前覆盖与受影响状态。
    pub state: PurchaseSourceState,
    /// 采购当前生效版本全部行。
    pub base_lines: Vec<PurchaseOrderRevisionLine>,
    /// 采购当前生效版本商品行的数量范围。
    pub bounds: Vec<ChangeQuantityBound>,
}

/// 为采购变更数量边界取数时，读取采购当前生效版本商品行的改单数量范围。
///
/// # 参数
/// * `order` - 已证明可见的已生效采购单
/// * `executor` - 调用方执行器；生效事务内必须传入同一会话
///
/// # 返回
/// 返回销售覆盖状态与按采购行号排列的数量范围。
///
/// # 错误
/// 来源销售或当前版本缺失、覆盖事实不一致或仓储失败时返回错误。
pub async fn load_change_quantity_facts(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<ChangeQuantityFacts> {
    let sales = db
        .sales_orders()
        .find_by_id(order.sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(|| Error::NotFound("来源销售单不存在".into()))?;
    let state = load_purchase_source_state(db, &sales, executor).await?;

    let current = order
        .stable
        .current_revision_id
        .as_deref()
        .ok_or_else(|| Error::BusinessLogicError("采购单尚未生效，不能改单".into()))?;
    let base_lines =
        db.purchase_order().list_revision_lines(&PurchaseOrderRevisionId::new(current), executor).await?;
    let fulfilled = load_purchase_fulfilled_quantities(db, order, executor).await?;

    let bounds = build_change_quantity_bounds(
        &base_lines,
        &state.coverage,
        state.impact_of(&order.base.id),
        &fulfilled,
    )
    .map_err(Error::Logic)?;
    Ok(ChangeQuantityFacts { state, base_lines, bounds })
}

/// 读取采购变更数量边界时，汇总本采购在各稳定销售行已发生的入库、发货与交付数量。
///
/// # 参数
/// * `order` - 采购单
///
/// # 返回
/// 返回稳定销售行到已发生数量；没有事实的行不出现。
///
/// # 错误
/// 仓储读取失败或累计数量越界时返回错误。
pub async fn load_purchase_fulfilled_quantities(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<HashMap<String, Quantity>> {
    let order_id = PurchaseOrderId::new(&order.base.id);
    let all_lines = all_revision_lines(db, &order_id, executor).await?;
    let received =
        db.fulfillment().qualified_received_totals_by_purchase_revision_line(&order_id, executor).await?;
    let mut rows =
        rollup_by_stable_key(&all_lines, &received).map_err(Error::Logic)?.into_iter().collect::<Vec<_>>();

    let stable_ids = stable_line_ids(&all_lines);
    rows.extend(shipped_rows(db, order, executor).await?);
    let all_electronic_records = db
        .fulfillment()
        .list_confirmed_electronic_deliveries(&stable_ids, executor)
        .await?
        .into_iter()
        .filter(|row| row.purchase_order_id == order_id && row.result != FulfillmentResult::Failure)
        .collect::<Vec<_>>();
    rows.extend(
        all_electronic_records
            .iter()
            .filter(|row| row.fact.reason_code.as_deref() != Some("RESHIP"))
            .map(|row| (row.sales_order_line_id.to_string(), row.quantity)),
    );
    let all_service_records = db
        .fulfillment()
        .list_confirmed_service_fulfillments(&stable_ids, executor)
        .await?
        .into_iter()
        .filter(|row| row.purchase_order_id == order_id && row.result != FulfillmentResult::Failure)
        .collect::<Vec<_>>();
    rows.extend(
        all_service_records
            .iter()
            .filter(|row| row.fact.reason_code.as_deref() != Some("RESHIP"))
            .map(|row| (row.sales_order_line_id.to_string(), row.quantity)),
    );

    let mut totals = sum_by_line(rows)?;
    // 1) 扣除已核实客户直退供应商数量
    for returned in confirmed_direct_returns(db, &order.base.id, executor).await? {
        if let Some(evidence) = returned.direct_return {
            for (line, quantity) in evidence.returned_lines {
                deduct_net_fulfilled(&mut totals, &line, quantity)?;
            }
        }
    }
    // 2) 扣除已完成公司仓退供应商出库的采购退货数量
    let warehouse_returns = returned_warehouse_returns(db, &order.base.id, executor).await?;
    if !warehouse_returns.is_empty() {
        let sales_line_by_po_rev: HashMap<&str, String> = all_lines
            .iter()
            .filter_map(|line| {
                line.sales_order_line_id.as_ref().map(|so_line| (line.base.id.as_str(), so_line.to_string()))
            })
            .collect();
        let wh_return_ids: Vec<PurchaseReturnOrderId> =
            warehouse_returns.into_iter().map(|row| PurchaseReturnOrderId::new(row.base.id)).collect();
        let wh_return_lines =
            db.purchase_return_lines().find_lines_by_orders(&wh_return_ids, executor).await?;
        for return_line in wh_return_lines {
            if let Some(so_line_id) =
                sales_line_by_po_rev.get(return_line.purchase_order_revision_line_id.as_ref())
            {
                deduct_net_fulfilled(&mut totals, so_line_id, return_line.return_quantity)?;
            }
        }
    }
    // 3) 扣除与本采购单关联的全部非作废「退货减量 + 无实物退回」异常/售后数量
    //    （覆盖短少 Shortage、服务未达标 ServiceFailed、拒收 Reject、售后退货 Return，
    //    并包含补发批次 RESHIP 后续发生的无实物退回减量，使采购改单减量不被原发货量锁死）
    let no_physical_return_cases: Vec<SalesReturnCaseId> = db
        .sales_return_cases()
        .find_active_by_sales_order(&order.sales_order_id, executor)
        .await?
        .into_iter()
        .filter(is_no_physical_return_refund_case)
        .map(|case| SalesReturnCaseId::new(case.base.id))
        .collect();
    if !no_physical_return_cases.is_empty() {
        let direct_delivery_ids: HashSet<String> = db
            .fulfillment()
            .list_acceptance_eligible_deliveries(&SalesOrderId::new(order.sales_order_id.as_ref()), executor)
            .await?
            .into_iter()
            .filter(|row| row.purchase_order_id.as_ref().map(AsRef::as_ref) == Some(order.base.id.as_str()))
            .map(|row| row.base.id)
            .collect();
        let electronic_ids: HashSet<&str> =
            all_electronic_records.iter().map(|row| row.base.id.as_str()).collect();
        let service_ids: HashSet<&str> = all_service_records.iter().map(|row| row.base.id.as_str()).collect();
        let no_physical_return_lines =
            db.sales_return_lines().find_lines_by_cases(&no_physical_return_cases, executor).await?;
        apply_no_physical_return_deductions(
            &mut totals,
            &no_physical_return_lines,
            &direct_delivery_ids,
            &electronic_ids,
            &service_ids,
        )?;
    }
    Ok(totals)
}

// 判定销售异常/退货处理单是否属于非作废的「退货减量 + 无实物退回」减量来源。
fn is_no_physical_return_refund_case(case: &SalesReturnCase) -> bool {
    case.stable.status != SalesReturnCaseStatus::Voided
        && case.resolution_mode == ResolutionMode::ReturnRefund
        && case.return_route == ReturnRoute::NoPhysicalReturn
}

// 将归属于本采购单（含原履约与 RESHIP 补发批次）的无实物退回减量从净履约数量中扣减。
fn apply_no_physical_return_deductions(
    totals: &mut HashMap<String, Quantity>,
    lines: &[SalesReturnLine],
    direct_delivery_ids: &HashSet<String>,
    electronic_ids: &HashSet<&str>,
    service_ids: &HashSet<&str>,
) -> Result<()> {
    for line in lines {
        let belongs_to_order = match line.source_fulfillment_fact_type.as_deref() {
            Some("ELECTRONIC_DELIVERY") => {
                line.source_fulfillment_line_id.as_deref().is_some_and(|id| electronic_ids.contains(id))
            },
            Some("SERVICE_FULFILLMENT") => {
                line.source_fulfillment_line_id.as_deref().is_some_and(|id| service_ids.contains(id))
            },
            _ => line.source_delivery_id.as_deref().is_some_and(|id| direct_delivery_ids.contains(id)),
        };
        if belongs_to_order {
            deduct_net_fulfilled(totals, line.sales_order_line_id.as_ref(), line.requested_quantity)?;
        }
    }
    Ok(())
}

fn deduct_net_fulfilled(
    totals: &mut HashMap<String, Quantity>,
    line: &str,
    quantity: Quantity,
) -> Result<()> {
    let gross = totals.get(line).copied().unwrap_or(Quantity::try_from(Decimal::ZERO).map_err(Error::Logic)?);
    totals.insert(line.to_string(), net_fulfilled(gross, quantity).map_err(Error::Logic)?);
    Ok(())
}

// 处理采购变更数量边界的版本事实时，本采购全部版本的版本行，供已授权的改单和详情数量跨版本归集。
//
// 调用参数：
// `db`、`order_id` 为已经核验的采购范围；执行器由调用方提供。
//
// 仅属于本采购各版本的有效行。
//
// 失败边界：
// 仓储读取失败返回原错误。
pub(crate) async fn all_revision_lines(
    db: &Database,
    order_id: &PurchaseOrderId,
    executor: &mut dyn Executor,
) -> Result<Vec<PurchaseOrderRevisionLine>> {
    let revisions = db.purchase_order().list_revisions_by_order(order_id, executor).await?;
    let ids = revisions.into_iter().map(|row| PurchaseOrderRevisionId::new(row.base.id)).collect::<Vec<_>>();
    Ok(db.purchase_order_revision_lines().find_lines_by_revision_ids(&ids, executor).await?)
}

/// 读取本采购已发货或已签收的供应商直发行及数量，保留稳定销售行。
pub async fn shipped_rows(
    db: &Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<Vec<(String, Quantity)>> {
    let deliveries = db
        .fulfillment()
        .list_acceptance_eligible_deliveries(&SalesOrderId::new(order.sales_order_id.as_ref()), executor)
        .await?
        .into_iter()
        .filter(|row| {
            row.reship_return_case_id.is_none()
                && row.purchase_order_id.as_ref().map(AsRef::as_ref) == Some(order.base.id.as_str())
        })
        .map(|row| row.base.id.into())
        .collect::<Vec<_>>();
    if deliveries.is_empty() {
        return Ok(Vec::new());
    }
    Ok(db
        .fulfillment()
        .delivery_lines_by_delivery_ids(&deliveries, executor)
        .await?
        .into_iter()
        .map(|line| (line.sales_order_line_id.to_string(), line.quantity))
        .collect())
}

// 定位采购变更数量边界关联时，采购各版本商品行引用的稳定销售行。
fn stable_line_ids(lines: &[PurchaseOrderRevisionLine]) -> Vec<SalesOrderLineId> {
    let mut ids = lines
        .iter()
        .filter(|line| line.line_type == PurchaseLineType::ItemService)
        .filter_map(|line| line.sales_order_line_id.clone())
        .collect::<Vec<_>>();
    ids.sort_by(|left, right| left.as_ref().cmp(right.as_ref()));
    ids.dedup();
    ids
}

// 计算采购变更数量边界金额时，按稳定销售行累加数量。
fn sum_by_line(rows: impl IntoIterator<Item = (String, Quantity)>) -> Result<HashMap<String, Quantity>> {
    let mut totals: HashMap<String, Decimal> = HashMap::new();
    for (line, value) in rows {
        let total = totals.entry(line).or_default();
        *total = total
            .checked_add(value.to_decimal())
            .ok_or_else(|| Error::BusinessLogicError("累计数量超出范围".into()))?;
    }

    totals
        .into_iter()
        .map(|(line, value)| Ok((line, Quantity::try_from(value).map_err(Error::Logic)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{SalesReturnCaseId, SalesReturnLineId};
    use erp_returns::entity::returns::{CaseType, SalesReturnCaseData, SalesReturnLineData};

    use super::*;

    fn qty(value: &str) -> Quantity {
        Quantity::from_str(value).unwrap()
    }

    fn return_case(
        id: &str,
        case_type: CaseType,
        resolution_mode: ResolutionMode,
        return_route: ReturnRoute,
        status: SalesReturnCaseStatus,
    ) -> SalesReturnCase {
        let data: SalesReturnCaseData = serde_json::from_value(serde_json::json!({
            "return_no": format!("SR-{id}"),
            "sales_order_id": "so-1",
            "acceptance_id": null,
            "case_type": case_type,
            "resolution_mode": resolution_mode,
            "reason": "test",
            "discovered_at": 1_700_000_000,
            "return_route": return_route,
            "evidence_attachment_ids": [],
        }))
        .unwrap();
        let mut case = SalesReturnCase::new(SalesReturnCaseId::new(id), data, "actor-1").unwrap();
        case.stable.status = status;
        case
    }

    fn return_line(
        id: &str,
        case_id: &str,
        sales_order_line_id: &str,
        requested: &str,
        fact_type: Option<&str>,
        source_delivery_id: Option<&str>,
        source_fulfillment_line_id: Option<&str>,
    ) -> SalesReturnLine {
        let data: SalesReturnLineData = serde_json::from_value(serde_json::json!({
            "sales_return_case_id": case_id,
            "sales_order_line_id": sales_order_line_id,
            "source_delivery_id": source_delivery_id,
            "source_fulfillment_fact_type": fact_type,
            "source_fulfillment_line_id": source_fulfillment_line_id,
            "requested_quantity": requested,
            "received_quantity": null,
            "quality_result": null,
            "restockable_quantity": null,
            "warehouse_id": null,
            "reshipped_quantity": "0",
        }))
        .unwrap();
        SalesReturnLine::new(SalesReturnLineId::new(id), data).unwrap()
    }

    // 验证采购变更数量边界：入库、发货与交付按稳定销售行合并累计。
    #[test]
    fn rows_are_summed_per_stable_line() {
        let totals = sum_by_line([
            ("sol-a".to_string(), qty("2")),
            ("sol-a".to_string(), qty("1.5")),
            ("sol-b".to_string(), qty("4")),
        ])
        .unwrap();

        assert_eq!(totals.get("sol-a"), Some(&qty("3.5")));
        assert_eq!(totals.get("sol-b"), Some(&qty("4")));
        assert!(sum_by_line(Vec::new()).unwrap().is_empty());
    }

    // P0 #1：短少、服务未达标、拒收、退货等所有非作废「退货减量 + 无实物退回」均应参与采购净履约扣减。
    #[test]
    fn no_physical_return_refund_filter_covers_all_case_types_and_excludes_voided_or_reship() {
        for case_type in [CaseType::Shortage, CaseType::ServiceFailed, CaseType::Reject, CaseType::Return] {
            let active = return_case(
                "active",
                case_type,
                ResolutionMode::ReturnRefund,
                ReturnRoute::NoPhysicalReturn,
                SalesReturnCaseStatus::PendingFinance,
            );
            assert!(is_no_physical_return_refund_case(&active), "{case_type:?} should qualify");

            let voided = return_case(
                "voided",
                case_type,
                ResolutionMode::ReturnRefund,
                ReturnRoute::NoPhysicalReturn,
                SalesReturnCaseStatus::Voided,
            );
            assert!(!is_no_physical_return_refund_case(&voided), "voided {case_type:?} must not qualify");

            let reship = return_case(
                "reship",
                case_type,
                ResolutionMode::Reship,
                ReturnRoute::NoPhysicalReturn,
                SalesReturnCaseStatus::PendingProcurement,
            );
            assert!(!is_no_physical_return_refund_case(&reship), "reship {case_type:?} must not qualify");

            let physical = return_case(
                "physical",
                case_type,
                ResolutionMode::ReturnRefund,
                ReturnRoute::DirectToSupplier,
                SalesReturnCaseStatus::PendingProcurement,
            );
            assert!(
                !is_no_physical_return_refund_case(&physical),
                "physical route {case_type:?} must not be double-deducted here"
            );
        }
    }

    // P0 #1 + P2 #6：ServiceFailed、Reject + NoPhysicalReturn、Shortage + NoPhysicalReturn 以及
    // 补发批次（RESHIP）后续发生的无实物退回减量均应扣减本采购净履约，且不误扣其他采购单的履约事实。
    #[test]
    fn deductions_unblock_service_failed_reject_shortage_and_reship_batches() {
        let mut totals = sum_by_line([
            ("sol-direct".to_string(), qty("10")),
            ("sol-service".to_string(), qty("6")),
            ("sol-electronic".to_string(), qty("5")),
        ])
        .unwrap();

        // 含原直发单 dv-orig 与补发直发单 dv-reship（两者均属本采购，毛履约仅计 dv-orig=10，不重复计 dv-reship）。
        let direct_delivery_ids = HashSet::from(["dv-orig".to_string(), "dv-reship".to_string()]);
        // 含原电子交付 ed-orig 与补发电子交付 ed-reship。
        let electronic_ids = HashSet::from(["ed-orig", "ed-reship"]);
        // 含原服务履约 sf-orig 与补发服务履约 sf-reship。
        let service_ids = HashSet::from(["sf-orig", "sf-reship"]);

        let lines = vec![
            // 1) 直发原单 Reject + NoPhysicalReturn 扣 3
            return_line(
                "l-1",
                "c-reject",
                "sol-direct",
                "3",
                Some("DELIVERY"),
                Some("dv-orig"),
                Some("dvl-1"),
            ),
            // 2) 直发补发批次 Shortage + NoPhysicalReturn 扣 2（累计扣 5 -> 剩余 5）
            return_line(
                "l-2",
                "c-reship-short",
                "sol-direct",
                "2",
                Some("DELIVERY"),
                Some("dv-reship"),
                Some("dvl-2"),
            ),
            // 3) 其他采购单的直发单 dv-other 不得误扣本采购
            return_line(
                "l-3",
                "c-other",
                "sol-direct",
                "4",
                Some("DELIVERY"),
                Some("dv-other"),
                Some("dvl-3"),
            ),
            // 4) 服务履约原单 ServiceFailed + NoPhysicalReturn 扣 4
            return_line(
                "l-4",
                "c-svc-fail",
                "sol-service",
                "4",
                Some("SERVICE_FULFILLMENT"),
                None,
                Some("sf-orig"),
            ),
            // 5) 服务履约补发批次 ServiceFailed + NoPhysicalReturn 扣 2（归零，允许采购全额减量）
            return_line(
                "l-5",
                "c-svc-reship",
                "sol-service",
                "2",
                Some("SERVICE_FULFILLMENT"),
                None,
                Some("sf-reship"),
            ),
            // 6) 电子交付原单 Reject + NoPhysicalReturn 扣 2，补发批次 Shortage 扣 1（剩余 2）
            return_line(
                "l-6",
                "c-ed-reject",
                "sol-electronic",
                "2",
                Some("ELECTRONIC_DELIVERY"),
                None,
                Some("ed-orig"),
            ),
            return_line(
                "l-7",
                "c-ed-reship",
                "sol-electronic",
                "1",
                Some("ELECTRONIC_DELIVERY"),
                None,
                Some("ed-reship"),
            ),
        ];

        apply_no_physical_return_deductions(
            &mut totals,
            &lines,
            &direct_delivery_ids,
            &electronic_ids,
            &service_ids,
        )
        .unwrap();

        assert_eq!(totals.get("sol-direct"), Some(&qty("5")));
        assert_eq!(totals.get("sol-service"), Some(&qty("0")));
        assert_eq!(totals.get("sol-electronic"), Some(&qty("2")));

        // 结合采购改单边界校验：净履约扣减后允许采购减量到位，低于净履约仍被拒绝。
        let bounds = vec![
            ChangeQuantityBound {
                sales_order_line_id: "sol-direct".into(),
                line_no: 1,
                item_name: "直发商品".into(),
                base_quantity: qty("10"),
                sales_quantity: qty("5"),
                other_covered_quantity: qty("0"),
                fulfilled_quantity: totals["sol-direct"],
                quantity_affected: true,
            },
            ChangeQuantityBound {
                sales_order_line_id: "sol-service".into(),
                line_no: 2,
                item_name: "线下服务".into(),
                base_quantity: qty("6"),
                sales_quantity: qty("0"),
                other_covered_quantity: qty("0"),
                fulfilled_quantity: totals["sol-service"],
                quantity_affected: true,
            },
            ChangeQuantityBound {
                sales_order_line_id: "sol-electronic".into(),
                line_no: 3,
                item_name: "电子交付".into(),
                base_quantity: qty("5"),
                sales_quantity: qty("2"),
                other_covered_quantity: qty("0"),
                fulfilled_quantity: totals["sol-electronic"],
                quantity_affected: true,
            },
        ];
        erp_procurement::entity::purchase_order::validate_change_quantities(
            &bounds,
            &[
                ("sol-direct".into(), qty("5")),
                ("sol-service".into(), qty("0")),
                ("sol-electronic".into(), qty("2")),
            ],
        )
        .unwrap();
        assert!(
            erp_procurement::entity::purchase_order::validate_change_quantities(
                &bounds,
                &[
                    ("sol-direct".into(), qty("4")),
                    ("sol-service".into(), qty("0")),
                    ("sol-electronic".into(), qty("2")),
                ],
            )
            .is_err()
        );
    }
}
