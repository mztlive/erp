//! 只装配各拥有仓储公开的来源，不读取或复制业务记录。
use erp_contract::repository::recognition::ContractImportExt;
use erp_finance::repository::{PayableExt, PurchasePaymentRequestExt, ReceivableExt};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::repository::{AccessControlExt, organization};
use erp_notification::{NotificationService, RefreshTopic};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::purchase_source_updates;
use erp_sales::repository::{SalesInquiryExt, SalesOrderExt, SalesReviewExt, SalesSelectionExt};
use erp_supply::catalog_adoption::BatchAdoptionExt;
use erp_support::repository::BulkJobExt;
use erp_workflow::repository::{BpmExt, WorkItemExt, approval_copy};
use mongodb::Database;
use persistence_core::change_feed::ChangeSource;

/// 返回所有导航徽标与单据分区的变更来源，刷新载荷只含白名单主题。
pub fn sources(db: &Database, notifications: &NotificationService) -> Vec<ChangeSource<RefreshTopic>> {
    use RefreshTopic::*;
    vec![
        notifications.changes(Inbox),
        db.work_items().changes(Tasks),
        db.approval_process_instances().changes(Approvals),
        approval_copy::changes(Copies),
        db.sales_inquiries().changes(Inquiries),
        db.sales_selection_booklets().changes(Selection),
        db.background_jobs().changes(Jobs),
        db.contract_imports().changes(Jobs),
        db.catalog_adoption_batches().changes(Jobs),
        db.sales_selection_prepare_tasks().changes(Jobs),
        db.sales_orders().changes(Sales),
        db.sales_change_orders().changes(Sales),
        db.purchase_orders().changes(Purchase),
        db.purchase_change_orders().changes(Purchase),
        db.purchase_line_sales_allocations().changes(Purchase),
        purchase_source_updates(db).changes(Purchase),
        db.purchase_payment_requests().changes(Finance),
        db.payable_accounts().changes(Finance),
        db.payment_allocations().changes(Finance),
        db.receivable_accounts().changes(Finance),
        db.receipt_allocations().changes(Finance),
        db.deliveries().changes(Fulfillment),
        db.purchase_receipts().changes(Fulfillment),
        db.service_fulfillments().changes(Fulfillment),
        db.electronic_deliveries().changes(Fulfillment),
        db.customer_acceptances().changes(Fulfillment),
        db.accounts().changes(Authorization),
        db.roles().changes(Authorization),
        db.person_data_scopes().changes(Authorization),
        organization::changes(Authorization),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use erp_notification::{NotificationService, RefreshTopic};
    use mongodb::Client;
    use mongodb::options::ClientOptions;

    use super::sources;

    #[tokio::test]
    async fn sources_include_tier_a_and_tier_b_task_collections_for_real_time_sse() {
        let options = ClientOptions::parse("mongodb://127.0.0.1:1").await.unwrap();
        let db = Client::with_options(options).unwrap().database("notification_sources_unit");
        let notifications = NotificationService::new(db.clone(), Default::default());

        let registered = sources(&db, &notifications);
        let by_collection: HashMap<&str, RefreshTopic> =
            registered.iter().map(|source| (source.collection_name(), *source.topic())).collect();

        assert_eq!(by_collection.get("background_jobs"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("contract_imports"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("supplier_catalog_adoption_batches"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("sales_selection_prepare_tasks"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("sales_selection_booklets"), Some(&RefreshTopic::Selection));
    }
}
