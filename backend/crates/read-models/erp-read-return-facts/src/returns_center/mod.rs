//! 退货审批、财务过账和验收冲正共用的依据。
mod procurement_source;
mod repository;
mod reship_guard;
mod sales_return_valuation;

pub use procurement_source::{SalesReturnProcurementSource, resolve_sales_return_procurement_source};
pub use reship_guard::ensure_acceptance_reverse_not_breaking_completed_reship;
pub use sales_return_valuation::{
    evaluate_customer_settlement_coverage, evaluate_sales_return_gross_valuation,
};
