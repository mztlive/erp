//! 无实物退货按原履约与采购行核对已冲减的商品成本。

use std::collections::HashMap;

use erp_core::ids::{
    ProcurementConfirmationLineId, PurchaseOrderId, PurchaseOrderRevisionLineId, PurchaseReturnOrderId,
    SupplierAccountId,
};
use erp_core::money::{Quantity, Rate, UnitPrice, line_amounts};
use erp_finance::repository::CostExt;
use erp_finance::repository::prelude::CostEntryRepositoryExt;
use erp_fulfillment::entity::fulfillment::FulfillmentFactType;
use erp_fulfillment::repository::FulfillmentExt;
use erp_procurement::entity::purchase_order::{PurchaseOrder, PurchaseOrderRevisionLine};
use erp_procurement::repository::PurchaseOrderExt;
use erp_returns::entity::returns::{
    PurchaseReturnOrder, PurchaseReturnStatus, ReturnMode, ReturnRoute, SalesReturnLine,
};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use mongodb::Database;
use persistence_core::Executor;

use super::super::sales_return::parse_fact_type;
use crate::Result;

pub(in crate::reverse_flow) const SALES_NO_PHYSICAL_COST: &str = "sales_return_no_physical";

pub(in crate::reverse_flow) async fn resolve_no_physical_sales_unit_cost(
    db: &Database,
    line: &SalesReturnLine,
    executor: &mut dyn Executor,
) -> Result<Option<(UnitPrice, Rate, Option<SupplierAccountId>)>> {
    let Some((purchase_id, source)) = original_electronic_or_service_purchase(db, line, executor).await?
    else {
        return Ok(None);
    };
    let Some(purchase) = db.purchase_orders().find_by_id(purchase_id.as_ref(), executor).await? else {
        return Ok(None);
    };
    Ok(source.unit_cost_gross.map(|cost| (cost, tax_rate(&source), Some(purchase.supplier_id))))
}

