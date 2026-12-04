//! 批量装载并验证售后明细引用的履约事实和验收分配。

use std::collections::{HashMap, HashSet};

use erp_core::ids::SalesOrderId;
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::{
    AcceptanceFulfillmentAllocation, Delivery, DeliveryLine, DeliveryType, ElectronicDelivery,
    FulfillmentFactType, ServiceFulfillment,
};
use erp_fulfillment::repository::FulfillmentExt;
use erp_read_fulfillment::fulfillment_center::purchase_source::FulfillmentPurchaseSource;
use erp_returns::entity::returns::SalesReturnLine;
use mongodb::Database;
use persistence_core::Executor;

use super::parse_fact_type;
use crate::{Error, Result};

pub(super) struct SourceLine<'a> {
    pub line: &'a SalesReturnLine,
    pub kind: FulfillmentFactType,
    pub id: &'a str,
}

impl<'a> SourceLine<'a> {
    pub fn new(line: &'a SalesReturnLine) -> Result<Self> {
        let kind = parse_fact_type(line.source_fulfillment_fact_type.as_deref())?;
        let id = line
            .source_fulfillment_line_id
            .as_deref()
            .ok_or_else(crate::errors::messages::reverse_flow::selection_return_invalid)?;
        Ok(Self { line, kind, id })
    }
}

pub(super) struct SourceRecords {
    deliveries: HashMap<String, Delivery>,
    delivery_lines: HashMap<String, DeliveryLine>,
    electronic: HashMap<String, ElectronicDelivery>,
    service: HashMap<String, ServiceFulfillment>,
}

pub(super) struct ValidatedReturnFact {
    pub quantity: Quantity,
    pub delivery_type: Option<DeliveryType>,
    pub purchase_source: FulfillmentPurchaseSource,
}

impl SourceRecords {
    pub async fn load(
        db: &Database,
        sources: &[SourceLine<'_>],
        executor: &mut dyn Executor,
    ) -> Result<Self> {
        let delivery_lines = db
            .delivery_lines()
            .list_active_by_ids(&source_ids(sources, FulfillmentFactType::Delivery), executor)
            .await?;
        let delivery_ids: Vec<_> = delivery_lines
            .iter()
            .map(|line| line.delivery_id.as_ref())
            .collect::<HashSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let deliveries = db.deliveries().list_active_by_ids(&delivery_ids, executor).await?;
        let electronic = db
            .electronic_deliveries()
            .list_active_by_ids(&source_ids(sources, FulfillmentFactType::ElectronicDelivery), executor)
            .await?;
        let service = db
            .service_fulfillments()
            .list_active_by_ids(&source_ids(sources, FulfillmentFactType::ServiceFulfillment), executor)
            .await?;

        Ok(Self {
            deliveries: deliveries.into_iter().map(|row| (row.base.id.clone(), row)).collect(),
            delivery_lines: delivery_lines.into_iter().map(|row| (row.base.id.clone(), row)).collect(),
            electronic: electronic.into_iter().map(|row| (row.base.id.clone(), row)).collect(),
            service: service.into_iter().map(|row| (row.base.id.clone(), row)).collect(),
        })
    }

    pub fn validate(
        &self,
        source: &SourceLine<'_>,
        sales_order_id: &SalesOrderId,
    ) -> Result<ValidatedReturnFact> {
        let fact = self.match_source(source, sales_order_id)?;
        let sales_order_line_id = &source.line.sales_order_line_id;
        let (quantity, delivery_type) = match fact {
            MatchedReturnFact::Delivery(delivery, line) => (
                delivery.acceptance_quantity(line, sales_order_id, sales_order_line_id),
                Some(delivery.delivery_type),
            ),
            MatchedReturnFact::Electronic(record) => (record.acceptance_quantity(sales_order_line_id), None),
            MatchedReturnFact::Service(record) => (record.acceptance_quantity(sales_order_line_id), None),
        };
        let quantity = quantity.map_err(|error| Error::ValidationError(error.to_string()))?;
        Ok(ValidatedReturnFact { quantity, delivery_type, purchase_source: fact.purchase_source() })
    }

    // 历史行替换只取已记录的采购来源，当前履约资格由新明细重新校验。
    pub fn match_source(
        &self,
        source: &SourceLine<'_>,
        sales_order_id: &SalesOrderId,
    ) -> Result<MatchedReturnFact<'_>> {
        let source_delivery_id = source.line.source_delivery_id.as_deref();
        let (fact, sales_order_line_id) = match source.kind {
            FulfillmentFactType::Delivery => {
                let line = self
                    .delivery_lines
                    .get(source.id)
                    .ok_or_else(crate::errors::messages::reverse_flow::source_shipment_not_found)?;
                let delivery = self.deliveries.get(line.delivery_id.as_ref()).ok_or_else(
                    crate::errors::messages::reverse_flow::match_source_source_shipment_not_found,
                )?;
                if source_delivery_id != Some(delivery.base.id.as_str()) {
                    return Err(crate::errors::messages::reverse_flow::source_shipment_mismatch());
                }
                if delivery.sales_order_id != *sales_order_id {
                    return Err(crate::errors::messages::reverse_flow::source_shipment_invalid());
                }
                (MatchedReturnFact::Delivery(delivery, line), &line.sales_order_line_id)
            },
            FulfillmentFactType::ElectronicDelivery => {
                if source_delivery_id.is_some() {
                    return Err(crate::errors::messages::reverse_flow::shipment_disallowed());
                }
                let record = self
                    .electronic
                    .get(source.id)
                    .ok_or_else(crate::errors::messages::reverse_flow::source_record_not_found)?;
                (MatchedReturnFact::Electronic(record), &record.sales_order_line_id)
            },
            FulfillmentFactType::ServiceFulfillment => {
                if source_delivery_id.is_some() {
                    return Err(crate::errors::messages::reverse_flow::service_fulfillment_disallowed());
                }
                let record = self
                    .service
                    .get(source.id)
                    .ok_or_else(crate::errors::messages::reverse_flow::source_service_not_found)?;
                (MatchedReturnFact::Service(record), &record.sales_order_line_id)
            },
        };
        if sales_order_line_id != &source.line.sales_order_line_id {
            return Err(crate::errors::messages::reverse_flow::fulfillment_record_invalid());
        }
        Ok(fact)
    }
}

