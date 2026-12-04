//! 采购列表、对象中心、创建依据与责任规则的跨域只读组合。
use erp_identity::AuthorizationService;
pub mod access;
mod approval;
mod approval_query;
mod change;
pub mod change_bounds;
pub mod creation_authorization;
mod creation_basis;
pub use creation_authorization::require_creation_task;
mod delivery_options;
pub mod direct_return;
pub mod dto;
pub mod payment_request_source;
mod payments;
pub mod procurement_responsibility;
mod query;
pub mod receipt_progress;
mod return_quantities;
pub use payments::PurchasePaymentView;
pub use query::deposit_funds::PurchaseDepositAccessPort;
pub mod repository;
mod scope;
pub mod source_impact;
pub mod source_sales;
use std::sync::Arc;

pub use change::query::PurchaseChangeListView;
use erp_procurement::PurchaseDataScopePort;
use erp_procurement::ports::coverage::ProcurementCoveragePort;
use erp_sales::ports::materials::RevisionMaterialsReader;
pub use scope::{PurchaseListParams, PurchaseListView};
pub use source_sales::PurchaseSalesMaterialReference;

/// 使用提供方公开事实装配采购视图；构造本身不访问数据库。
#[derive(Clone)]
pub struct PurchaseOrderReadService {
    db: mongodb::Database,
    data_scope: Arc<dyn PurchaseDataScopePort>,
    rbac: Arc<AuthorizationService>,
    revision_materials: RevisionMaterialsReader,
    coverage: Arc<dyn ProcurementCoveragePort>,
}
impl PurchaseOrderReadService {
    /// 装配采购中心时，接入采购读取所需的数据库、身份设施和对象范围。
    ///
    /// # 参数
    /// * `db` - 采购事实数据库。
    /// * `rbac` - 当前共享身份设施。
    /// * `data_scope` - 已装配的采购对象范围端口。
    /// * `revision_materials` - 销售修订冻结材料读取入口。
    /// * `coverage` - 采购覆盖范围读取入口。
    ///
    /// # 返回
    /// 不缓存授权结论的采购读取服务。
    ///
    /// 构造不执行 I/O。
    pub fn new(
        db: mongodb::Database,
        rbac: Arc<AuthorizationService>,
        data_scope: Arc<dyn PurchaseDataScopePort>,
        revision_materials: RevisionMaterialsReader,
        coverage: Arc<dyn ProcurementCoveragePort>,
    ) -> Self {
        Self { db, rbac, data_scope, revision_materials, coverage }
    }

    // 处理采购中心时，生成绑定当前 Port 的采购访问器。
    //
    // 返回无授权缓存的访问器。
    //
    // 业务边界：
    // 不得在此回退构造身份域 Service。
    fn access(&self) -> access::PurchaseAccess {
        access::PurchaseAccess::new(self.db.clone(), Arc::clone(&self.data_scope))
    }
}

#[cfg(test)]
mod test_support;

pub mod payment_arrangement;

#[cfg(test)]
pub(crate) fn unused_coverage()
-> std::sync::Arc<dyn erp_procurement::ports::coverage::ProcurementCoveragePort> {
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
