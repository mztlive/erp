mod customers;
pub mod expense_source;
pub mod order;
mod purchase_visibility;
pub mod review;

#[cfg(test)]
fn unused_coverage() -> std::sync::Arc<dyn erp_procurement::ports::coverage::ProcurementCoveragePort> {
    use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
    use erp_procurement::ports::coverage::ProcurementCoveragePort;
    struct UnusedCoverage;
    #[async_trait::async_trait]
    impl ProcurementCoveragePort for UnusedCoverage {
        async fn load_procurement_coverage_facts(
            &self,
            _: &SalesOrderRevisionId,
            _: &SalesOrderId,
            _: &mut dyn persistence_core::Executor,
        ) -> erp_procurement::Result<erp_procurement::entity::purchase_order::ProcurementCoverageFacts>
        {
            panic!("采购覆盖只能在授权后读取")
        }
    }
    std::sync::Arc::new(UnusedCoverage)
}
