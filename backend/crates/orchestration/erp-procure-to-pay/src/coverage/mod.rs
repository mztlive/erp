//! 装配采购覆盖 Port；领域保持指针缺失、覆盖累计和超量规则的唯一实现。
use async_trait::async_trait;
use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
use erp_procurement::entity::purchase_order::ProcurementCoverageFacts;
use erp_procurement::ports::coverage::ProcurementCoveragePort;
use erp_query_error::Error;
use mongodb::Database;
use persistence_core::Executor;
mod coverage_history;
mod load;
mod mapping;
pub use load::load_procurement_coverage_facts;
pub struct DatabaseCoverageSource {
    db: Database,
}

impl DatabaseCoverageSource {
    pub fn new(db: &Database) -> Self {
        Self { db: db.clone() }
    }

    pub fn shared(db: &Database) -> std::sync::Arc<dyn ProcurementCoveragePort> {
        std::sync::Arc::new(Self::new(db))
    }
}
#[async_trait]
impl ProcurementCoveragePort for DatabaseCoverageSource {
    async fn load_procurement_coverage_facts(
        &self,
        revision_id: &SalesOrderRevisionId,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> erp_procurement::Result<ProcurementCoverageFacts> {
        load_procurement_coverage_facts(&self.db, revision_id, sales_order_id, executor)
            .await
            .map_err(coverage_facts_error)
    }
}

fn coverage_facts_error(error: Error) -> erp_procurement::Error {
    use erp_procurement::Error as ProcurementError;

    match error {
        Error::Internal(value) | Error::Rbac(value) => ProcurementError::Internal(value),
        Error::NotFound(value) => ProcurementError::NotFound(value),
        Error::ValidationError(value) => ProcurementError::ValidationError(value),
        Error::InvalidInput(value) => ProcurementError::InvalidInput(value),
        Error::BusinessLogicError(value) => ProcurementError::BusinessLogicError(value),
        Error::ConflictError(value) => ProcurementError::ConflictError(value),
        Error::ReceiptDuplicate(value) => ProcurementError::ReceiptDuplicate(value),
        Error::TransientTransaction(value) => ProcurementError::TransientTransaction(value),
        Error::Forbidden(value) => ProcurementError::Forbidden(value),
        Error::Unauthenticated(value) => ProcurementError::Unauthenticated(value),
        Error::Logic(value) => ProcurementError::Logic(value),
        Error::OutcomeUnknown(value) => ProcurementError::OutcomeUnknown(value),
        Error::RepositoryError(value) => ProcurementError::RepositoryError(value),
        Error::Coded(value) => ProcurementError::Internal(value.to_string()),
    }
}
