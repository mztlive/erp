//! 客户资料及关联单据的跨域查询。

pub mod customer_center;
pub mod directory;
mod errors;

pub use customer_center::{
    CustomerCenterContractRow, CustomerCenterContractView, CustomerCenterReadService,
    CustomerCenterRelatedRow, CustomerCenterRelatedView, CustomerCenterSalesOrderRow,
    CustomerCenterSalesOrderView,
};
pub use directory::CustomerReadService;
pub use erp_query_error::{Error, Result};
