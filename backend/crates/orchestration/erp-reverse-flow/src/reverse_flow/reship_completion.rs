//! 补发和重做按关联履约事实的净客户验收数量自动结案。

use std::collections::{HashMap, HashSet};

use application_core::AuditActor;
use erp_core::ids::{SalesOrderId, SalesOrderLineId, SalesReturnCaseId};
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::{
    AcceptanceFulfillmentAllocation, FulfillmentFactType, FulfillmentResult, ServiceFulfillment,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_returns::entity::returns::{
    ResolutionMode, ReturnRoute, SalesReturnCase, SalesReturnCaseStatus, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use super::return_closure::{complete_sales_return, guard_sales_order, refresh_sales_money_progress};
use crate::Result;

/// 验收过账后按替换批次净验收量结案已完成补发、重做的售后单。
pub async fn sync_reship_return_completion(
    db: &Database,
    sales_order_id: &SalesOrderId,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    let cases = db.sales_return_cases().find_active_by_sales_order(sales_order_id, executor).await?;
    let candidates: Vec<_> = cases
        .into_iter()
        .filter(|case| {
            case.resolution_mode == ResolutionMode::Reship
                && case.stable.status() == SalesReturnCaseStatus::Processing
        })
        .collect();
    if candidates.is_empty() {
        return Ok(());
    }
    let case_ids: Vec<_> = candidates.iter().map(|case| SalesReturnCaseId::new(&case.base.id)).collect();
    let lines = db.sales_return_lines().find_lines_by_cases(&case_ids, executor).await?;
    let accepted = load_reship_acceptance(db, sales_order_id, &lines, executor).await?;
    let mut completing = Vec::new();
    for case in candidates {
        let lines: Vec<_> =
            lines.iter().filter(|line| line.sales_return_case_id.as_ref() == case.base.id).collect();
        if case.return_route == ReturnRoute::CompanyWarehouse
            && !lines.iter().all(|line| line.is_warehouse_fully_received())
        {
            continue;
        }
        if case_reship_accepted(&case.base.id, &lines, &accepted) {
            completing.push(case);
        }
    }
    if !completing.is_empty() {
        guard_sales_order(db, sales_order_id, actor.id(), executor).await?;
        for mut case in completing {
            complete_sales_return(db, &mut case, actor, executor).await?;
        }
        refresh_sales_money_progress(db, sales_order_id, actor, executor).await?;
    }
    Ok(())
}

pub(super) async fn reship_accepted(
    db: &Database,
    case: &SalesReturnCase,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<bool> {
    let accepted = load_reship_acceptance(db, &case.sales_order_id, lines, executor).await?;
    Ok(case_reship_accepted(&case.base.id, &lines.iter().collect::<Vec<_>>(), &accepted))
}

type ReshipAcceptance = HashMap<String, HashMap<SalesOrderLineId, Quantity>>;
type FactSource = (String, String, SalesOrderLineId);

fn case_reship_accepted(case_id: &str, lines: &[&SalesReturnLine], accepted: &ReshipAcceptance) -> bool {
    if lines.is_empty() || lines.iter().any(|line| !line.is_fully_reshipped()) {
        return false;
    }
    let Some(accepted_for_case) = accepted.get(case_id) else {
        return false;
    };
    let mut required = HashMap::new();
    for line in lines {
        *required.entry(&line.sales_order_line_id).or_default() += line.requested_quantity.to_decimal();
    }
    required.into_iter().all(|(id, quantity)| {
        accepted_for_case.get(id).is_some_and(|accepted| accepted.to_decimal() >= quantity)
    })
}

async fn load_reship_acceptance(
    db: &Database,
    sales_order_id: &SalesOrderId,
    lines: &[SalesReturnLine],
    executor: &mut dyn Executor,
) -> Result<ReshipAcceptance> {
    let case_ids: HashSet<&str> = lines.iter().map(|line| line.sales_return_case_id.as_ref()).collect();
    if case_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let sales_line_ids: Vec<_> = lines
        .iter()
        .map(|line| line.sales_order_line_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let fulfillment = db.fulfillment();
    let replacement_deliveries: HashMap<_, _> = fulfillment
        .list_acceptance_eligible_deliveries(sales_order_id, executor)
        .await?
        .into_iter()
        .filter_map(|delivery| {
            let case_id = delivery.reship_return_case_id?;
            case_ids.contains(case_id.as_ref()).then_some((delivery.base.id.into(), case_id))
        })
        .collect();
    let delivery_ids: Vec<_> = replacement_deliveries.keys().cloned().collect();
    let delivery_sources: Vec<FactSource> = fulfillment
        .delivery_lines_by_delivery_ids(&delivery_ids, executor)
        .await?
        .into_iter()
        .filter_map(|line| {
            let case_id = replacement_deliveries.get(&line.delivery_id)?;
            Some((line.base.id, case_id.to_string(), line.sales_order_line_id))
        })
        .collect();

    let electronic_sources = fulfillment
        .list_confirmed_electronic_deliveries(&sales_line_ids, executor)
        .await?
        .into_iter()
        .filter(|record| record.result != FulfillmentResult::Failure)
        .filter_map(|record| {
            let case_id = record.fact.source_reference?;
            (record.fact.reason_code.as_deref() == Some("RESHIP") && case_ids.contains(case_id.as_str()))
                .then_some((record.base.id, case_id, record.sales_order_line_id))
        })
        .collect();
    let service_sources = fulfillment
        .list_confirmed_service_fulfillments(&sales_line_ids, executor)
        .await?
        .into_iter()
        .filter(ServiceFulfillment::is_acceptance_eligible)
        .filter_map(|record| {
            let case_id = record.fact.source_reference?;
            (record.fact.reason_code.as_deref() == Some("RESHIP") && case_ids.contains(case_id.as_str()))
                .then_some((record.base.id, case_id, record.sales_order_line_id))
        })
        .collect();

    let mut result = HashMap::new();
    for (fact_type, sources) in [
        (FulfillmentFactType::Delivery, delivery_sources),
        (FulfillmentFactType::ElectronicDelivery, electronic_sources),
        (FulfillmentFactType::ServiceFulfillment, service_sources),
    ] {
        let source_ids: Vec<_> = sources.iter().map(|source| source.0.clone()).collect();
        let allocations =
            fulfillment.allocations_by_fulfillment_fact(fact_type, &source_ids, executor).await?;
        let mut by_fact: HashMap<_, Vec<_>> = HashMap::new();
        for allocation in allocations {
            by_fact.entry(allocation.fulfillment_line_id.clone()).or_default().push(allocation);
        }
        for (fact_id, case_id, sales_line_id) in sources {
            let allocations = by_fact.get(&fact_id).map(Vec::as_slice).unwrap_or_default();
            let net = AcceptanceFulfillmentAllocation::net_quantity_for_fact(allocations, &fact_id)?;
            let accepted: &mut HashMap<_, Quantity> = result.entry(case_id).or_default();
            let quantity = if let Some(current) = accepted.get(&sales_line_id) {
                Quantity::try_from(current.to_decimal() + net.to_decimal())?
            } else {
                net
            };
            accepted.insert(sales_line_id, quantity);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use erp_core::ids::SalesReturnLineId;
    use erp_returns::entity::returns::SalesReturnLineData;

    use super::*;

    fn replacement_line(id: &str, quantity: &str) -> SalesReturnLine {
        let quantity = quantity.parse().unwrap();
        SalesReturnLine::new(
            SalesReturnLineId::new(id),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new("case"),
                sales_order_line_id: SalesOrderLineId::new("sales-line"),
                source_fulfillment_fact_type: Some("DELIVERY".into()),
                source_fulfillment_line_id: Some(id.into()),
                source_delivery_id: Some("delivery".into()),
                requested_quantity: quantity,
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: quantity,
            },
        )
        .unwrap()
    }

    #[test]
    fn completion_requires_net_reacceptance_of_all_replacements_for_the_same_case() {
        let first = replacement_line("return-line-1", "2");
        let second = replacement_line("return-line-2", "3");
        let lines = [&first, &second];
        let sales_line = first.sales_order_line_id.clone();
        let accepted = HashMap::from([
            ("case".into(), HashMap::from([(sales_line.clone(), "4".parse().unwrap())])),
            ("other-case".into(), HashMap::from([(sales_line.clone(), "5".parse().unwrap())])),
        ]);
        assert!(!case_reship_accepted("case", &lines, &accepted));
        let accepted = HashMap::from([("case".into(), HashMap::from([(sales_line, "5".parse().unwrap())]))]);
        assert!(case_reship_accepted("case", &lines, &accepted));
        let mut incomplete = second.clone();
        incomplete.reshipped_quantity = "2".parse().unwrap();
        assert!(!case_reship_accepted("case", &[&first, &incomplete], &accepted));
    }
}
