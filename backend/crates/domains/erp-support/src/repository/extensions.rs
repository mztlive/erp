//! 为 MongoDB `Database` 实现的支撑领域仓储访问器。

/// 域 D04 `bulk_job` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as BulkJobExt>::BULK_SELECTION_SNAPSHOTS` 等值。
mod bulk_job {
    use mongodb::Database;

    use super::super::bulk_job::{BackgroundJobFilter, BulkJobRepository, BulkSelectionSnapshotFilter};
    use crate::repository::owned::{
        BackgroundJobItemRepository, BackgroundJobRepository, BulkSelectionItemRepository,
        BulkSelectionSnapshotRepository,
    };

    /// 域 D04 仓储访问器。
    pub trait BulkJobExt {
        /// `bulk_selection_snapshot` 集合名。
        const BULK_SELECTION_SNAPSHOTS: &'static str = "bulk_selection_snapshots";
        /// `bulk_selection_item` 集合名。
        const BULK_SELECTION_ITEMS: &'static str = "bulk_selection_items";
        /// `background_job` 集合名。
        const BACKGROUND_JOBS: &'static str = "background_jobs";
        /// `background_job_item` 集合名。
        const BACKGROUND_JOB_ITEMS: &'static str = "background_job_items";
        /// 后台任务私有有界输入；仅通过域仓储读取，不加入公开任务 DTO。
        const BACKGROUND_JOB_INPUTS: &'static str = "background_job_inputs";

        /// 选择快照列表筛选条件类型（定义见 `repository::bulk_job`）。
        type BulkSelectionSnapshotFilter;

        /// 后台任务列表筛选条件类型（定义见 `repository::bulk_job`）。
        type BackgroundJobFilter;

        /// 取得 `bulk_selection_snapshot` 集合的仓储，供批量选择快照表头的读写；由调用方提供执行器。
        fn bulk_selection_snapshots(&self) -> BulkSelectionSnapshotRepository<'_>;

        /// 取得 `bulk_selection_item` 集合的仓储，供已冻结选择目标的读写；由调用方提供执行器。
        fn bulk_selection_items(&self) -> BulkSelectionItemRepository<'_>;

        /// 取得 `background_job` 集合的仓储，供任务表头、执行状态与汇总结果的读写；由调用方提供执行器。
        fn background_jobs(&self) -> BackgroundJobRepository<'_>;

        /// 取得 `background_job_item` 集合的仓储，供任务逐项状态与结果的读写；由调用方提供执行器。
        fn background_job_items(&self) -> BackgroundJobItemRepository<'_>;

        /// 取得任务、选择快照与各自逐项记录的跨集合操作入口；原子写入沿用用例事务，不在仓储内开启事务。
        fn bulk_job(&self) -> BulkJobRepository<'_>;
    }

    impl BulkJobExt for Database {
        type BulkSelectionSnapshotFilter = BulkSelectionSnapshotFilter;
        type BackgroundJobFilter = BackgroundJobFilter;

        fn bulk_selection_snapshots(&self) -> BulkSelectionSnapshotRepository<'_> {
            BulkSelectionSnapshotRepository::new(self, Self::BULK_SELECTION_SNAPSHOTS)
        }

        fn bulk_selection_items(&self) -> BulkSelectionItemRepository<'_> {
            BulkSelectionItemRepository::new(self, Self::BULK_SELECTION_ITEMS)
        }

        fn background_jobs(&self) -> BackgroundJobRepository<'_> {
            BackgroundJobRepository::new(self, Self::BACKGROUND_JOBS)
        }

        fn background_job_items(&self) -> BackgroundJobItemRepository<'_> {
            BackgroundJobItemRepository::new(self, Self::BACKGROUND_JOB_ITEMS)
        }

        fn bulk_job(&self) -> BulkJobRepository<'_> {
            BulkJobRepository::new(self)
        }
    }
}
/// 域 D05 `file_asset` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as FileAssetExt>::FILE_ASSETS` 等值。
mod file_asset {
    use mongodb::Database;

    use super::super::file_asset::FileAssetFilter;
    use crate::repository::owned::{DocumentAttachmentRepository, FileAssetRepository};

    /// 域 D05 仓储访问器。
    pub trait FileAssetExt {
        /// `file_asset` 集合名。
        const FILE_ASSETS: &'static str = "file_assets";
        /// `document_attachment` 集合名。
        const DOCUMENT_ATTACHMENTS: &'static str = "document_attachments";

