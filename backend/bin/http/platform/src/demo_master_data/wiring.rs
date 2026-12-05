//! 仅由演示数据入口使用的依赖装配。

use erp_master_data::customer_wiring::scoped_customer_assignment_service;
use erp_supplier_catalog::wiring::scoped_offering_process;
use std::sync::Arc;

use erp_demo_data::demo_master_data::DemoMasterDataProcess;
use erp_demo_data::runtime_ports::DemoRuntimePorts;
use erp_master_data::{CustomerProfileProcess, SupplierProfileProcess};
use erp_procure_to_pay::procure_to_pay::responsibility::ProcurementResponsibilityProcess;

use erp_app::Application;
use erp_approval_runtime::workflow::{work_item_service, workflow_audit};
use erp_supplier_catalog::catalog_supply_query::MongoCatalogSupplyQuery;
use erp_warehouse::service::handler_identity::MongoWarehouseIdentity;

use crate::access_control::scope_configuration;
use crate::organization::organization_service;

pub(super) fn demo_master_data_process(app: &Application) -> DemoMasterDataProcess {
    let config = app.config_snapshot();
    let ports = DemoRuntimePorts {
        party: erp_master_data::party_wiring::party_service(app.db(), app.authorization()),
        catalog: erp_catalog::CatalogService::scoped(app.db(), app.authorization()),
        catalog_access: erp_catalog::CatalogAccess::new(app.db(), app.authorization()),
        customers: CustomerProfileProcess::scoped(app.db(), app.sensitive_data(), app.authorization()),
        suppliers: SupplierProfileProcess::scoped(app.db(), app.sensitive_data(), app.authorization()),
        warehouse: erp_warehouse::WarehouseService::scoped(app.db(), app.rbac(), app.authorization()),
        warehouse_identity: MongoWarehouseIdentity::shared(app.db(), app.rbac(), app.authorization()),
        customer_assignments: scoped_customer_assignment_service(app.db(), app.authorization()),
        organization: organization_service(app.db(), app.rbac(), app.authorization()),
        scopes: scope_configuration(app.db(), app.rbac(), app.authorization()),
        work_items: work_item_service(app.db(), app.rbac(), app.authorization()),
        workflow_audit: workflow_audit(app.db()),
        offerings: scoped_offering_process(app.db(), app.authorization(), work_item_service),
        procurement_responsibility: ProcurementResponsibilityProcess::new(app.db(), app.authorization()),
        catalog_supply: Arc::new(MongoCatalogSupplyQuery::new(app.db())),
    };
    DemoMasterDataProcess::new(
        app.db(),
        ports,
        app.rbac(),
        app.authorization(),
        config.demo.master_data_enabled(),
        app.storage().clone(),
        config.app.secret.as_bytes(),
    )
}
