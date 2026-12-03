//! HTTP 路由装配。协议类型与 handler 来自并行编译的独立 crate。
pub use erp_app::http::RateLimitError;
pub use erp_app::http::{auth, errors, extractor, middleware, rate_limit, response, state, tracing, upload};

pub mod handler {
    pub use erp_app::http::handler::file_asset;
    pub use erp_http_approvals::{approval_instance, inventory, work_item};
    pub use erp_http_platform::{
        access_control, admin, auth, bulk_job, data_transfer, demo_master_data, document_registry,
        integration_ops, legacy_import, notification, organization, party, region, source_registry,
        task_center,
    };
    pub use erp_http_supply::{
        supplier, supplier_api, supplier_deposit, supplier_fulfillment, supplier_offering, supplier_portal,
        supplier_settlement, warehouse,
    };
    pub use erp_http_commerce::{
        catalog, contract, customer, customer_quality, fulfillment, sales_inquiry, sales_order, sales_review,
        sales_selection,
    };
    pub use erp_http_trade::{
        cost, financial_files, payable, purchase_order, purchase_payment_request, receivable, returns,
    };
}

pub mod routes;
