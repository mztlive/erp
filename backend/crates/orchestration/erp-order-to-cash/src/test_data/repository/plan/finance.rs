use std::collections::BTreeSet;

use mongodb::bson::{Bson, Document, doc};

use super::{Builder, by, contains, deleted};
use crate::Result;
use crate::test_data::repository::exists;

impl Builder<'_> {
    pub(super) async fn financial_sources(
        &mut self,
        sales: &[String],
        purchases: &[String],
        documents: &[String],
    ) -> Result<Vec<String>> {
        let receivables = self.owned("receivable_accounts", "sales_order_id", sales).await?;
        let receivable_entries = self
            .financial_entries("应收", "receivable_entries", "receivable_account_id", &receivables, sales)
            .await?;
        let mut result = self.customer_receipts(&receivable_entries).await?;

        let requests = self
            .rows(
                "sales_invoice_requests",
                doc! { "$or": [by("sales_order_id", sales), by("receivable_account_id", &receivables)] },
            )
            .await?;
        for row in requests.iter().filter(|row| !deleted(row)) {
            let outside =
                outside(row, "sales_order_id", sales) || outside(row, "receivable_account_id", &receivables);
            self.item(
                "开票申请",
                number(row, "request_no"),
                1,
                outside.then_some("开票申请涉及本批之外的销售单或应收，请先核对"),
            );
        }
        let requests = self.add("sales_invoice_requests", &requests)?;
        result.extend(self.sales_invoices(&receivables, &requests).await?);
        result.extend(requests);

        let payables = self.owned("payable_accounts", "source_document_id", documents).await?;
        let payable_entries = self
            .financial_entries("应付", "payable_entries", "payable_account_id", &payables, documents)
            .await?;
        for (collection, filter, label) in [
            ("payment_allocations", by("payable_entry_id", &payable_entries), "付款核销"),
            ("purchase_invoice_allocations", by("payable_account_id", &payables), "进项发票"),
            ("purchase_payment_requests", by("lines.purchase_order_id", purchases), "采购付款申请"),
            (
                "supplier_payments",
                by("pending_allocations.payable_entry_id", &payable_entries),
                "供应商付款单",
            ),
        ] {
            if exists(self.db, collection, filter, self.executor).await? {
                self.item(label, "", 1, Some("涉及采购结算记录，请由财务负责人核对"));
            }
        }
        result.extend(receivables);
        result.extend(payables);
        Ok(result)
    }

    async fn financial_entries(
        &mut self,
        label: &str,
        collection: &str,
        account_field: &str,
        accounts: &[String],
        documents: &[String],
    ) -> Result<Vec<String>> {
        let entries = self.rows(collection, by(account_field, accounts)).await?;
        let has_adjustments = entries.iter().filter(|row| !deleted(row)).any(|row| {
            row.get_str("entry_type").ok() != Some("original")
                || outside(row, "source_document_id", documents)
        });
        if !accounts.is_empty() {
            self.item(
                label,
                "",
                accounts.len(),
                has_adjustments.then_some("涉及冲减或其他来源分录，请由财务负责人核对"),
            );
        }
        self.add(collection, &entries)
    }

    async fn customer_receipts(&mut self, entries: &[String]) -> Result<Vec<String>> {
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let linked = self.rows("receipt_allocations", by("receivable_entry_id", entries)).await?;
        let linked_ids = referenced_ids(&linked, "customer_receipt_id");
        let receipts = self.rows(
            "customer_receipts",
            doc! { "$or": [by("id", &linked_ids), by("pending_allocations.receivable_entry_id", entries)] },
        ).await?;
        let ids = referenced_ids(&receipts, "id");
        let allocations = self.rows("receipt_allocations", by("customer_receipt_id", &ids)).await?;
        if linked.iter().filter(|row| !deleted(row)).any(|row| outside(row, "customer_receipt_id", &ids)) {
            self.item("回款核销", "", 1, Some("回款核销缺少可核对的回款单，请先核对"));
        }
        for receipt in receipts.iter().filter(|row| !deleted(row)) {
            let receipt_id = receipt.get_str("id").unwrap_or_default();
            let shared = has_outside_allocations(receipt, &allocations, entries);
            let correction = allocations.iter().filter(|row| !deleted(row)).any(|row| {
                row.get_str("customer_receipt_id").ok() == Some(receipt_id)
                    && row.get("reverses_allocation_id").is_some_and(|value| *value != Bson::Null)
            });
            let blocker = if shared {
                Some("回款单同时核销本批之外的应收，请先核对")
            } else if correction {
                Some("回款单已有反向核销，请由财务负责人核对")
            } else {
                None
            };
            self.item("客户回款单", number(receipt, "receipt_no"), 1, blocker);
        }
        for (collection, filter, label) in [
            (
                "customer_refunds",
                doc! { "$or": [by("original_receipt_id", &ids), by("original_receivable_entry_id", entries)] },
                "客户退款单",
            ),
            ("receipt_reversals", by("original_customer_receipt_id", &ids), "回款冲正单"),
            (
                "receivable_entry_offsets",
                doc! { "$or": [by("increase_entry_id", entries), by("decrease_entry_id", entries)] },
                "应收冲抵",
            ),
        ] {
            if exists(self.db, collection, filter, self.executor).await? {
                self.item(label, "", 1, Some("涉及退款、冲正或冲抵，请由财务负责人核对"));
            }
        }
        self.add("receipt_allocations", &allocations)?;
        self.add("customer_receipts", &receipts)
    }

    async fn sales_invoices(&mut self, accounts: &[String], requests: &[String]) -> Result<Vec<String>> {
        if accounts.is_empty() && requests.is_empty() {
            return Ok(Vec::new());
        }
        let linked = self.rows("sales_invoice_allocations", by("receivable_account_id", accounts)).await?;
        let linked_ids = referenced_ids(&linked, "invoice_id");
        let invoices = self
            .rows(
                "invoices",
                doc! { "$or": [by("id", &linked_ids), by("sales_invoice_request_id", requests)] },
            )
            .await?;
        let ids = referenced_ids(&invoices, "id");
        let allocations = self.rows("sales_invoice_allocations", by("invoice_id", &ids)).await?;
        if linked.iter().filter(|row| !deleted(row)).any(|row| outside(row, "invoice_id", &ids)) {
            self.item("发票分配", "", 1, Some("发票分配缺少可核对的发票，请先核对"));
        }
        for invoice in invoices.iter().filter(|row| !deleted(row)) {
            let id = invoice.get_str("id").unwrap_or_default();
            let shared = invoice.get_str("invoice_direction").ok() != Some("sales")
                || optional_outside(invoice, "sales_invoice_request_id", requests)
                || allocations.iter().any(|row| {
                    !deleted(row)
                        && row.get_str("invoice_id").ok() == Some(id)
                        && outside(row, "receivable_account_id", accounts)
                });
            let blocker = if shared {
                Some("发票涉及本批之外的开票申请或应收，请先核对")
            } else if invoice.get("original_invoice_id").is_some_and(|value| *value != Bson::Null) {
                Some("发票涉及红冲，请由财务负责人核对")
            } else {
                None
            };
            self.item("销项发票", number(invoice, "invoice_no"), 1, blocker);
        }
        if exists(self.db, "invoices", by("original_invoice_id", &ids), self.executor).await? {
            self.item("销项红票", "", 1, Some("发票已有红冲记录，请由财务负责人核对"));
        }
        if exists(self.db, "purchase_invoice_allocations", by("invoice_id", &ids), self.executor).await? {
            self.item("发票分配", "", 1, Some("发票涉及本批之外的应付，请先核对"));
        }
        self.add("sales_invoice_allocations", &allocations)?;
        self.add("invoices", &invoices)
    }

    pub(super) async fn costs(&mut self, sales: &[String], documents: &[String]) -> Result<()> {
        let linked = self.rows("cost_allocations", by("sales_order_id", sales)).await?;
        let linked_ids = referenced_ids(&linked, "cost_entry_id");
        let entries = self
            .rows(
                "cost_entries",
                doc! { "$or": [by("id", &linked_ids), by("source_document_id", documents)] },
            )
            .await?;
        let ids = referenced_ids(&entries, "id");
        let allocations = self.rows("cost_allocations", by("cost_entry_id", &ids)).await?;
        let shared = linked.iter().filter(|row| !deleted(row)).any(|row| outside(row, "cost_entry_id", &ids))
            || allocations
                .iter()
                .filter(|row| !deleted(row))
                .any(|row| outside(row, "sales_order_id", sales))
            || entries.iter().filter(|row| !deleted(row)).any(|row| {
                outside(row, "source_document_id", documents)
                    || optional_outside(row, "adjusts_cost_entry_id", &ids)
            })
            || exists(
                self.db,
                "cost_entries",
                doc! { "$and": [by("adjusts_cost_entry_id", &ids), { "id": { "$nin": &ids } }] },
                self.executor,
            )
            .await?;
        if !entries.is_empty() || !linked.is_empty() {
            self.item(
                "成本记录",
                "",
                entries.len(),
                shared.then_some("成本涉及本批之外的单据、分摊或调整，请由财务负责人核对"),
            );
        }
        self.add("cost_allocations", &allocations)?;
        self.add("cost_entries", &entries)?;
        Ok(())
    }
}