pub(in crate::reverse_flow) async fn load_no_physical_reversed_cost(
    db: &Database,
    order: &PurchaseReturnOrder,
    purchase: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<NoPhysicalReversedCost> {
    let mut reversed = NoPhysicalReversedCost::default();
    let Some(case_id) = order.sales_return_case_id.as_ref() else {
        return Ok(reversed);
    };
    let Some(case) = db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await? else {
        return Ok(reversed);
    };
    if case.return_route != ReturnRoute::NoPhysicalReturn {
        return Ok(reversed);
    }
    let entries = db
        .cost_entries()
        .list_product_reductions_by_source(SALES_NO_PHYSICAL_COST, case_id.as_ref(), executor)
        .await?;
    let gross_by_line: HashMap<_, _> = entries
        .into_iter()
        .filter(|entry| entry.supplier_id.as_ref() == Some(&purchase.supplier_id))
        .map(|entry| (entry.source_line_id, entry.gross_amount))
        .collect();
    if gross_by_line.is_empty() {
        return Ok(reversed);
    }

    let sales_return_lines =
        db.sales_return_lines().find_lines_by_cases(std::slice::from_ref(case_id), executor).await?;
    for line in &sales_return_lines {
        let Some(gross) = gross_by_line.get(&line.base.id) else {
            continue;
        };
        let Some((purchase_id, source)) = original_electronic_or_service_purchase(db, line, executor).await?
        else {
            continue;
        };
        if purchase_id != order.purchase_order_id {
            continue;
        }
        if let Some(cost) = source.unit_cost_gross
            && line_amounts(cost, line.requested_quantity, tax_rate(&source)).0 == *gross
        {
            reversed.add(&source, line.requested_quantity)?;
        }
    }

    let previous_order_ids: Vec<_> = db
        .purchase_return_orders()
        .find_by_sales_return_case(case_id, executor)
        .await?
        .into_iter()
        .filter(|previous| {
            previous.base.id != order.base.id
                && previous.purchase_order_id == order.purchase_order_id
                && previous.return_mode == ReturnMode::NoPhysicalReturn
                && matches!(
                    previous.stable.status(),
                    PurchaseReturnStatus::Returned | PurchaseReturnStatus::Completed
                )
        })
        .map(|previous| PurchaseReturnOrderId::new(previous.base.id))
        .collect();
    let previous_lines =
        db.purchase_return_lines().find_lines_by_orders(&previous_order_ids, executor).await?;
    let revision_line_ids: Vec<_> =
        previous_lines.iter().map(|line| line.purchase_order_revision_line_id.to_string()).collect();
    let previous_revisions: HashMap<_, _> = db
        .purchase_order_revision_lines()
        .list_active_by_ids(&revision_line_ids, executor)
        .await?
        .into_iter()
        .map(|line| (line.base.id.clone(), line))
        .collect();
    for line in previous_lines {
        if let Some(source) = previous_revisions.get(line.purchase_order_revision_line_id.as_ref()) {
            reversed.consume(source, line.return_quantity)?;
        }
    }
    Ok(reversed)
}

async fn original_electronic_or_service_purchase(
    db: &Database,
    line: &SalesReturnLine,
    executor: &mut dyn Executor,
) -> Result<Option<(PurchaseOrderId, PurchaseOrderRevisionLine)>> {
    let Some(fact_id) = line.source_fulfillment_line_id.as_deref() else {
        return Ok(None);
    };
    let source = match parse_fact_type(line.source_fulfillment_fact_type.as_deref())? {
        FulfillmentFactType::ElectronicDelivery => db
            .electronic_deliveries()
            .find_by_id(fact_id, executor)
            .await?
            .map(|fact| (fact.purchase_order_id, fact.purchase_line_sales_allocation_id)),
        FulfillmentFactType::ServiceFulfillment => db
            .service_fulfillments()
            .find_by_id(fact_id, executor)
            .await?
            .map(|fact| (fact.purchase_order_id, fact.purchase_line_sales_allocation_id)),
        FulfillmentFactType::Delivery => None,
    };
    let Some((purchase_id, allocation_id)) = source else {
        return Ok(None);
    };
    let Some(allocation) =
        db.purchase_line_sales_allocations().find_by_id(allocation_id.as_ref(), executor).await?
    else {
        return Ok(None);
    };
    let revision_line = db
        .purchase_order_revision_lines()
        .find_by_id(allocation.purchase_order_revision_line_id.as_ref(), executor)
        .await?;
    Ok(revision_line.map(|line| (purchase_id, line)))
}

fn tax_rate(line: &PurchaseOrderRevisionLine) -> Rate {
    line.input_tax_rate.unwrap_or_else(|| "0".parse().expect("零税率合法"))
}

#[derive(Debug, PartialEq, Eq, Hash)]
enum SourceLine {
    Confirmation(ProcurementConfirmationLineId),
    Revision(PurchaseOrderRevisionLineId),
}

impl From<&PurchaseOrderRevisionLine> for SourceLine {
    fn from(line: &PurchaseOrderRevisionLine) -> Self {
        match &line.procurement_confirmation_line_id {
            Some(confirmation) => Self::Confirmation(confirmation.clone()),
            None => Self::Revision(PurchaseOrderRevisionLineId::new(&line.base.id)),
        }
    }
}

#[derive(Default)]
pub(in crate::reverse_flow) struct NoPhysicalReversedCost(HashMap<SourceLine, Quantity>);

impl NoPhysicalReversedCost {
    fn add(&mut self, line: &PurchaseOrderRevisionLine, quantity: Quantity) -> Result<()> {
        match self.0.entry(line.into()) {
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                *entry.get_mut() = Quantity::try_from(entry.get().to_decimal() + quantity.to_decimal())?;
            },
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(quantity);
            },
        }
        Ok(())
    }

    pub(in crate::reverse_flow) fn consume(
        &mut self,
        line: &PurchaseOrderRevisionLine,
        quantity: Quantity,
    ) -> Result<Option<Quantity>> {
        let Some(reversed) = self.0.get_mut(&line.into()) else {
            return Ok(Some(quantity));
        };
        let covered = (*reversed).min(quantity);
        *reversed = Quantity::try_from(reversed.to_decimal() - covered.to_decimal())?;
        if covered == quantity {
            return Ok(None);
        }
        Ok(Some(Quantity::try_from(quantity.to_decimal() - covered.to_decimal())?))
    }
}
