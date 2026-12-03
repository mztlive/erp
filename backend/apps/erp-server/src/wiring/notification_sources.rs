//! 只装配各拥有仓储公开的来源，不读取或复制业务记录。
use erp_contract::repository::recognition::ContractImportExt;
use erp_finance::repository::{PayableExt, PurchasePaymentRequestExt, ReceivableExt};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::repository::{AccessControlExt, organization};
use erp_notification::RefreshTopic;
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_source_update::purchase_source_updates;
use erp_sales::repository::{SalesInquiryExt, SalesOrderExt, SalesReviewExt, SalesSelectionExt};
use erp_supply::catalog_adoption::BatchAdoptionExt;
use erp_support::repository::BulkJobExt;
use erp_workflow::repository::{BpmExt, WorkItemExt, approval_copy};
use persistence_core::change_feed::ChangeSource;

use super::Application;

// 返回所有导航徽标与单据分区的变更来源。
// 来源白名单；任何对象标识和正文均不进入刷新载荷。
pub(crate) fn sources(app: &Application) -> Vec<ChangeSource<RefreshTopic>> {
    use RefreshTopic::*;
    let db = app.db();
    vec![
        app.notifications().changes(Inbox),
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
        purchase_source_updates(&db).changes(Purchase),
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

    use config::{Config, SafeConfig};
    use erp_notification::RefreshTopic;
    use mongodb::Client;
    use mongodb::options::ClientOptions;
    use storage::{S3Storage, S3StorageConfig};

    use super::sources;
    use crate::wiring::Application;

    #[tokio::test]
    async fn sources_include_tier_a_and_tier_b_task_collections_for_real_time_sse() {
        let config = Config::from_toml_str(
            r#"
            [xxl_job]
            admin_url = "http://admin.invalid/xxl-job-admin"
            executor_url = "http://worker.invalid:10002"
            app_name = "erp-test"
            access_token = "test-token-123456"
            [app]
            port = 10001
            secret = "test-secret-that-is-at-least-32-bytes"
            [database]
            uri = "mongodb://localhost:27017"
            db_name = "test"
            [s3]
            bucket = "erp-assets"
            region = "cn-south-1"
            endpoint = "https://s3.example.com"
            access_key_id = "test-access-key"
            secret_access_key = "test-secret-key"
            key_prefix = "erp/uploads"
            public_base_url = "https://cdn.example.com"
            "#,
        )
        .unwrap();
        let options = ClientOptions::parse("mongodb://127.0.0.1:1").await.unwrap();
        let db = Client::with_options(options).unwrap().database("notification_sources_unit");
        let storage = S3Storage::new(S3StorageConfig::new(
            "test",
            "cn-south-1",
            "test-key",
            "test-secret",
            "https://cdn.example.com",
        ))
        .unwrap();
        let app = Application::new(db, SafeConfig::new(config), storage);

        let registered = sources(&app);
        let by_collection: HashMap<&str, RefreshTopic> =
            registered.iter().map(|source| (source.collection_name(), *source.topic())).collect();

        assert_eq!(by_collection.get("background_jobs"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("contract_imports"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("supplier_catalog_adoption_batches"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("sales_selection_prepare_tasks"), Some(&RefreshTopic::Jobs));
        assert_eq!(by_collection.get("sales_selection_booklets"), Some(&RefreshTopic::Selection));
    }
}
