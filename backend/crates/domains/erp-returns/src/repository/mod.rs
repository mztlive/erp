//! 退货域拥有仓储、查询投影与调用方事务内持久化。

mod command_receipt;
pub mod direct_return;
mod extensions;
pub mod owned;
pub mod prelude;
pub mod purchase_return_quantities;
pub mod returns;
mod returns_posted_totals;
pub mod supplier_receipt;

pub use command_receipt::{ReturnsCommandExt, ReturnsCommandReceiptRepository};
pub use extensions::ReturnsExt;
pub use prelude::{
    CustomerRefundPostedTotalsExt, CustomerRefundRepositoryExt, PaymentReversalPostedTotalsExt,
    PaymentReversalRepositoryExt, PurchaseReturnLineRepositoryExt, PurchaseReturnOrderRepositoryExt,
    ReceiptReversalPostedTotalsExt, ReceiptReversalRepositoryExt, SalesReturnCaseRepositoryExt,
    SalesReturnLineRepositoryExt, SupplierRefundPostedTotalsExt, SupplierRefundRepositoryExt,
};

#[cfg(test)]
mod serialization_contract;
