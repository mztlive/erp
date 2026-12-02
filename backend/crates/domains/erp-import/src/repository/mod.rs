//! 导入 MongoDB 仓储与访问器。

mod command_receipt;
pub mod extensions;
pub use command_receipt::ImportCommandReceiptExt;
pub mod legacy_import;
/// [`persistence_core::Repository`] 的集合作用域别名。
///
/// 领域专用方法是通用仓储上的扩展 trait。
pub mod owned {
    pub type LegacyImportBatchRepository<'a> =
        persistence_core::Repository<'a, crate::entity::legacy_import::LegacyImportBatch>;

    pub type LegacyImportRowRepository<'a> =
        persistence_core::Repository<'a, crate::entity::legacy_import::LegacyImportRow>;

    pub type LegacyImportConfirmationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::legacy_import::LegacyImportConfirmation>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::legacy_import::{
        LegacyImportBatchRepositoryExt, LegacyImportConfirmationRepositoryExt,
        LegacyImportConfirmationSupersedeBatchExt, LegacyImportRowApplyScopeExt,
        LegacyImportRowFailedRetryExt, LegacyImportRowRepositoryExt,
    };
}

pub use extensions::LegacyImportExt;
pub use legacy_import::{
    LegacyImportApplyScope, LegacyImportBatchFilter, LegacyImportBatchRepositoryExt, LegacyImportBatchRow,
    LegacyImportConfirmationFilter, LegacyImportConfirmationRepositoryExt, LegacyImportConfirmationRow,
    LegacyImportConfirmationSupersedeBatchExt, LegacyImportRepository, LegacyImportRowApplyScopeExt,
    LegacyImportRowFailedRetryExt, LegacyImportRowFilter, LegacyImportRowRepositoryExt, LegacyImportRowRow,
};
pub use owned::{LegacyImportBatchRepository, LegacyImportConfirmationRepository, LegacyImportRowRepository};

#[cfg(test)]
mod bson_roundtrip;
