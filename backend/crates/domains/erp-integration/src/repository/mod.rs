//! 集成域查询投影与本域持久化。

pub mod authorization;
pub mod detail;
mod extensions;
pub mod integration_ops;
pub mod organization;
/// [`persistence_core::Repository`] 按集合区分的别名。
///
/// 领域方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type InboxMessageRepository<'a> =
        persistence_core::Repository<'a, crate::entity::integration_ops::InboxMessage>;

    pub type IntegrationErrorTaskRepository<'a> =
        persistence_core::Repository<'a, crate::entity::integration_ops::IntegrationErrorTask>;

    pub type ReconciliationDifferenceRepository<'a> =
        persistence_core::Repository<'a, crate::entity::integration_ops::ReconciliationDifference>;

    pub type ReconciliationDifferenceResolutionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::integration_ops::ReconciliationDifferenceResolution>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::integration_ops::{
        InboxMessageRepositoryExt, IntegrationErrorTaskRepositoryExt, ReconciliationDifferenceRepositoryExt,
        ReconciliationDifferenceResolutionBatchExt, ReconciliationDifferenceResolutionRepositoryExt,
    };
}

pub use extensions::IntegrationOpsExt;
pub use integration_ops::{
    InboxMessageRepositoryExt, IntegrationErrorTaskRepositoryExt, ReconciliationDifferenceRepositoryExt,
    ReconciliationDifferenceResolutionBatchExt, ReconciliationDifferenceResolutionRepositoryExt,
};

mod command_receipt;
pub use command_receipt::{IntegrationCommandExt, IntegrationCommandRepositoryExt};
mod supplier_callback;
pub use supplier_callback::{
    SupplierCallbackExt, SupplierCallbackRepositoryExt, pending_catalog_callbacks, pending_order_callbacks,
};
mod supplier_credential;
mod supplier_message;
pub use supplier_credential::{SupplierCredentialExt, SupplierCredentialRepository};
pub use supplier_message::{
    SupplierMessageConsumerRepositoryExt, SupplierMessageExt, SupplierPulledMessageRepositoryExt,
};
