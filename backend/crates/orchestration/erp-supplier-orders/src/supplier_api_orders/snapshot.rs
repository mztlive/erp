use erp_procurement::entity::purchase_order::PurchaseOrderRevisionLine;
use erp_procurement::repository::PurchaseOrderExt;
pub(super) use erp_supply::api_order::ApiOrderRequestSnapshot as ExecutionSnapshot;
use erp_supply::api_order::{ApiOrderExecution, ApiOrderSourceLine, FrozenLinePurchaseTerms};
use erp_supply::ports::connector::common::SupplierSku;
use erp_supply::ports::connector::order::{OrderLine, Recipient};
use erp_supply::repository::SupplierOfferingExt;
use persistence_core::NoTransaction;

use super::SupplierApiOrderProcess;
use crate::Result;

impl SupplierApiOrderProcess {
    pub(super) async fn build_snapshot(&self, execution: &ApiOrderExecution) -> Result<ExecutionSnapshot> {
        let purchase_lines = self
            .db
            .purchase_order()
            .list_revision_lines(&execution.purchase_order_revision_id.clone().into(), &mut NoTransaction)
            .await?;
        let budget = self.approved_budget(execution, &purchase_lines).await?;

        let mut lines = Vec::new();
        let mut source_purchase_terms = Vec::new();
        let mut recipient = None;
        let mut expected_delivery_date = None;
        for source in &execution.source_lines {
            let line = purchase_lines
                .iter()
                .find(|line| line.base.id == source.purchase_order_revision_line_id)
                .ok_or_else(crate::errors::messages::supplier_api_orders::procurement_not_found)?;
            let value = if source.delivery_allocation_index == u32::MAX {
                self.warehouse_recipient(execution).await?
            } else {
                recipient_for(line, source.delivery_allocation_index)?
            };
            recipient.get_or_insert(value);
            expected_delivery_date = line.expected_delivery_date;

            let (order_line, source_terms) = self.order_line(execution, source, line).await?;
            lines.push(order_line);
            source_purchase_terms.push(source_terms);
        }

        Ok(ExecutionSnapshot {
            recipient: recipient
                .ok_or_else(crate::errors::messages::supplier_api_orders::procurement_line_blocked)?,
            lines,
            approved_total: budget.approved_total,
            approved_budget: Some(budget),
            source_purchase_terms,
            expected_delivery_date,
            context: None,
            choices: Vec::new(),
            selected_choice: None,
            actual_payable: None,
            requires_payment: false,
        })
    }

    async fn order_line(
        &self,
        execution: &ApiOrderExecution,
        source: &ApiOrderSourceLine,
        line: &PurchaseOrderRevisionLine,
    ) -> Result<(OrderLine, FrozenLinePurchaseTerms)> {
        let frozen = line
            .supplier_offering_source
            .as_ref()
            .ok_or_else(crate::errors::messages::supplier_api_orders::order_line_procurement_blocked)?;
        let terms = self
            .frozen_purchase_terms(
                source,
                frozen.supplier_offering_id.as_ref(),
                frozen.supplier_offering_revision_id.as_ref(),
                frozen.revision_version,
            )
            .await?;

        let offering = self
            .db
            .supplier_offerings()
            .find_by_id(frozen.supplier_offering_id.as_ref(), &mut NoTransaction)
            .await?
            .filter(|offering| {
                offering.supplier_id.as_ref() == execution.supplier_id
                    && offering
                        .source_connection_id
                        .as_ref()
                        .is_some_and(|id| id.as_ref() == execution.connection_id)
            })
            .ok_or_else(crate::errors::messages::supplier_api_orders::purchase_line_supplier_blocked)?;

        Ok((
            OrderLine {
                source_purchase_terms: terms.terms.clone(),
                line_id: source.fulfillment_item_id.clone(),
                sku: SupplierSku {
                    product_id: offering.supplier_product_code,
                    spec_id: offering.supplier_sku_code,
                },
                quantity: source.quantity,
                approved_unit_price: line
                    .unit_cost_gross
                    .ok_or_else(crate::errors::messages::supplier_api_orders::purchase_order_missing)?,
                attributes: Vec::new(),
            },
            terms,
        ))
    }

