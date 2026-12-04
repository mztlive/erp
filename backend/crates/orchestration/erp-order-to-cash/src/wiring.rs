//! 销售、询价与选品消费方的应用装配。

use std::sync::Arc;

use crate::services::SalesServices;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_sales::service::sales_selection::SelectionAccess;
use erp_support::FileAssetService;
use mongodb::Database;

use erp_approval_runtime::workflow::approval_runtime;
use erp_approval_runtime::workflow::finance::finance_responsibility;
use erp_supplier_catalog::catalog_supply_query::MongoCatalogSupplyQuery;
use erp_workflow::service::document_registry::support_documents::MongoBusinessDocument;

use erp_customer::CustomerAccess;
use erp_master_data::contract_wiring::contract_access;
use erp_supplier::SupplierAccess;

/// 装配复用进程统一授权服务的销售业务服务与 Port。
/// 不执行 I/O 的销售消费合同。
/// 不返回错误；资格与版本均在业务原事务中重验。
pub fn sales_services(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> Arc<SalesServices> {
    Arc::new(SalesServices {
        authorization: authorization.clone(),
        customer_access: CustomerAccess::new(db.clone(), authorization.clone()),
        contracts: contract_access(db.clone(), authorization.clone()),
        suppliers: SupplierAccess::new(db.clone(), authorization.clone()),
        selections: SelectionAccess::new(db.clone(), authorization.clone()),
        catalog: Arc::new(MongoCatalogSupplyQuery::new(db.clone())),
        files: Arc::new(FileAssetService::new(
            db.clone(),
            MongoBusinessDocument::shared(db.clone()),
            authorization.clone(),
        )),
        approvals: approval_runtime(db.clone(), rbac.clone(), authorization.clone()),
        finance_responsibility: finance_responsibility(db, rbac, authorization),
    })
}
