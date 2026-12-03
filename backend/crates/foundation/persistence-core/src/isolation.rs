//! 隔离标记独立于业务状态。常规查询、聚合与写入统一排除已标记记录。

use mongodb::bson::{Bson, Document, doc};

pub const FIELD: &str = "test_data_batch_id";

// 仅这些集合允许写入隔离标记。主数据、共享库存及供应商资金账本、幂等回执不使用此标记。
pub fn supports(collection: &str) -> bool {
    matches!(
        collection,
        "sales_orders"
            | "sales_inquiries"
            | "sales_order_inquiry_sources"
            | "sales_order_lines"
            | "sales_order_working_copies"
            | "sales_order_working_copy_lines"
            | "sales_order_submissions"
            | "sales_order_submission_lines"
            | "sales_order_revisions"
            | "sales_order_revision_lines"
            | "sales_order_goods_service_line_revisions"
            | "sales_order_voucher_line_revisions"
            | "purchase_orders"
            | "purchase_order_submissions"
            | "purchase_order_submission_lines"
            | "purchase_order_revisions"
            | "purchase_order_revision_lines"
            | "purchase_line_sales_allocations"
            | "fulfillment_address_arrangements"
            | "deliveries"
            | "delivery_lines"
            | "purchase_receipts"
            | "purchase_receipt_lines"
            | "service_fulfillments"
            | "electronic_deliveries"
            | "customer_acceptances"
            | "customer_acceptance_lines"
            | "acceptance_fulfillment_allocations"
            | "business_documents"
            | "document_relations"
            | "document_participants"
            | "document_participant_revisions"
            | "workflow_actions"
            | "work_items"
            | "approval_process_instances"
            | "approval_node_executions"
            | "approval_instance_assignees"
            | "approval_subject_snapshots"
            | "approval_copy_receipts"
            | "approval_cancellation_facts"
            | "approval_notification_outbox"
            | "notifications"
            | "document_attachments"
            | "receivable_accounts"
            | "receivable_entries"
            | "customer_receipts"
            | "receipt_allocations"
            | "sales_invoice_requests"
            | "invoices"
            | "sales_invoice_allocations"
            | "payable_accounts"
            | "payable_entries"
            | "cost_entries"
            | "cost_allocations"
    )
}

pub(crate) fn filter(collection: &str, mut filter: Document) -> Document {
    if supports(collection) {
        filter.insert(FIELD, doc! { "$exists": false });
    }
    filter
}

pub(crate) fn pipeline(collection: &str, mut stages: Vec<Document>) -> Vec<Document> {
    if supports(collection) {
        if let Some(Bson::Document(first_filter)) =
            stages.first_mut().and_then(|stage| stage.get_mut("$match"))
        {
            first_filter.insert(FIELD, doc! { "$exists": false });
        } else {
            stages.insert(0, doc! { "$match": { FIELD: { "$exists": false } } });
        }
    }
    for stage in &mut stages {
        for operator in ["$lookup", "$unionWith"] {
            let Some(value) = stage.get_mut(operator) else { continue };
            if operator == "$unionWith"
                && let Bson::String(name) = value
            {
                if supports(name) {
                    *value = Bson::Document(doc! {
                        "coll": name.as_str(),
                        "pipeline": [{ "$match": { FIELD: { "$exists": false } } }],
                    });
                }
                continue;
            }
            let Some(join) = value.as_document_mut() else { continue };
            let name_field = if operator == "$lookup" { "from" } else { "coll" };
            let name = join.get_str(name_field).unwrap_or_default().to_owned();
            if supports(&name) || join.contains_key("pipeline") {
                filter_branch(&name, join, "pipeline");
            }
        }
        if let Ok(facet) = stage.get_document_mut("$facet") {
            let branches = facet.keys().cloned().collect::<Vec<_>>();
            for branch in branches {
                filter_branch("", facet, &branch);
            }
        }
    }
    stages
}

fn filter_branch(collection: &str, stage: &mut Document, key: &str) {
    let stages = match stage.remove(key) {
        Some(Bson::Array(stages)) if stages.iter().all(|stage| stage.as_document().is_some()) => stages
            .into_iter()
            .filter_map(|stage| match stage {
                Bson::Document(document) => Some(document),
                _ => None,
            })
            .collect(),
        None => Vec::new(),
        Some(other) => {
            stage.insert(key, other);
            return;
        },
    };
    stage.insert(key, pipeline(collection, stages));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_only_supported_collections_and_preserves_existing_match() {
        let query = doc! { "id": "so-1", "deleted_at": 0 };
        assert_eq!(filter("customers", query.clone()), query);
        let isolated = filter("sales_orders", query);
        assert_eq!(isolated.get_str("id").unwrap(), "so-1");
        assert_eq!(isolated.get_document(FIELD).unwrap(), &doc! { "$exists": false });
    }

    #[test]
    fn filters_sales_financial_records_without_touching_shared_balances() {
        for collection in [
            "customer_receipts",
            "receipt_allocations",
            "sales_invoice_requests",
            "invoices",
            "sales_invoice_allocations",
            "cost_entries",
            "cost_allocations",
        ] {
            assert!(filter(collection, doc! {}).contains_key(FIELD));
        }
        for collection in ["stock_balances", "stock_movements", "supplier_deposit_ledger"] {
            assert!(filter(collection, doc! {}).is_empty());
        }
    }

    #[test]
    fn filters_before_pagination_and_inside_lookups_and_facets() {
        let stages = pipeline(
            "customers",
            vec![
                doc! { "$lookup": { "from": "sales_orders", "localField": "id", "foreignField": "customer_id", "as": "orders", "pipeline": [{ "$limit": 5 }] } },
                doc! { "$facet": { "mixed": [{ "$unionWith": "work_items" }] } },
            ],
        );
        assert_eq!(
            stages[0],
            doc! {"$lookup": { "from": "sales_orders", "localField": "id", "foreignField": "customer_id", "as": "orders", "pipeline": [{ "$match": { FIELD: { "$exists": false } } }, { "$limit": 5 }] }}
        );
        assert_eq!(
            stages[1],
            doc! { "$facet": {"mixed": [{ "$unionWith": { "coll": "work_items", "pipeline": [{ "$match": { FIELD: { "$exists": false } } }] } }] } }
        );
    }
}