fn number<'a>(row: &'a Document, field: &str) -> &'a str {
    row.get_str(field).unwrap_or_default()
}

fn outside(row: &Document, field: &str, ids: &[String]) -> bool {
    row.get_str(field).map_or(true, |id| !contains(ids, id))
}

fn optional_outside(row: &Document, field: &str, ids: &[String]) -> bool {
    row.get(field).is_some_and(|value| *value != Bson::Null) && outside(row, field, ids)
}

fn referenced_ids(rows: &[Document], field: &str) -> Vec<String> {
    rows.iter()
        .filter(|row| !deleted(row))
        .filter_map(|row| row.get_str(field).ok().map(str::to_owned))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn has_outside_allocations(receipt: &Document, allocations: &[Document], entries: &[String]) -> bool {
    let id = receipt.get_str("id").unwrap_or_default();
    let outside_allocations = allocations.iter().any(|row| {
        !deleted(row)
            && row.get_str("customer_receipt_id").ok() == Some(id)
            && outside(row, "receivable_entry_id", entries)
    });
    outside_allocations
        || match receipt.get("pending_allocations") {
            Some(Bson::Array(lines)) => lines.iter().any(|line| {
                line.as_document().is_none_or(|row| outside(row, "receivable_entry_id", entries))
            }),
            None | Some(Bson::Null) => false,
            Some(_) => true,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_every_posted_and_pending_receipt_allocation_to_be_in_the_batch() {
        let entries = [String::from("entry-1"), String::from("entry-2")];
        let receipt =
            doc! { "id": "receipt-1", "pending_allocations": [{ "receivable_entry_id": "entry-1" }] };
        let mut allocations = vec![
            doc! {"customer_receipt_id": "receipt-1", "receivable_entry_id": "entry-1"},
            doc! {"customer_receipt_id": "receipt-1", "receivable_entry_id": "entry-2"},
            doc! {"customer_receipt_id": "other-receipt", "receivable_entry_id": "other-entry"},
        ];
        assert!(!has_outside_allocations(&receipt, &allocations, &entries));

        allocations.push(doc! {"customer_receipt_id": "receipt-1", "receivable_entry_id": "other-entry"});
        assert!(has_outside_allocations(&receipt, &allocations, &entries));

        let pending =
            doc! { "id": "receipt-1", "pending_allocations": [{ "receivable_entry_id": "other-entry" }] };
        assert!(has_outside_allocations(&pending, &[], &entries));
    }
}
