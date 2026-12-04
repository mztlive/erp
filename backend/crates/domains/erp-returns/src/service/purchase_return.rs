//! PurchaseReturnOrder 的本域构造与头、全部明细持久化。
use std::collections::HashSet;

use erp_core::ids::{PurchaseReturnLineId, PurchaseReturnOrderId, SalesReturnCaseId};
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::dto::CreatePurchaseReturnOrderRequest;
use crate::entity::returns::{
    PurchaseReturnLine, PurchaseReturnLineData, PurchaseReturnOrder, PurchaseReturnOrderData,
    PurchaseReturnStatus, ReturnMode,
};
use crate::repository::{PurchaseReturnOrderRepositoryExt, ReturnsExt};

/// 由已校验请求构造采购退货单及全部明细；初始状态固定为 `Draft`（须经 BPM 审批通过后才进入执行态），公司仓退供应商要求每行指定仓库。
pub fn build_purchase_return_order_and_lines(
    req: CreatePurchaseReturnOrderRequest,
    created_by: &str,
) -> Result<(PurchaseReturnOrderId, PurchaseReturnOrder, Vec<PurchaseReturnLine>)> {
    if req.lines.is_empty() {
        return Err(crate::error::messages::purchase_return::return_line_invalid());
    }
    let order_id = PurchaseReturnOrderId::new(next_id());
    let purchase_return_no = req
        .purchase_return_no
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("PR-{}", next_id()));
    let mut order = PurchaseReturnOrder::new(
        order_id.clone(),
        PurchaseReturnOrderData {
            purchase_return_no,
            purchase_order_id: req.purchase_order_id,
            sales_return_case_id: req.sales_return_case_id,
            return_mode: req.return_mode,
        },
        created_by,
    )?;
    if req.debit_amount.is_some()
        || req.amount_adjustment_reason.is_some()
        || req.supplier_confirmation.is_some()
    {
        order.set_debit_plan(req.debit_amount, req.amount_adjustment_reason, req.supplier_confirmation)?;
    }

    let mut seen_po_lines: HashSet<String> = HashSet::with_capacity(req.lines.len());
    let mut lines = Vec::with_capacity(req.lines.len());
    for line_req in req.lines {
        if !seen_po_lines.insert(line_req.purchase_order_revision_line_id.to_string()) {
            return Err(crate::error::messages::purchase_return::purchase_line_purchase_return_disallowed());
        }
        if req.return_mode == ReturnMode::CompanyWarehouseToSupplier && line_req.warehouse_id.is_none() {
            return Err(crate::error::messages::purchase_return::supplier_line_required());
        }
        if let Some(amount) = line_req.line_debit_amount
            && amount.to_decimal().is_sign_negative()
        {
            return Err(crate::error::messages::purchase_return::line_payable_disallowed());
        }
        let mut line = PurchaseReturnLine::new(
            PurchaseReturnLineId::new(next_id()),
            PurchaseReturnLineData {
                purchase_return_order_id: order_id.clone(),
                purchase_order_revision_line_id: line_req.purchase_order_revision_line_id,
                return_quantity: line_req.return_quantity,
                warehouse_id: line_req.warehouse_id,
            },
        )?;
        line.line_debit_amount = line_req.line_debit_amount;
        lines.push(line);
    }
    Ok((order_id, order, lines))
}

/// 在调用方 Executor 上依次写入退货头与全部明细。
pub async fn persist_purchase_return_order_with_lines(
    db: &Database,
    order: &PurchaseReturnOrder,
    lines: &[PurchaseReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    db.returns().create_purchase_return_with_lines(order, lines, executor).await?;
    Ok(())
}

/// 非作废采购退货单占用其关联售后单的采购处置。
pub async fn has_active_linked_purchase_return(
    db: &Database,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let orders =
        db.purchase_return_orders().find_by_sales_return_case(&SalesReturnCaseId::new(id), executor).await?;
    Ok(any_active_purchase_return(&orders))
}

fn any_active_purchase_return(orders: &[PurchaseReturnOrder]) -> bool {
    orders.iter().any(|order| order.stable.status() != PurchaseReturnStatus::Voided)
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::ids::{
        PurchaseOrderId, PurchaseOrderRevisionLineId, PurchaseReturnOrderId, SalesReturnCaseId, WarehouseId,
    };
    use erp_core::money::Quantity;
    use validator::Validate;

    use super::{any_active_purchase_return, build_purchase_return_order_and_lines};
    use crate::dto::{CreatePurchaseReturnLineRequest, CreatePurchaseReturnOrderRequest};
    use crate::entity::returns::{
        PurchaseReturnOrder, PurchaseReturnOrderData, PurchaseReturnStatus, ReturnMode,
    };

    #[test]
    fn creation_builds_all_lines_and_requires_warehouse_for_company_warehouse_mode() {
        let req = CreatePurchaseReturnOrderRequest {
            purchase_return_no: None,
            purchase_order_id: PurchaseOrderId::new("purchase-order"),
            sales_return_case_id: None,
            sales_return_no: None,
            return_mode: ReturnMode::CompanyWarehouseToSupplier,
            submit_for_approval: false,
            debit_amount: None,
            amount_adjustment_reason: None,
            supplier_confirmation: None,
            idempotency_key: None,
            lines: vec![
                CreatePurchaseReturnLineRequest {
                    purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("line-1"),
                    return_quantity: Quantity::from_str("2").unwrap(),
                    warehouse_id: Some(WarehouseId::new("warehouse")),
                    line_debit_amount: None,
                },
                CreatePurchaseReturnLineRequest {
                    purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("line-2"),
                    return_quantity: Quantity::from_str("3").unwrap(),
                    warehouse_id: Some(WarehouseId::new("warehouse")),
                    line_debit_amount: None,
                },
            ],
        };
        req.validate().unwrap();
        let (id, order, lines) = build_purchase_return_order_and_lines(req, "actor").unwrap();
        assert_eq!(id.as_ref(), order.base.id);
        assert!(order.purchase_return_no.starts_with("PR-"));
        assert_eq!(order.stable.status(), PurchaseReturnStatus::Draft);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].return_quantity, Quantity::from_str("3").unwrap());
    }
    fn sample_purchase_return(status: PurchaseReturnStatus) -> PurchaseReturnOrder {
        let mut order = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("pr-1"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-1".into(),
                purchase_order_id: PurchaseOrderId::new("po-1"),
                sales_return_case_id: Some(SalesReturnCaseId::new("src-1")),
                return_mode: ReturnMode::NoPhysicalReturn,
            },
            "buyer-1",
        )
        .unwrap();
        order.stable.status = status;
        order
    }

    #[test]
    fn any_active_purchase_return_ignores_voided_orders_only() {
        assert!(!any_active_purchase_return(&[]));
        assert!(!any_active_purchase_return(&[sample_purchase_return(PurchaseReturnStatus::Voided)]));
        assert!(any_active_purchase_return(&[
            sample_purchase_return(PurchaseReturnStatus::Voided),
            sample_purchase_return(PurchaseReturnStatus::Draft),
        ]));
        assert!(any_active_purchase_return(&[sample_purchase_return(PurchaseReturnStatus::Completed)]));
    }
}
