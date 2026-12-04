//! 客户资料及关联单据的跨域查询。

pub mod customer_center;
mod errors;

pub use customer_center::{
    CustomerCenterContractRow, CustomerCenterContractView, CustomerCenterReadService,
    CustomerCenterRelatedRow, CustomerCenterRelatedView, CustomerCenterRepository,
    CustomerCenterSalesOrderRow, CustomerCenterSalesOrderView,
};
pub use erp_query_error::{Error, Result};