    async fn frozen_purchase_terms(
        &self,
        source: &ApiOrderSourceLine,
        offering: &str,
        revision_id: &str,
        revision_version: u64,
    ) -> Result<FrozenLinePurchaseTerms> {
        if source.supplier_offering_revision_id != revision_id {
            return Err(crate::errors::messages::supplier_api_orders::revision_mismatch());
        }
        let revision = self
            .db
            .supplier_offering_revisions()
            .find_by_id(revision_id, &mut NoTransaction)
            .await?
            .filter(|revision| {
                revision.supplier_offering_id.as_ref() == offering
                    && revision.base.version == revision_version
            })
            .ok_or_else(crate::errors::messages::supplier_api_orders::revision_not_found)?;
        if let Some(terms) = &revision.source_purchase_terms {
            terms.ensure_orderable_quantity(source.quantity)?;
        }
        Ok(FrozenLinePurchaseTerms {
            line_id: source.fulfillment_item_id.clone(),
            supplier_offering_revision_id: revision_id.into(),
            terms: revision.source_purchase_terms,
        })
    }

    pub(super) fn decode(&self, execution: &ApiOrderExecution) -> Result<ExecutionSnapshot> {
        let encrypted = execution
            .request_encrypted
            .as_ref()
            .ok_or_else(crate::errors::messages::supplier_api_orders::decode_supplier_blocked)?;
        serde_json::from_str(&self.codec.decrypt(encrypted)?)
            .map_err(|_| crate::errors::messages::supplier_api_orders::request_read_unreadable())
    }

    pub(super) fn encode(
        &self,
        execution: &mut ApiOrderExecution,
        snapshot: &ExecutionSnapshot,
    ) -> Result<()> {
        let text = serde_json::to_string(snapshot)
            .map_err(|_| crate::errors::messages::supplier_api_orders::request_save_unavailable())?;
        execution.request_encrypted = Some(self.codec.encrypt(&text)?);
        Ok(())
    }

    async fn warehouse_recipient(&self, execution: &ApiOrderExecution) -> Result<Recipient> {
        use erp_warehouse::WarehouseExt;
        let id = execution
            .warehouse_revision_id
            .as_ref()
            .ok_or_else(crate::errors::messages::supplier_api_orders::procurement_receiving_blocked)?;
        let revision = self.db.warehouse_revisions().find_by_id(id, &mut NoTransaction).await?.ok_or_else(
            crate::errors::messages::supplier_api_orders::warehouse_recipient_receiving_not_found,
        )?;
        let region = revision
            .region_code
            .ok_or_else(crate::errors::messages::supplier_api_orders::receiving_maintenance_blocked)?;
        Ok(Recipient {
            name: self.codec.decrypt(revision.contact.encrypted())?,
            phone: String::new(),
            region: region.as_str().into(),
            address: format!("{}{}", region.full_name(), self.codec.decrypt(revision.address.encrypted())?),
            geocoded_address: None,
            supplier_address: None,
        })
    }
}

fn recipient_for(line: &PurchaseOrderRevisionLine, index: u32) -> Result<Recipient> {
    let index = usize::try_from(index)
        .map_err(|_| crate::errors::messages::supplier_api_orders::procurement_address_invalid())?;
    let row = line
        .delivery_allocations
        .get(index)
        .ok_or_else(crate::errors::messages::supplier_api_orders::purchase_order_shipping_address_blocked)?;
    Ok(Recipient {
        name: row.recipient.clone(),
        phone: row.phone.clone(),
        region: row.region_code.as_str().into(),
        address: row.full_address(),
        geocoded_address: None,
        supplier_address: None,
    })
}
