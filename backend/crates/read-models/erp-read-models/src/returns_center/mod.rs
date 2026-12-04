//! 早期编排仍需要的退货只读事实。
//!
//! 列表、详情和退款投影在 `erp-read-returns`。这里只保留审批指派、财务覆盖和验收冲正
//! 已经依赖的三个查询，避免这些编排 crate 跟着销售退货叶子一起重编。

mod procurement_source;
mod repository;
mod reship_guard;
mod sales_return_valuation;

pub use procurement_source::{SalesReturnProcurementSource, resolve_sales_return_procurement_source};
pub use reship_guard::ensure_acceptance_reverse_not_breaking_completed_reship;
pub use sales_return_valuation::{
    evaluate_customer_settlement_coverage, evaluate_sales_return_gross_valuation,
};
