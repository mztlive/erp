//! 工作流 MongoDB 仓储与访问器。

mod approval_cancellation;
pub mod approval_integration;
pub use approval_cancellation::ApprovalCancellationExt;
pub mod bpm;
pub mod document_registry;
pub mod extensions;
/// 按集合收窄的 [`persistence_core::Repository`] 别名。
///
/// 领域专用方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type ApprovalNotificationOutboxRepository<'a> =
        persistence_core::Repository<'a, crate::entity::approval_integration::ApprovalNotificationOutbox>;
    pub type ApprovalSubjectSnapshotRepository<'a> =
        persistence_core::Repository<'a, crate::entity::approval_integration::ApprovalSubjectSnapshot>;
    pub type BusinessDocumentRepository<'a> =
        persistence_core::Repository<'a, crate::entity::document_registry::BusinessDocument>;
    pub type DocumentParticipantRepository<'a> =
        persistence_core::Repository<'a, crate::entity::document_registry::DocumentParticipant>;
    pub type DocumentRelationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::document_registry::DocumentRelation>;
    pub type FinanceResponsibilityRuleRepository<'a> =
        persistence_core::Repository<'a, crate::entity::work_item::FinanceResponsibilityRule>;
    pub type WorkItemRepository<'a> = persistence_core::Repository<'a, crate::entity::work_item::WorkItem>;
    pub type WorkflowActionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::document_registry::WorkflowAction>;
}
/// 集合仓储扩展 trait。
pub mod prelude {
    pub use super::approval_integration::{
        ApprovalNotificationOutboxRepositoryExt, ApprovalSubjectSnapshotRepositoryExt,
    };
    pub use super::document_registry::{
        BusinessDocumentRepositoryExt, DocumentParticipantRepositoryExt, DocumentRelationRepositoryExt,
        WorkflowActionRepositoryExt,
    };
    pub use super::work_item::{
        FinanceResponsibilityRuleRepositoryExt, WorkItemRepositoryApprovalExt, WorkItemRepositoryExt,
        WorkItemRepositoryFinanceExt, WorkItemRepositoryFulfillmentExt,
        WorkItemRepositoryIntegrationTaskBindingExt,
    };
}
pub mod work_item;

pub use approval_integration::{
    ApprovalNotificationOutboxRepositoryExt, ApprovalSubjectSnapshotRepositoryExt,
};
pub use bpm::BpmWorkflowRepository;
pub use document_registry::{
    ApprovalBindingLookup, BusinessDocumentRepositoryExt, DocumentParticipantRepositoryExt,
    DocumentRelationRepositoryExt, WorkflowActionRepositoryExt,
};
pub use extensions::{ApprovalIntegrationExt, BpmExt, DocumentRegistryExt, WorkItemExt};
pub use owned::{
    ApprovalNotificationOutboxRepository, ApprovalSubjectSnapshotRepository, BusinessDocumentRepository,
    DocumentParticipantRepository, DocumentRelationRepository, FinanceResponsibilityRuleRepository,
    WorkItemRepository, WorkflowActionRepository,
};
pub use work_item::{
    FinanceResponsibilityRuleRepositoryExt, WorkItemFilter, WorkItemRepositoryApprovalExt,
    WorkItemRepositoryExt, WorkItemRepositoryFinanceExt, WorkItemRepositoryFulfillmentExt,
    WorkItemRepositoryIntegrationTaskBindingExt, WorkItemRow,
};
mod work_item_command;
pub use work_item_command::{WorkItemCommandExt, WorkItemCommandRepositoryExt};

pub mod approval_copy;

pub mod grant_history;
