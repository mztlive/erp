//! 工作项事实、审批材料与快照、工作台列表及履约责任队列查询。

mod errors;
pub mod fulfillment_queue;
pub mod ports;
pub mod work_item_links;
pub mod workbench;

pub use erp_query_error::{Error, Result};
pub use fulfillment_queue::{
    FulfillmentQueueFilter, FulfillmentQueueItemRow, FulfillmentQueueMetricRow, FulfillmentQueueRepository,
    FulfillmentQueueRepositoryPage,
};
pub use workbench::{
    FulfillmentQueueGateFilter, FulfillmentQueueGateState, FulfillmentQueueItemView,
    FulfillmentQueueListParams, FulfillmentQueueMetricView, FulfillmentQueueOperationType,
    FulfillmentQueuePageView, WorkbenchReadService,
};
