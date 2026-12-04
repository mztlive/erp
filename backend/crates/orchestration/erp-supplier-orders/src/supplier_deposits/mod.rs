//! 通用供应商预存款跨域资格及受权财务管理。

mod access;
mod replacement;
mod repository;
pub use replacement::prepare_execution_funds_replacement;
pub use repository::authorization::deposit_bindings;
mod automatic;
pub use automatic::prepare_automatic_execution_funds;
mod investigation;
pub use investigation::{
    FundsInvestigationProcess, FundsInvestigationRun, FundsInvestigationStore,
    SupplierFundsInvestigationWorker,
};
mod funds;
pub use funds::SupplierDepositFundsAdapter;

mod management;
pub use management::*;

mod payment_tasks;
pub use payment_tasks::OrdersPaymentTasks;
