//! 销售 MongoDB 仓储、查询事实与集合访问器。

pub mod extensions;
pub(crate) mod filter;
mod fulfillment_facts;
pub mod organization;
/// Collection-scoped aliases for [`persistence_core::Repository`].
///
/// Domain-specific methods are extension traits on the generic repository.
pub mod owned {
    pub type SalesChangeOrderRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_review::SalesChangeOrder>;
    pub type SalesChangeSubmissionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_review::SalesChangeSubmission>;
    pub type SalesChangeSubmissionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_review::SalesChangeSubmissionLine>;
    pub type SalesOrderRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrder>;
    pub type SalesOrderGoodsServiceLineRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderGoodsServiceLineRevision>;
    pub type SalesOrderLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderLine>;
    pub type SalesOrderRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderRevision>;
    pub type SalesOrderRevisionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderRevisionLine>;
    pub type SalesOrderSubmissionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderSubmission>;
    pub type SalesOrderSubmissionLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderSubmissionLine>;
    pub type SalesOrderVoucherLineRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderVoucherLineRevision>;
    pub type SalesOrderWorkingCopyRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderWorkingCopy>;
    pub type SalesOrderWorkingCopyLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_order::SalesOrderWorkingCopyLine>;
    pub type SalesSelectionBookletRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionBooklet>;
    pub type SalesSelectionDisplayItemRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionDisplayItem>;
    pub type SalesSelectionIdempotencyRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionIdempotency>;
    pub type SalesSelectionPoolMemberRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionPoolMember>;
    pub type SalesSelectionPrepareTaskRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionPrepareTask>;
    pub type SalesSelectionProposalRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionProposal>;
    pub type SalesSelectionProposalDisplayLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionProposalDisplayLine>;
    pub type SalesSelectionProposalSkuLineRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionProposalSkuLine>;
    pub type SalesSelectionSessionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::sales_selection::SalesSelectionSession>;
}
/// 集合仓储扩展 trait。
pub mod prelude {
    pub use super::fulfillment_facts::SalesOrderRevisionLineRepositoryFulfillmentExt;
    pub use super::sales_order::{
        SalesOrderGoodsServiceLineRevisionRepositoryExt, SalesOrderLineRepositoryExt,
        SalesOrderRepositoryExt, SalesOrderRepositoryProfitLossExt, SalesOrderRepositoryQualityExt,
        SalesOrderRepositoryScopeExt, SalesOrderRevisionLineRepositoryExt, SalesOrderRevisionRepositoryExt,
        SalesOrderSubmissionLineRepositoryExt, SalesOrderSubmissionRepositoryExt,
        SalesOrderVoucherLineRevisionRepositoryExt, SalesOrderWorkingCopyLineRepositoryExt,
        SalesOrderWorkingCopyRepositoryExt,
    };
    pub use super::sales_review::{
        SalesChangeOrderRepositoryExt, SalesChangeSubmissionLineRepositoryExt,
        SalesChangeSubmissionRepositoryExt,
    };
    pub use super::sales_selection::{
        SalesSelectionBookletRepositoryExt, SalesSelectionDisplayItemRepositoryExt,
        SalesSelectionIdempotencyRepositoryExt, SalesSelectionPoolMemberRepositoryExt,
        SalesSelectionPrepareTaskRepositoryExt, SalesSelectionProposalDisplayLineRepositoryExt,
        SalesSelectionProposalRepositoryExt, SalesSelectionProposalSkuLineRepositoryExt,
        SalesSelectionSessionRepositoryExt,
    };
}
pub mod sales_order;
pub mod sales_review;
pub mod sales_selection;

pub use extensions::{SalesCommandExt, SalesOrderExt, SalesReviewExt, SalesSelectionExt};
pub use prelude::{
    SalesChangeOrderRepositoryExt, SalesChangeSubmissionLineRepositoryExt,
    SalesChangeSubmissionRepositoryExt, SalesOrderGoodsServiceLineRevisionRepositoryExt,
    SalesOrderLineRepositoryExt, SalesOrderRepositoryExt, SalesOrderRepositoryProfitLossExt,
    SalesOrderRepositoryQualityExt, SalesOrderRepositoryScopeExt, SalesOrderRevisionLineRepositoryExt,
    SalesOrderRevisionLineRepositoryFulfillmentExt, SalesOrderRevisionRepositoryExt,
    SalesOrderSubmissionLineRepositoryExt, SalesOrderSubmissionRepositoryExt,
    SalesOrderVoucherLineRevisionRepositoryExt, SalesOrderWorkingCopyLineRepositoryExt,
    SalesOrderWorkingCopyRepositoryExt, SalesSelectionBookletRepositoryExt,
    SalesSelectionDisplayItemRepositoryExt, SalesSelectionIdempotencyRepositoryExt,
    SalesSelectionPoolMemberRepositoryExt, SalesSelectionPrepareTaskRepositoryExt,
    SalesSelectionProposalDisplayLineRepositoryExt, SalesSelectionProposalRepositoryExt,
    SalesSelectionProposalSkuLineRepositoryExt, SalesSelectionSessionRepositoryExt,
};

#[cfg(test)]
mod serialization_contract;

pub mod sales_inquiry;

pub use extensions::SalesInquiryExt;

pub mod sales_inquiry_import;

pub mod fulfillment_queue;

pub mod approval_sources;
