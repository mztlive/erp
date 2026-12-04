//! 采购列表、详情、审批材料、创建依据与责任规则的跨域查询。

pub mod purchase_center;

pub use erp_read_core::{Error, OrderLineReturnQuantityView, Result};

#[cfg(test)]
mod test_indexes;
