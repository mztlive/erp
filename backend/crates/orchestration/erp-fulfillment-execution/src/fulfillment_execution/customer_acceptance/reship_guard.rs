//! 客户验收冲正前的补发/重做已结案保护。
//!
//! 当一次正向客户验收已支撑某张 `Reship` 销售售后处理单自动或人工结案（`Completed`）时，
//! 禁止直接冲正该客户验收单，防止已终结的售后单被悬空（无有效替换验收却仍处于 `Completed`）。

use std::collections::HashSet;

use erp_core::ids::{CustomerAcceptanceId, CustomerAcceptanceLineId};
use erp_fulfillment::entity::fulfillment::{AllocationAction, FulfillmentFactType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_returns::entity::returns::{ResolutionMode, SalesReturnCase, SalesReturnCaseStatus};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

/// 核验待冲正客户验收单所核销的履约事实不归属于已结案的补发/重做售后单。
/// 若命中已结案的 `Reship` 售后单，返回 `ConflictError` 阻断冲正。
pub(super) async fn ensure_acceptance_reverse_not_breaking_completed_reship(
    db: &Database,
    original_acceptance_id: &CustomerAcceptanceId,
    executor: &mut dyn Executor,
) -> Result<()> {
    let acceptance_lines = db
        .fulfillment()
        .acceptance_lines_by_acceptance_ids(std::slice::from_ref(original_acceptance_id), executor)
        .await?;
    if acceptance_lines.is_empty() {
        return Ok(());
    }
    let line_ids: Vec<CustomerAcceptanceLineId> =
        acceptance_lines.into_iter().map(|line| CustomerAcceptanceLineId::new(line.base.id)).collect();
    let allocations = db.fulfillment().allocations_by_acceptance_lines(&line_ids, executor).await?;

    let mut delivery_line_ids = Vec::new();
    let mut electronic_ids = Vec::new();
    let mut service_ids = Vec::new();
    for alloc in allocations {
        if alloc.allocation_action != AllocationAction::Apply {
            continue;
        }
        match alloc.fulfillment_fact_type {
            FulfillmentFactType::Delivery => delivery_line_ids.push(alloc.fulfillment_line_id),
            FulfillmentFactType::ElectronicDelivery => electronic_ids.push(alloc.fulfillment_line_id),
            FulfillmentFactType::ServiceFulfillment => service_ids.push(alloc.fulfillment_line_id),
        }
    }

    let mut reship_case_ids: HashSet<String> = HashSet::new();
    if !delivery_line_ids.is_empty() {
        let delivery_lines = db.delivery_lines().list_active_by_ids(&delivery_line_ids, executor).await?;
        let delivery_ids: Vec<String> = delivery_lines
            .into_iter()
            .map(|line| line.delivery_id.to_string())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if !delivery_ids.is_empty() {
            let deliveries = db.deliveries().list_active_by_ids(&delivery_ids, executor).await?;
            for delivery in deliveries {
                if let Some(case_id) = delivery.reship_return_case_id {
                    reship_case_ids.insert(case_id.to_string());
                }
            }
        }
    }
    if !electronic_ids.is_empty() {
        let records = db.electronic_deliveries().list_active_by_ids(&electronic_ids, executor).await?;
        for record in records {
            if record.fact.reason_code.as_deref() == Some("RESHIP")
                && let Some(case_id) = record.fact.source_reference
            {
                reship_case_ids.insert(case_id);
            }
        }
    }
    if !service_ids.is_empty() {
        let records = db.service_fulfillments().list_active_by_ids(&service_ids, executor).await?;
        for record in records {
            if record.fact.reason_code.as_deref() == Some("RESHIP")
                && let Some(case_id) = record.fact.source_reference
            {
                reship_case_ids.insert(case_id);
            }
        }
    }

    if reship_case_ids.is_empty() {
        return Ok(());
    }
    let mut ids: Vec<String> = reship_case_ids.into_iter().collect();
    ids.sort_unstable();
    let cases = db.sales_return_cases().find_by_ids(&ids, executor).await?;
    ensure_no_completed_reship_cases(&cases)
}

fn ensure_no_completed_reship_cases(cases: &[SalesReturnCase]) -> Result<()> {
    if let Some(case) = cases.iter().find(|case| {
        case.resolution_mode == ResolutionMode::Reship
            && case.stable.status() == SalesReturnCaseStatus::Completed
    }) {
        return Err(
            crate::errors::messages::fulfillment_execution::acceptance_cannot_reverse_completed_reship(
                &case.return_no,
            ),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::{SalesOrderId, SalesReturnCaseId};
    use erp_returns::entity::returns::{CaseType, ReturnRoute, SalesReturnCaseData};

    use super::*;
    use crate::Error;

    fn sample_case(
        id: &str,
        return_no: &str,
        mode: ResolutionMode,
        status: SalesReturnCaseStatus,
    ) -> SalesReturnCase {
        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new(id),
            SalesReturnCaseData {
                return_no: return_no.into(),
                sales_order_id: SalesOrderId::new("so-1"),
                acceptance_id: None,
                case_type: CaseType::Shortage,
                resolution_mode: mode,
                reason: "补发测试".into(),
                discovered_at: Instant::from_unix_secs(100),
                return_route: ReturnRoute::NoPhysicalReturn,
                evidence_attachment_ids: vec![],
            },
            "sales-1",
        )
        .unwrap();
        case.stable.status = status;
        case
    }

    #[test]
    fn blocks_reversing_acceptance_for_completed_reship_case() {
        let completed_reship =
            sample_case("src-1", "SR-RESHIP-1", ResolutionMode::Reship, SalesReturnCaseStatus::Completed);
        let err = ensure_no_completed_reship_cases(&[completed_reship]).unwrap_err();
        assert!(matches!(err, Error::ConflictError(msg) if msg.contains("SR-RESHIP-1")));
    }

    #[test]
    fn allows_reversing_acceptance_for_open_reship_or_return_refund_cases() {
        let cases = vec![
            sample_case("src-1", "SR-OPEN", ResolutionMode::Reship, SalesReturnCaseStatus::Processing),
            sample_case("src-2", "SR-VOID", ResolutionMode::Reship, SalesReturnCaseStatus::Voided),
            sample_case("src-3", "SR-REFUND", ResolutionMode::ReturnRefund, SalesReturnCaseStatus::Completed),
        ];
        assert!(ensure_no_completed_reship_cases(&cases).is_ok());
        assert!(ensure_no_completed_reship_cases(&[]).is_ok());
    }
}
