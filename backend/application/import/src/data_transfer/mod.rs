//! 应用组合根：为文件任务装配原业务查询，不保存 HTTP token。

use erp_approval_runtime::workflow::{
    work_item_authorization::WorkItemAuthorizationAdapter, work_item_service,
};
use erp_master_data::customer_wiring::customer_access;
use erp_supplier_catalog::wiring::{catalog_services, scoped_offering_process};
use std::sync::Arc;

use erp_app::Application;
use erp_data_import::data_transfer::{
    BusinessTransferServices, BusinessTransfers, DataTransferProcess, ExportProfileAccess, TransferReads,
};
use erp_finance_posting::wiring::{finance_posting_ports, funds_access};
use erp_read_catalog::catalog_center::CatalogCenterReadService;
use erp_read_customer::CustomerReadService;
use erp_read_inventory::inventory_center::InventoryLedgerReadService;
use erp_read_sales_order::sales_center::order::SalesOrderReadService;
use erp_read_supplier::supplier_center::SupplierFulfillmentListReadService;
use erp_supplier_catalog::supplier_portal::SupplierPortalProcess;

pub fn data_transfer_process(state: &Application) -> DataTransferProcess {
    assemble_data_transfer(
        state,
        #[cfg(feature = "test-support")]
        false,
    )
}

#[cfg(feature = "test-support")]
pub fn data_transfer_process_no_customer_scope(state: &Application) -> DataTransferProcess {
    assemble_data_transfer(state, true)
}

fn assemble_data_transfer(
    state: &Application,
    #[cfg(feature = "test-support")] fixture_customer_no_scope: bool,
) -> DataTransferProcess {
    let db = state.db();
    let authorization = state.authorization();
    let reader = Arc::new(TransferReads {
        funds: funds_access(db.clone(), authorization.clone()),
        payments: erp_finance_posting::finance_posting::payable::PurchasePaymentRequestProcess::new(
            db.clone(),
            finance_posting_ports(db.clone(), state.rbac(), authorization.clone(), state.return_finance()),
        ),
        work_item_auth: Arc::new(WorkItemAuthorizationAdapter::new(
            db.clone(),
            state.rbac(),
            authorization.clone(),
        )),
        sales: SalesOrderReadService::new(db.clone(), authorization.clone()),
        contracts: erp_read_contract::ContractListReadService::new(db.clone(), authorization.clone()),
        customers: CustomerReadService::new(db.clone(), authorization.clone()),
        inventory: InventoryLedgerReadService::new(db.clone(), authorization.clone()),
        suppliers: erp_read_supplier::SupplierDirectoryReadService::new(db.clone(), authorization.clone()),
        supplier_orders: SupplierFulfillmentListReadService::new(
            db.clone(),
            Arc::new(erp_fulfillment_execution::wiring::scoped_fulfillment_service(
                db.clone(),
                authorization.clone(),
            )),
        ),
        catalog: CatalogCenterReadService::scoped(db.clone(), authorization.clone()),
        profile: ExportProfileAccess {
            customer: customer_access(db.clone(), authorization.clone()),
            sensitive_data: state.sensitive_data(),
            db,
            authorization,
        },
    });
    let services = BusinessTransferServices {
        inquiry: crate::inquiry_import_process(state),
        offerings: Arc::new(scoped_offering_process(state.db(), state.authorization(), work_item_service)),
        portal: Arc::new(SupplierPortalProcess::new(
            state.db(),
            state.authorization(),
            catalog_services(
                state.db(),
                state.authorization(),
                Arc::new(work_item_service(state.db(), state.rbac(), state.authorization())),
            ),
        )),
    };
    let handler =
        BusinessTransfers::new(state.db(), state.authorization(), reader, state.storage().clone(), services);
    #[cfg(feature = "test-support")]
    let handler = if fixture_customer_no_scope { handler.with_customer_no_scope_fixture() } else { handler };
    DataTransferProcess::new(
        state.db(),
        state.authorization(),
        state.storage().clone(),
        state.sensitive_data(),
        Arc::new(handler),
    )
}
