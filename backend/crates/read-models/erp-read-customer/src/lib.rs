//! 客户资料、关联单据及应收汇总的跨域查询。

pub mod customer_center;
mod errors;

pub use customer_center::{
    CustomerCenterContractRow, CustomerCenterContractView, CustomerCenterReadService,
    CustomerCenterReceivableView, CustomerCenterRelatedRow, CustomerCenterRelatedView,
    CustomerCenterRepository, CustomerCenterSalesOrderRow, CustomerCenterSalesOrderView,
};
pub use erp_read_models::{Error, Result};
