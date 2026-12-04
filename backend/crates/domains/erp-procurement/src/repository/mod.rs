//! 采购集合的拥有仓储与事务内查询。

pub mod command_receipt;
pub mod extensions;
/// 按集合别名包装 [`persistence_core::Repository`]。
///
/// 领域专用方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type ProcurementResponsibilityRuleRepository<'a> = persistence_core::Repository<
        'a,
        crate::entity::procurement_responsibility::ProcurementResponsibilityRule,
    >;
    pub type PurchaseChangeOrderRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseChangeOrder>;
    pub type PurchaseChangeSubmissionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseChangeSubmission>;
    pub type PurchaseChangeSubmissionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseChangeSubmissionLine>;
    pub type PurchaseLineSalesAllocationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseLineSalesAllocation>;
    pub type PurchaseOrderRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseOrder>;
    pub type PurchaseOrderRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseOrderRevision>;
    pub type PurchaseOrderRevisionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseOrderRevisionLine>;
    pub type PurchaseOrderSubmissionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseOrderSubmission>;
    pub type PurchaseOrderSubmissionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::purchase_order::PurchaseOrderSubmissionLine>;

    pub use super::command_receipt::PurchaseCommandReceiptRepository;
}
/// 采购集合仓储的扩展 trait。
pub mod prelude {
    pub use super::procurement_responsibility::ProcurementResponsibilityRuleRepositoryExt;
    pub use super::purchase_order::{
        PurchaseChangeSubmissionLineRepositoryExt, PurchaseChangeSubmissionRepositoryExt,
        PurchaseLineSalesAllocationRepositoryExt, PurchaseOrderRepositoryExt,
        PurchaseOrderRepositoryScopeExt, PurchaseOrderRevisionLineRepositoryExt,
        PurchaseOrderSubmissionLineRepositoryExt, PurchaseOrderSubmissionRepositoryExt,
    };
}
pub mod procurement_responsibility;
pub mod purchase_order;

pub use command_receipt::PurchaseCommandReceiptRepository;
pub use extensions::{ProcurementResponsibilityExt, PurchaseCommandExt, PurchaseOrderExt};
pub use prelude::{
    ProcurementResponsibilityRuleRepositoryExt, PurchaseChangeSubmissionLineRepositoryExt,
    PurchaseChangeSubmissionRepositoryExt, PurchaseLineSalesAllocationRepositoryExt,
    PurchaseOrderRepositoryExt, PurchaseOrderRepositoryScopeExt, PurchaseOrderRevisionLineRepositoryExt,
    PurchaseOrderSubmissionLineRepositoryExt, PurchaseOrderSubmissionRepositoryExt,
};

pub mod purchase_email;
pub mod purchase_expense;
pub mod purchase_source_update;

pub mod fulfillment_queue;

pub mod approval_sources;
