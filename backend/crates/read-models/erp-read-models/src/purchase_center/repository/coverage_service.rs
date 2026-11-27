//! 装配采购覆盖 Port；领域保持指针缺失、覆盖累计和超量规则的唯一实现。
use async_trait::async_trait;
use erp_core::ids::{SalesOrderId, SalesOrderRevisionId};
use erp_procurement::entity::purchase_order::{ProcurementCoverageFacts, SalesProcurementCoverage};
use erp_procurement::ports::coverage::ProcurementCoveragePort;
use erp_sales::entity::sales_order::SalesOrder;
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, Result};
struct DatabaseCoverageSource<'a> {
    db: &'a Database,
}
#[async_trait]
impl ProcurementCoveragePort for DatabaseCoverageSource<'_> {
    async fn load_procurement_coverage_facts(
        &self,
        revision_id: &SalesOrderRevisionId,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> erp_procurement::Result<ProcurementCoverageFacts> {
        super::load_procurement_coverage_facts(self.db, revision_id, sales_order_id, executor)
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
/// 为采购覆盖进度取数时，读取销售当前修订采购覆盖，保留原当前指针错误与同一执行器。
///
/// # 参数
/// * `order` - 销售单。
///
/// # 返回
/// 返回销售当前修订的采购覆盖。
///
/// # 错误
/// 当前修订缺失、来源不完整、覆盖超额或提供方读取失败时传播原采购错误。
pub async fn load_sales_procurement_coverage(
    db: &Database,
    order: &SalesOrder,
    executor: &mut dyn Executor,
) -> Result<SalesProcurementCoverage> {
    erp_procurement::service::purchase_order::coverage::load_sales_procurement_coverage(
        &DatabaseCoverageSource { db },
        order.current_revision_id(),
        &SalesOrderId::new(order.base.id.clone()),
        executor,
    )
    .await
    .map_err(Into::into)
}
