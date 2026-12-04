//! 旧直退处置方案的净履约复核，供审批中的历史供应商退款与处置详情使用。

use std::collections::{HashMap, HashSet};

use erp_core::ids::{PurchaseReturnOrderId, SalesOrderId, SalesReturnCaseId};
use erp_core::money::Quantity;
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::PurchaseOrder;
use erp_returns::entity::returns::{
    ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine, net_fulfilled,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::direct_return::{confirmed_direct_returns, returned_warehouse_returns};
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;
use rust_decimal::Decimal;

use super::PurchaseFulfillmentQuantities;
use crate::{Error, Result};

pub(super) async fn deduct_historical_returns(
    db: &Database,
    order: &PurchaseOrder,
    quantities: &mut PurchaseFulfillmentQuantities,
    executor: &mut dyn Executor,
) -> Result<()> {
    let totals = &mut quantities.totals;
    for returned in confirmed_direct_returns(db, &order.base.id, executor).await? {
        if let Some(evidence) = returned.direct_return {
            for (line, quantity) in evidence.returned_lines {
                deduct_net_fulfilled(totals, &line, quantity)?;
            }
        }
    }
    // 扣除已完成公司仓退供应商出库的采购退货数量。
    let warehouse_returns = returned_warehouse_returns(db, &order.base.id, executor).await?;
    if !warehouse_returns.is_empty() {
        let sales_line_by_po_rev: HashMap<&str, String> = quantities
            .all_lines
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
                deduct_net_fulfilled(totals, so_line_id, return_line.return_quantity)?;
            }
        }
    }
    // 历史方案也扣除归属于该采购的无实物退回，关联补发事实时沿用原口径。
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
            quantities.electronic.iter().map(|row| row.base.id.as_str()).collect();
        let service_ids: HashSet<&str> = quantities.services.iter().map(|row| row.base.id.as_str()).collect();
        let no_physical_return_lines =
            db.sales_return_lines().find_lines_by_cases(&no_physical_return_cases, executor).await?;
        apply_no_physical_return_deductions(
            totals,
            &no_physical_return_lines,
            &direct_delivery_ids,
            &electronic_ids,
            &service_ids,
        )?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{SalesReturnCaseId, SalesReturnLineId};
    use erp_procurement::entity::purchase_order::ChangeQuantityBound;
    use erp_returns::entity::returns::{CaseType, SalesReturnCaseData, SalesReturnLineData};

    use super::super::sum_by_line;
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
                returned_quantity: qty("0"),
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
                returned_quantity: qty("0"),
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
                returned_quantity: qty("0"),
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
