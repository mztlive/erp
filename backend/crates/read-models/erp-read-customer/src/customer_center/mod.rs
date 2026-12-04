//! 客户对象中心读模型。

pub mod profile;
mod repository;
mod service;

pub use repository::{CustomerCenterContractRow, CustomerCenterRelatedRow, CustomerCenterSalesOrderRow};
pub use service::{
    CustomerCenterContractView, CustomerCenterReadService, CustomerCenterRelatedView,
    CustomerCenterSalesOrderView,
};
