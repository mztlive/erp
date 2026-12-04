//! 退货域拥有仓储、查询投影与调用方事务内持久化。

mod command_receipt;
pub mod direct_return;
mod extensions;
/// [`persistence_core::Repository`] 的集合别名。
///
/// 领域方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type CustomerRefundRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::CustomerRefund>;

    pub type PaymentReversalRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::PaymentReversal>;

    pub type PurchaseReturnLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::PurchaseReturnLine>;

    pub type PurchaseReturnOrderRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::PurchaseReturnOrder>;

    pub type ReceiptReversalRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::ReceiptReversal>;

    pub type SalesReturnCaseRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::SalesReturnCase>;

    pub type SalesReturnLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::SalesReturnLine>;

    pub type SupplierRefundRepository<'a> =
        persistence_core::Repository<'a, crate::entity::returns::SupplierRefund>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::returns::{
        CustomerRefundRepositoryExt, PaymentReversalRepositoryExt, PurchaseReturnLineRepositoryExt,
        PurchaseReturnOrderRepositoryExt, ReceiptReversalRepositoryExt, SalesReturnCaseRepositoryExt,
        SalesReturnLineRepositoryExt, SupplierRefundRepositoryExt,
    };
    pub use super::returns_posted_totals::{
        CustomerRefundPostedTotalsExt, PaymentReversalPostedTotalsExt, ReceiptReversalPostedTotalsExt,
        SupplierRefundPostedTotalsExt,
    };
}
pub mod procurement_source;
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

pub mod authorization;

pub mod approval_sources;
