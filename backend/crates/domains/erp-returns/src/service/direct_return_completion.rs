//! 原采购改单生效后的直退结案。款票守卫已通过，金额只由该次改单调整。
use std::collections::HashSet;

use erp_core::ids::SalesOrderId;
use mongodb::Database;
use persistence_core::Executor;

use crate::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnOrderUpdate, PurchaseReturnStatus, ReturnMode, ReturnRoute,
    SalesReturnCase, SalesReturnCaseStatus, SalesReturnCaseUpdate, SalesReturnLine,
};
use crate::repository::ReturnsExt;
use crate::repository::prelude::*;
use crate::{Error, Result};

/// 在采购改单生效的同一事务完成该采购已核实直退及已出库公司仓退货的双向处理单。
/// 完成已登记的客户直退或公司仓采购退货；不创建金额分录或改写原发货。
/// `returns` 为已由本次采购改单的数量和款票覆盖的退货单，`sales_order_id` 为原采购关联的销售单。
/// `actor` 为生效操作人；`executor` 为原生效事务执行器。
/// 关联处理单缺失或状态、仓储异常时整体回滚改单。
pub async fn complete_direct_returns(
    db: &Database,
    returns: Vec<PurchaseReturnOrder>,
    sales_order_id: &SalesOrderId,
    actor: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let completing_ids: HashSet<String> = returns.iter().map(|r| r.base.id.clone()).collect();
    for mut returned in returns {
        if returned.stable.status() != PurchaseReturnStatus::Returned {
            return Err(Error::ConflictError("退货单尚未处于已退货状态".into()));
        }
        if returned.return_mode == ReturnMode::DirectToSupplier && returned.direct_return.is_none() {
            return Err(Error::ConflictError("直退单缺少已核实的收货记录".into()));
        }

        if let Some(case_id) = returned.sales_return_case_id.as_ref() {
            let mut case = db
                .sales_return_cases()
                .find_by_id(case_id.as_ref(), executor)
                .await?
                .ok_or_else(|| Error::NotFound("退货关联的销售退货处理单不存在".into()))?;
            if &case.sales_order_id != sales_order_id {
                return Err(Error::ConflictError("退货关联的销售单不一致，请核对销售退货记录".into()));
            }
            if returned.return_mode == ReturnMode::DirectToSupplier {
                if case.stable.status != SalesReturnCaseStatus::PendingFinance {
                    return Err(Error::ConflictError("直退处理状态发生变化，请核对销售退货记录".into()));
                }
                case.update(
                    SalesReturnCaseUpdate { status: Some(SalesReturnCaseStatus::Completed), ..Default::default() },
                    actor,
                )?;
                db.sales_return_cases().update(&mut case, executor).await?;
            } else if matches!(
                case.stable.status,
                SalesReturnCaseStatus::PendingProcurement | SalesReturnCaseStatus::PendingFinance
            ) {
                let case_lines = db
                    .sales_return_lines()
                    .find_lines_by_cases(std::slice::from_ref(case_id), executor)
                    .await?;
                let linked_purchase_returns =
                    db.purchase_return_orders().find_by_sales_return_case(case_id, executor).await?;
                if can_auto_complete_warehouse_return_case(
                    &case,
                    &case_lines,
                    &linked_purchase_returns,
                    &completing_ids,
                ) {
                    case.update(
                        SalesReturnCaseUpdate {
                            status: Some(SalesReturnCaseStatus::Completed),
                            ..Default::default()
                        },
                        actor,
                    )?;
                    db.sales_return_cases().update(&mut case, executor).await?;
                }
            }
        } else if returned.return_mode == ReturnMode::DirectToSupplier {
            return Err(Error::BusinessLogicError("直退记录缺少销售退货依据".into()));
        }

        returned.update(
            PurchaseReturnOrderUpdate { status: Some(PurchaseReturnStatus::Completed), ..Default::default() },
            actor,
        )?;
        db.purchase_return_orders().update(&mut returned, executor).await?;
    }
    Ok(())
}

