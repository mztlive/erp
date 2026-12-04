//! 应用组合根：为文件任务装配原业务查询，不保存 HTTP token。
use std::sync::Arc;

use erp_app::wiring::{
    Application, catalog_services, customer_access, finance_posting_ports, funds_access,
    scoped_offering_process,
};
use erp_data_import::data_transfer::{
    BusinessTransferServices, BusinessTransfers, DataTransferProcess, ExportProfileAccess, TransferReads,
};
use erp_supplier_catalog::supplier_portal::SupplierPortalProcess;

pub fn data_transfer_process(state: &Application) -> DataTransferProcess {
    let db = state.db();
    let authorization = state.authorization();
    let reader = Arc::new(TransferReads {
        funds: funds_access(db.clone(), authorization.clone()),
        payments: erp_finance_posting::finance_posting::payable::PurchasePaymentRequestProcess::new(
            db.clone(),
            finance_posting_ports(db.clone(), state.rbac(), authorization.clone(), state.return_finance()),
        ),
        work_item_auth: Arc::new(state.work_item_authorization()),
        sales: state.sales_order_read(),
        contracts: state.contract_service(),
        customers: state.customer_service(),
        inventory: state.inventory_service(),
        suppliers: state.supplier_service(),
        supplier_orders: state.supplier_fulfillment_list_read_service(),
        catalog: state.catalog_center(),
        profile: ExportProfileAccess {
            customer: customer_access(db.clone(), authorization.clone()),
            sensitive_data: state.sensitive_data(),
            db,
            authorization,
        },
    });
    let services = BusinessTransferServices {
        inquiry: crate::inquiry_import_process(state),
        offerings: Arc::new(scoped_offering_process(state.db(), state.authorization())),
        portal: Arc::new(SupplierPortalProcess::new(
            state.db(),
            state.authorization(),
            catalog_services(state.db(), state.rbac(), state.authorization()),
        )),
    };
    let handler = Arc::new(BusinessTransfers::new(
        state.db(),
        state.authorization(),
        reader,
        state.storage().clone(),
        services,
    ));
    DataTransferProcess::new(
        state.db(),
        state.authorization(),
        state.storage().clone(),
        state.sensitive_data(),
        handler,
    )
}
