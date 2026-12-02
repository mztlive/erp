//! 支撑领域的 MongoDB 仓储与访问器。

mod background_job_cancel;
pub mod bulk_job;
pub mod extensions;
pub mod file_asset;
mod import_jobs;
/// 按集合别名指向 [`persistence_core::Repository`]。
///
/// 领域方法是通用仓储上的扩展 trait。
pub mod owned {
    pub type BackgroundJobRepository<'a> =
        persistence_core::Repository<'a, crate::entity::bulk_job::BackgroundJob>;
    pub type BackgroundJobItemRepository<'a> =
        persistence_core::Repository<'a, crate::entity::bulk_job::BackgroundJobItem>;
    pub type BulkSelectionItemRepository<'a> =
        persistence_core::Repository<'a, crate::entity::bulk_job::BulkSelectionItem>;
    pub type BulkSelectionSnapshotRepository<'a> =
        persistence_core::Repository<'a, crate::entity::bulk_job::BulkSelectionSnapshot>;
    pub type DocumentAttachmentRepository<'a> =
        persistence_core::Repository<'a, crate::entity::file_asset::DocumentAttachment>;
    pub type ExternalIdentityMapRepository<'a> =
        persistence_core::Repository<'a, crate::entity::source_registry::ExternalIdentityMap>;
    pub type ExternalIdentityTargetRepository<'a> =
        persistence_core::Repository<'a, crate::entity::source_registry::ExternalIdentityTarget>;
    pub type FileAssetRepository<'a> = persistence_core::Repository<'a, crate::entity::file_asset::FileAsset>;
    pub type SourceSystemRepository<'a> =
        persistence_core::Repository<'a, crate::entity::source_registry::SourceSystem>;
}
mod page;
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::background_job_cancel::BackgroundJobRepositoryCancelExt;
    pub use super::bulk_job::{
        BackgroundJobItemRepositoryExt, BackgroundJobRepositoryExt, BulkSelectionItemRepositoryExt,
        BulkSelectionSnapshotRepositoryExt,
    };
    pub use super::file_asset::{DocumentAttachmentRepositoryExt, FileAssetRepositoryExt};
    pub use super::import_jobs::{BackgroundJobItemRepositoryImportExt, BackgroundJobRepositoryImportExt};
    pub use super::source_registry::{
        ExternalIdentityMapRepositoryExt, ExternalIdentityTargetRepositoryExt, SourceSystemRepositoryExt,
    };
    pub use super::supplier_connection_job::BackgroundJobRepositorySupplierConnectionExt;
}
pub mod source_registry;
pub mod supplier_connection_job;

pub use background_job_cancel::BackgroundJobRepositoryCancelExt;
pub use bulk_job::{
    BackgroundJobFilter, BackgroundJobItemRepositoryExt, BackgroundJobItemRow, BackgroundJobRegistration,
    BackgroundJobRepositoryExt, BackgroundJobRow, BulkJobRepository, BulkSelectionItemRepositoryExt,
    BulkSelectionItemRow, BulkSelectionSnapshotFilter, BulkSelectionSnapshotRepositoryExt,
    BulkSelectionSnapshotRow,
};
pub use extensions::{BulkJobExt, FileAssetExt, SourceRegistryExt};
pub use file_asset::{
    DocumentAttachmentRepositoryExt, FileAssetFilter, FileAssetRepositoryExt, FileAssetRow,
};
pub use import_jobs::{BackgroundJobItemRepositoryImportExt, BackgroundJobRepositoryImportExt};
pub use owned::{
    BackgroundJobItemRepository, BackgroundJobRepository, BulkSelectionItemRepository,
    BulkSelectionSnapshotRepository, DocumentAttachmentRepository, ExternalIdentityMapRepository,
    ExternalIdentityTargetRepository, FileAssetRepository, SourceSystemRepository,
};
pub use source_registry::{
    ExpireTargetsOutcome, ExternalIdentityMapFilter, ExternalIdentityMapRepositoryExt,
    ExternalIdentityMapRow, ExternalIdentityTargetRepositoryExt, SourceRegistryRepository,
    SourceSystemFilter, SourceSystemRepositoryExt, SourceSystemRow, external_id_key_bson,
};
pub use supplier_connection_job::BackgroundJobRepositorySupplierConnectionExt;

pub mod scheduled_runs;
