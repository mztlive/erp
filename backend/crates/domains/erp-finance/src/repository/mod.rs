//! 财务 MongoDB 仓储、查询事实与集合访问器。

use mongodb::bson::{Document, doc};

pub mod command_receipt;
pub mod cost;
pub mod extensions;
mod fulfillment_facts;
mod funds_summary;
pub mod invoice_grants;
mod invoice_summary_facts;
mod invoicing;
/// [`persistence_core::Repository`] 的按集合类型别名。
///
/// 领域专用方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type CostAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::cost::CostAllocation>;
    pub type CostEntryRepository<'a> = persistence_core::Repository<'a, crate::entity::cost::CostEntry>;
    pub type CustomerReceiptRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::CustomerReceipt>;
    pub type InvoiceRepository<'a> = persistence_core::Repository<'a, crate::entity::receivable::Invoice>;
    pub type PayableAccountRepository<'a> =
        persistence_core::Repository<'a, crate::entity::payable::PayableAccount>;
    pub type PayableEntryRepository<'a> =
        persistence_core::Repository<'a, crate::entity::payable::PayableEntry>;
    pub type PayableEntryOffsetRepository<'a> =
        persistence_core::Repository<'a, crate::entity::payable::PayableEntryOffset>;
    pub type PaymentAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::payable::PaymentAllocation>;
    pub type PurchaseInvoiceAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::payable::PurchaseInvoiceAllocation>;
    pub type ReceiptAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::ReceiptAllocation>;
    pub type ReceivableAccountRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::ReceivableAccount>;
    pub type ReceivableEntryRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::ReceivableEntry>;
    pub type ReceivableEntryOffsetRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::ReceivableEntryOffset>;
    pub type SalesInvoiceAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::SalesInvoiceAllocation>;
    pub type SalesInvoiceRequestRepository<'a> =
        persistence_core::Repository<'a, crate::entity::receivable::SalesInvoiceRequest>;
    pub type SupplierPaymentRepository<'a> =
        persistence_core::Repository<'a, crate::entity::payable::SupplierPayment>;
}
pub mod payable;
/// 集合仓储扩展 trait。
pub mod prelude {
    pub use super::cost::{
        CostAllocationProfitLossExt, CostAllocationReadScopeExt, CostAllocationRepositoryExt,
        CostEntryProfitLossExt, CostEntryReadScopeExt, CostEntryRepositoryExt,
    };
    pub use super::fulfillment_facts::PayableAccountFulfillmentFactsExt;
    pub use super::payable::payment_request::PurchasePaymentRequestRepositoryExt;
    pub use super::payable::{
        PayableAccountInvoicingExt, PayableAccountRepositoryExt, PayableAccountReservationExt,
        PayableAccountSettlementExt, PayableEntryOffsetRepositoryExt, PayableEntryRepositoryExt,
        PaymentAllocationRepositoryExt, PurchaseInvoiceAllocationRepositoryExt, SupplierPaymentRepositoryExt,
    };
    pub use super::receivable::{
        CustomerReceiptRepositoryExt, InvoiceRepositoryExt, ReceiptAllocationRepositoryExt,
        ReceiptCapacityRepositoryExt, ReceivableAccountCustomerCenterExt, ReceivableAccountInvoicingExt,
        ReceivableAccountMoneyProgressExt, ReceivableAccountRepositoryExt,
        ReceivableAccountSalesOrderSummaryExt, ReceivableAccountSettlementExt, ReceivableAccountSnapshotExt,
        ReceivableEntryOffsetRepositoryExt, ReceivableEntryRepositoryExt, ReceivableEntrySnapshotExt,
        SalesInvoiceAllocationRepositoryExt, SalesInvoiceRequestRepositoryExt,
    };
}
mod progress;
pub mod receivable;

pub use command_receipt::{FinanceCommandReceiptRepository, FinanceCommandReceiptRepositoryExt};
pub use cost::{
    CostAllocationFilter, CostAllocationRow, CostEntryFilter, CostEntryRow, CostEntrySourceIdentity,
    CostRepository,
};
pub use extensions::{CostExt, FinanceCommandExt, PayableExt, ReceivableExt};
pub use funds_summary::{FinancialSummaryLink, FundsSummaryRepository};
pub use invoice_summary_facts::{InvoiceSummaryLink, InvoiceSummaryRepository};
pub use owned::{
    CostAllocationRepository, CostEntryRepository, CustomerReceiptRepository, InvoiceRepository,
    PayableAccountRepository, PayableEntryOffsetRepository, PayableEntryRepository,
    PaymentAllocationRepository, PurchaseInvoiceAllocationRepository, ReceiptAllocationRepository,
    ReceivableAccountRepository, ReceivableEntryOffsetRepository, ReceivableEntryRepository,
};
pub use payable::payment_request::{PurchasePaymentRequestExt, PurchasePaymentRequestRepositoryExt};
pub use payable::payment_request_snapshot::{
    PurchasePaymentRequestSnapshotExt, PurchasePaymentRequestSnapshotRepository,
};
pub use payable::{
    PayableAccountFilter, PayableAccountRow, PayableRepository, PurchaseInvoiceAllocationFilter,
    SupplierPaymentFilter, SupplierPaymentRow,
};
pub use prelude::*;
pub use receivable::customer_center::CustomerCenterReceivableRow;
pub use receivable::{
    CustomerReceiptFilter, CustomerReceiptRow, InvoiceFilter, InvoiceRow, ReceivableAccountFilter,
    ReceivableListScope, ReceivableRepository, ScopedCustomerReceiptQuery, ScopedInvoiceQuery,
};

#[cfg(test)]
mod test_fixture;

#[cfg(test)]
mod serialization_contract;

pub mod keyword;
pub mod supplier_deposit_resolution;

// 构建带 `id` 稳定次序的排序文档：字段名经白名单映射，未命中回退 `created_at`。
// 返回排序条件文档。
//
// 输入约定：
// - `sort_by`：排序字段（白名单内有效）
// - `sort_ascending`：升序为 `true`，降序为 `false`
// - `allowed`：允许的排序字段名集合（防止透传任意字段名）
pub(super) fn sort_doc_with_id(sort_by: Option<&str>, sort_ascending: bool, allowed: &[&str]) -> Document {
    let direction = if sort_ascending { 1 } else { -1 };
    let field = sort_by.filter(|name| allowed.contains(name)).unwrap_or("created_at");
    doc! { field: direction, "id": direction }
}

pub mod funds_matching;
pub mod supplier_credit;
pub mod supplier_deposit;
pub mod supplier_deposit_automatic;
pub mod supplier_deposit_query;
pub mod supplier_deposit_settlement;
pub use supplier_deposit::SupplierDepositExt;

pub mod funds_evidence;
pub use funds_evidence::FundsEvidenceExt;

pub mod authorization;

pub mod fulfillment_queue;

pub mod approval_sources;

pub mod projections;