fn can_auto_complete_warehouse_return_case(
    case: &SalesReturnCase,
    case_lines: &[SalesReturnLine],
    linked_purchase_returns: &[PurchaseReturnOrder],
    completing_ids: &HashSet<String>,
) -> bool {
    let all_linked_settled = linked_purchase_returns.iter().all(|pr| {
        completing_ids.contains(&pr.base.id)
            || matches!(pr.stable.status(), PurchaseReturnStatus::Completed | PurchaseReturnStatus::Voided)
    });
    if !all_linked_settled {
        return false;
    }
    case.return_route != ReturnRoute::CompanyWarehouse
        || case_lines.iter().all(SalesReturnLine::is_warehouse_fully_received)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{
        PurchaseOrderId, PurchaseReturnOrderId, SalesOrderLineId, SalesReturnCaseId, SalesReturnLineId,
    };
    use erp_core::money::Quantity;

    use super::*;
    use crate::entity::returns::{
        CaseType, PurchaseReturnOrderData, ResolutionMode, SalesReturnCaseData, SalesReturnLineData,
    };

    fn sample_case() -> SalesReturnCase {
        SalesReturnCase::new(
            SalesReturnCaseId::new("src-1"),
            SalesReturnCaseData {
                return_no: "SR-1".into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "退回公司仓".into(),
                discovered_at: Instant::from_unix_secs(100),
                return_route: ReturnRoute::CompanyWarehouse,
                evidence_attachment_ids: vec![],
            },
            "sales-1",
        )
        .unwrap()
    }

    fn sample_line(requested: &str, received: Option<&str>) -> SalesReturnLine {
        SalesReturnLine::new(
            SalesReturnLineId::new("srl-1"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("src-1"),
                sales_order_line_id: SalesOrderLineId::new("sol-1"),
                source_fulfillment_fact_type: Some("DELIVERY".into()),
                source_fulfillment_line_id: Some("dl-1".into()),
                source_delivery_id: Some("del-1".into()),
                requested_quantity: Quantity::from_str(requested).unwrap(),
                received_quantity: received.map(|v| Quantity::from_str(v).unwrap()),
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: Quantity::from_str("0").unwrap(),
            },
        )
        .unwrap()
    }

    fn sample_pr(id: &str, status: PurchaseReturnStatus) -> PurchaseReturnOrder {
        let mut pr = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new(id),
            PurchaseReturnOrderData {
                purchase_return_no: format!("PR-{id}"),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::CompanyWarehouseToSupplier,
            },
            "buyer",
        )
        .unwrap();
        if status != PurchaseReturnStatus::Draft {
            pr.stable.status = status;
        }
        pr
    }

    #[test]
    fn warehouse_return_case_waits_for_all_linked_purchase_returns_and_full_receipt() {
        let case = sample_case();
        let full_line = sample_line("5", Some("5"));
        let short_line = sample_line("5", Some("3"));
        let pr1 = sample_pr("pro-1", PurchaseReturnStatus::Returned);
        let pr2_open = sample_pr("pro-2", PurchaseReturnStatus::PendingExecution);
        let pr2_returned = sample_pr("pro-2", PurchaseReturnStatus::Returned);
        let pr2_done = sample_pr("pro-2", PurchaseReturnStatus::Completed);
        let pr2_void = sample_pr("pro-2", PurchaseReturnStatus::Voided);
        let batch = HashSet::from(["pro-1".to_string()]);

        // 仍有其他未结案关联采购退货单（PendingExecution / Returned 不在本批）时不得提前结案。
        assert!(!can_auto_complete_warehouse_return_case(
            &case,
            std::slice::from_ref(&full_line),
            &[pr1.clone(), pr2_open],
            &batch,
        ));
        assert!(!can_auto_complete_warehouse_return_case(
            &case,
            std::slice::from_ref(&full_line),
            &[pr1.clone(), pr2_returned.clone()],
            &batch,
        ));
        // 仓储少收（received < requested）时不得自动结案。
        assert!(!can_auto_complete_warehouse_return_case(
            &case,
            &[short_line],
            std::slice::from_ref(&pr1),
            &batch,
        ));
        // 其余关联采购退货单均已 Completed/Voided 或同批结案，且仓储足额验收时，可自动结案。
        assert!(can_auto_complete_warehouse_return_case(
            &case,
            std::slice::from_ref(&full_line),
            &[pr1.clone(), pr2_done],
            &batch,
        ));
        assert!(can_auto_complete_warehouse_return_case(
            &case,
            std::slice::from_ref(&full_line),
            &[pr1.clone(), pr2_void],
            &batch,
        ));
        let both = HashSet::from(["pro-1".to_string(), "pro-2".to_string()]);
        assert!(can_auto_complete_warehouse_return_case(
            &case,
            &[full_line],
            &[pr1, pr2_returned],
            &both,
        ));
    }
}
