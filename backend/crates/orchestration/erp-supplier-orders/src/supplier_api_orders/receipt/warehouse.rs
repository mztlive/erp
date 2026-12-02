use std::collections::BTreeMap;

use erp_core::common::time::Instant;
use erp_core::money::Quantity;
use erp_fulfillment::entity::fulfillment::PurchaseReceiptState;
use erp_procurement::entity::purchase_order::PurchaseOrderRevisionLine;
use erp_supply::api_order::ApiOrderExecution;

use super::evidence::{WarehouseReceiptFacts, add, received_map, zero};
use crate::Result;

impl WarehouseReceiptFacts {
    pub(super) fn quantities(&self, execution: &ApiOrderExecution) -> Result<BTreeMap<String, Quantity>> {
        let mut received = received_map();
        for source in &execution.source_lines {
            let original = self
                .purchase_lines
                .iter()
                .find(|line| line.base.id == source.purchase_order_revision_line_id)
                .ok_or_else(crate::errors::messages::supplier_api_orders::quantities_procurement_missing)?;
            let approved = self.approved_quantity(original)?;
            let qualified = self.qualified_quantity(execution, &original.base.id)?;
            // 只有原采购行全部实收才证明该行每个执行组均收到；不对部分入库猜分子单。
            if qualified != approved {
                return Err(crate::errors::messages::supplier_api_orders::quantities_procurement_blocked());
            }
            received.insert(source.fulfillment_item_id.clone(), source.quantity);
        }
        Ok(received)
    }

    fn approved_quantity(&self, original: &PurchaseOrderRevisionLine) -> Result<Quantity> {
        let approved = original
            .quantity
            .ok_or_else(crate::errors::messages::supplier_api_orders::procurement_quantity_missing)?;
        let mut grouped = zero();
        for group in self.executions.iter().filter(|group| group.superseded_by_purchase_revision_id.is_none())
        {
            for row in group
                .source_lines
                .iter()
                .filter(|row| row.purchase_order_revision_line_id == original.base.id)
            {
                add(&mut grouped, row.quantity)?;
            }
        }

        if grouped != approved {
            return Err(crate::errors::messages::supplier_api_orders::procurement_quantity_mismatch());
        }
        Ok(approved)
    }

    fn qualified_quantity(&self, execution: &ApiOrderExecution, original_line: &str) -> Result<Quantity> {
        let mut qualified = zero();
        for line in
            self.lines.iter().filter(|line| line.purchase_order_revision_line_id.as_ref() == original_line)
        {
            let receipt = self
                .receipts
                .iter()
                .find(|receipt| receipt.base.id == line.purchase_receipt_id.as_ref())
                .ok_or_else(crate::errors::messages::supplier_api_orders::qualified_quantity_blocked)?;
            if receipt.purchase_order_id.as_ref() != execution.purchase_order_id
                || receipt.warehouse_id.as_ref() != self.warehouse_id
                || receipt.status != PurchaseReceiptState::Posted
                || receipt.posted_at.is_none_or(|at| at > Instant::now())
                || line.received_quantity != line.qualified_quantity
                || line.rejected_quantity != zero()
            {
                return Err(crate::errors::messages::supplier_api_orders::warehouse_supplier_owner_mismatch());
            }
            add(&mut qualified, line.qualified_quantity)?;
        }
        Ok(qualified)
    }
}