pub(super) enum MatchedReturnFact<'a> {
    Delivery(&'a Delivery, &'a DeliveryLine),
    Electronic(&'a ElectronicDelivery),
    Service(&'a ServiceFulfillment),
}

impl MatchedReturnFact<'_> {
    pub fn purchase_source(self) -> FulfillmentPurchaseSource {
        match self {
            Self::Delivery(delivery, line) => FulfillmentPurchaseSource::delivery(delivery, line),
            Self::Electronic(record) => {
                FulfillmentPurchaseSource::PurchaseOrder(record.purchase_order_id.clone())
            },
            Self::Service(record) => {
                FulfillmentPurchaseSource::PurchaseOrder(record.purchase_order_id.clone())
            },
        }
    }
}

pub(super) async fn load_net_accepted_quantities<'a>(
    db: &Database,
    sources: &[SourceLine<'a>],
    executor: &mut dyn Executor,
) -> Result<HashMap<(FulfillmentFactType, &'a str), Quantity>> {
    let mut quantities = HashMap::new();
    for kind in [
        FulfillmentFactType::Delivery,
        FulfillmentFactType::ElectronicDelivery,
        FulfillmentFactType::ServiceFulfillment,
    ] {
        let ids: HashSet<_> =
            sources.iter().filter(|source| source.kind == kind).map(|source| source.id).collect();
        if ids.is_empty() {
            continue;
        }
        let ids_for_query = ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
        let allocations =
            db.fulfillment().allocations_by_fulfillment_fact(kind, &ids_for_query, executor).await?;
        let mut allocations_by_id = HashMap::<_, Vec<_>>::new();
        for allocation in allocations {
            allocations_by_id.entry(allocation.fulfillment_line_id.clone()).or_default().push(allocation);
        }
        for id in ids {
            if let Some(allocations) = allocations_by_id.get(id) {
                let net = AcceptanceFulfillmentAllocation::net_quantity_for_fact(allocations, id)?;
                quantities.insert((kind, id), net);
            }
        }
    }
    Ok(quantities)
}

fn source_ids(sources: &[SourceLine<'_>], kind: FulfillmentFactType) -> Vec<String> {
    sources
        .iter()
        .filter(|source| source.kind == kind)
        .map(|source| source.id)
        .collect::<HashSet<_>>()
        .into_iter()
        .map(str::to_owned)
        .collect()
}
