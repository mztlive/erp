//! 跨域读模型。

pub mod approval_runtime;
mod errors;
mod support;

pub use errors::returns::purchase_return_total_overflow;
pub use errors::{Error, Result};
pub use support::{OrderLineReturnQuantityView, dedup_ordered, ensure_deep_page};

pub mod contract_attachment;
pub mod customer_center;
pub mod customer_quality;
pub mod fulfillment_queue;
pub mod workbench;

pub use customer_center::{
    CustomerCenterContractRow, CustomerCenterContractView, CustomerCenterReadService,
    CustomerCenterReceivableView, CustomerCenterRelatedRow, CustomerCenterRelatedView,
    CustomerCenterRepository, CustomerCenterSalesOrderRow, CustomerCenterSalesOrderView,
};
pub use fulfillment_queue::{
    FulfillmentQueueFilter, FulfillmentQueueItemRow, FulfillmentQueueMetricRow, FulfillmentQueueRepository,
    FulfillmentQueueRepositoryPage,
};
pub use workbench::{
    FulfillmentQueueGateFilter, FulfillmentQueueGateState, FulfillmentQueueItemView,
    FulfillmentQueueListParams, FulfillmentQueueMetricView, FulfillmentQueueOperationType,
    FulfillmentQueuePageView, WorkbenchReadService,
};

pub mod finance;

pub mod purchase_center;
pub mod sales_center;
pub mod sales_timeline;
pub mod supplier_center;
pub mod supplier_portal;

pub mod fulfillment_center;

pub mod returns_center;

pub mod import_center;
pub mod integration_center;

pub mod catalog_center;
pub use erp_read_catalog::catalog_supply;
pub mod inventory_center;
pub mod ports;

#[cfg(test)]
mod test_indexes;

pub mod historical_directory;

pub mod access_inspection;

pub mod sales_money_progress;

pub mod approval_subject;

pub mod sales_attribution;

pub mod work_item_links;
