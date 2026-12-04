//! 采购命令与采购查询复用同一事务内的覆盖读取。
#[cfg(test)]
mod load;
pub use erp_read_purchase::purchase_center::coverage::load_procurement_coverage_facts;