        /// 文件资产列表筛选条件类型（定义见 `repository::file_asset`）。
        type FileAssetFilter;

        /// 取得 `file_asset` 集合的仓储，供文件身份、扫描与保留状态的读写；由调用方提供执行器。
        fn file_assets(&self) -> FileAssetRepository<'_>;

        /// 取得 `document_attachment` 集合的仓储，供文件与业务单据关联的读写；由调用方提供执行器。
        fn document_attachments(&self) -> DocumentAttachmentRepository<'_>;
    }

    impl FileAssetExt for Database {
        type FileAssetFilter = FileAssetFilter;

        fn file_assets(&self) -> FileAssetRepository<'_> {
            FileAssetRepository::new(self, Self::FILE_ASSETS)
        }

        fn document_attachments(&self) -> DocumentAttachmentRepository<'_> {
            DocumentAttachmentRepository::new(self, Self::DOCUMENT_ATTACHMENTS)
        }
    }
}
/// 域 D01 `source_registry` 仓储访问器。
///
/// 集合名常量定义为 trait 关联常量（唯一权威来源，conventions §4.3「Repository
/// 与索引共用同一常量」）：`indexes/` 与 `repository/` 均为冻结声明下的私有
/// 子树，模块路径无法互相引用；关联常量随 trait 公开可达，两侧统一取
/// `<mongodb::Database as SourceRegistryExt>::SOURCE_SYSTEMS` 等值。
mod source_registry {
    use mongodb::Database;

    use super::super::source_registry::{
        ExternalIdentityMapFilter, SourceRegistryRepository, SourceSystemFilter,
    };
    use crate::repository::owned::{
        ExternalIdentityMapRepository, ExternalIdentityTargetRepository, SourceSystemRepository,
    };

    /// 域 D01 仓储访问器。
    pub trait SourceRegistryExt {
        /// `source_system` 集合名。
        const SOURCE_SYSTEMS: &'static str = "source_systems";
        /// `external_identity_map` 集合名。
        const EXTERNAL_IDENTITY_MAPS: &'static str = "external_identity_maps";
        /// `external_identity_target` 集合名。
        const EXTERNAL_IDENTITY_TARGETS: &'static str = "external_identity_targets";

        /// 来源系统列表筛选条件类型（定义见 `repository::source_registry`）。
        type SourceSystemFilter;

        /// 外部身份映射列表筛选条件类型（定义见 `repository::source_registry`）。
        type ExternalIdentityMapFilter;

        /// 取得 `source_system` 集合的仓储，供来源系统登记和维护；由调用方提供执行器。
        fn source_systems(&self) -> SourceSystemRepository<'_>;

        /// 取得 `external_identity_map` 集合的仓储，供外部标识与内部身份关联的读写；由调用方提供执行器。
        fn external_identity_maps(&self) -> ExternalIdentityMapRepository<'_>;

        /// 取得 `external_identity_target` 集合的仓储，供外部映射目标及有效期的读写；由调用方提供执行器。
        fn external_identity_targets(&self) -> ExternalIdentityTargetRepository<'_>;

        /// 取得来源与外部身份映射的跨集合操作入口；原子写入沿用用例事务，不在仓储内开启事务。
        fn source_registry(&self) -> SourceRegistryRepository<'_>;
    }

    impl SourceRegistryExt for Database {
        type SourceSystemFilter = SourceSystemFilter;
        type ExternalIdentityMapFilter = ExternalIdentityMapFilter;

        fn source_systems(&self) -> SourceSystemRepository<'_> {
            SourceSystemRepository::new(self, Self::SOURCE_SYSTEMS)
        }

        fn external_identity_maps(&self) -> ExternalIdentityMapRepository<'_> {
            ExternalIdentityMapRepository::new(self, Self::EXTERNAL_IDENTITY_MAPS)
        }

        fn external_identity_targets(&self) -> ExternalIdentityTargetRepository<'_> {
            ExternalIdentityTargetRepository::new(self, Self::EXTERNAL_IDENTITY_TARGETS)
        }

        fn source_registry(&self) -> SourceRegistryRepository<'_> {
            SourceRegistryRepository::new(self)
        }
    }
}

pub use bulk_job::BulkJobExt;
pub use file_asset::FileAssetExt;
pub use source_registry::SourceRegistryExt;
