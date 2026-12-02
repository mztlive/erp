//! SalesReturnCase 的本域构造与头、全部明细持久化。
use std::str::FromStr;

use erp_core::ids::{SalesReturnCaseId, SalesReturnLineId};
use erp_core::money::Quantity;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::dto::CreateSalesReturnCaseRequest;
use crate::entity::returns::{
    ResolutionMode, SalesReturnCase, SalesReturnCaseData, SalesReturnLine, SalesReturnLineData,
};
use crate::repository::ReturnsExt;

/// 由创建请求构造处理单与全部明细，初始状态固定为 `Draft`（须经 BPM 审批通过后才进入执行态）。
pub fn build_sales_return_case_and_lines(
    req: CreateSalesReturnCaseRequest,
    created_by: &str,
) -> Result<(SalesReturnCase, Vec<SalesReturnLine>)> {
    if req.lines.is_empty() {
        return Err(crate::error::messages::sales_return::return_line_failed());
    }
    let case_id = SalesReturnCaseId::new(next_id());
    let return_no = req
        .return_no
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("SR-{}", next_id()));
    let mut case = SalesReturnCase::new(
        case_id.clone(),
        SalesReturnCaseData {
            return_no,
            sales_order_id: req.sales_order_id,
            acceptance_id: req.acceptance_id,
            case_type: req.case_type,
            resolution_mode: req.resolution_mode,
            reason: req.reason,
            discovered_at: req.discovered_at,
            return_route: req.return_route,
            evidence_attachment_ids: req.evidence_attachment_ids,
        },
        created_by,
    )?;
    if case.resolution_mode == ResolutionMode::ReturnRefund
        && (req.credit_amount.is_some() || req.amount_adjustment_reason.is_some())
    {
        case.set_credit_plan(req.credit_amount, req.amount_adjustment_reason)?;
    }

    let zero = Quantity::from_str("0").expect("字面量 0 必然合法");
    let mut lines = Vec::with_capacity(req.lines.len());
    for line_req in req.lines {
        if let Some(amount) = line_req.line_credit_amount
            && amount.to_decimal().is_sign_negative()
        {
            return Err(crate::error::messages::sales_return::line_amount_disallowed());
        }
        let mut line = SalesReturnLine::new(
            SalesReturnLineId::new(next_id()),
            SalesReturnLineData {
                sales_return_case_id: case_id.clone(),
                sales_order_line_id: line_req.sales_order_line_id,
                source_fulfillment_fact_type: line_req.source_fulfillment_fact_type,
                source_fulfillment_line_id: line_req.source_fulfillment_line_id,
                source_delivery_id: line_req.source_delivery_id,
                requested_quantity: line_req.requested_quantity,
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: zero,
            },
        )?;
        line.line_credit_amount = if case.resolution_mode == ResolutionMode::ReturnRefund {
            line_req.line_credit_amount
        } else {
            None
        };
        lines.push(line);
    }
    Ok((case, lines))
}

/// 在调用方 Executor 上依次写入处理单头与全部明细。
pub async fn persist_sales_return_case_with_lines(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<()> {
    db.returns().create_sales_return_with_lines(case, lines, executor).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, SalesOrderLineId};
    use erp_core::money::Quantity;
    use validator::Validate;

    use super::build_sales_return_case_and_lines;
    use crate::dto::{CreateSalesReturnCaseRequest, CreateSalesReturnLineRequest};
    use crate::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnCaseStatus};

    #[test]
    fn creation_builds_all_lines_and_derives_initial_status() {
        let req = CreateSalesReturnCaseRequest {
            return_no: None,
            sales_order_id: SalesOrderId::new("sales-order"),
            acceptance_id: None,
            case_type: CaseType::Shortage,
            resolution_mode: ResolutionMode::Reship,
            reason: "短少补发".into(),
            discovered_at: Instant::from_unix_secs(100),
            return_route: ReturnRoute::NoPhysicalReturn,
            evidence_attachment_ids: vec![],
            lines: vec![
                CreateSalesReturnLineRequest {
                    sales_order_line_id: SalesOrderLineId::new("line-1"),
                    source_fulfillment_fact_type: Some("DELIVERY".into()),
                    source_fulfillment_line_id: Some("dl-1".into()),
                    source_delivery_id: Some("del-1".into()),
                    requested_quantity: Quantity::from_str("2").unwrap(),
                    line_credit_amount: None,
                },
                CreateSalesReturnLineRequest {
                    sales_order_line_id: SalesOrderLineId::new("line-2"),
                    source_fulfillment_fact_type: None,
                    source_fulfillment_line_id: None,
                    source_delivery_id: None,
                    requested_quantity: Quantity::from_str("1").unwrap(),
                    line_credit_amount: None,
                },
            ],
            submit_for_approval: false,
            credit_amount: None,
            amount_adjustment_reason: None,
            idempotency_key: None,
        };
        req.validate().unwrap();
        let (case, lines) = build_sales_return_case_and_lines(req, "actor").unwrap();
        assert!(case.return_no.starts_with("SR-"));
        assert_eq!(case.stable.status(), SalesReturnCaseStatus::Draft);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].sales_return_case_id.as_ref(), case.base.id);
        assert_eq!(lines[0].source_fulfillment_line_id.as_deref(), Some("dl-1"));
        assert_eq!(lines[1].requested_quantity, Quantity::from_str("1").unwrap());
    }
}
