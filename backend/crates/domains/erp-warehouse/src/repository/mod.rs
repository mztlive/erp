//! 仓库 MongoDB 仓储与访问器。

pub mod extensions;
/// [`persistence_core::Repository`] 的集合别名。
///
/// 领域方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type WarehouseRepository<'a> = persistence_core::Repository<'a, crate::entity::warehouse::Warehouse>;
    pub type WarehouseRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::warehouse::WarehouseRevision>;
    pub type WarehouseSkuPolicyRepository<'a> =
        persistence_core::Repository<'a, crate::entity::warehouse::WarehouseSkuPolicy>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::warehouse::{
        WarehouseRepositoryExt, WarehouseRevisionRepositoryExt, WarehouseSkuPolicyRepositoryExt,
    };
}
pub mod warehouse;
mod warehouse_projection;

pub use extensions::WarehouseExt;
pub use owned::{WarehouseRepository, WarehouseRevisionRepository, WarehouseSkuPolicyRepository};
pub use warehouse::{
    WarehouseDomainRepository, WarehouseFilter, WarehouseRepositoryExt, WarehouseRevisionFilter,
    WarehouseRevisionRepositoryExt, WarehouseRevisionRow, WarehouseRow, WarehouseSkuPolicyFilter,
    WarehouseSkuPolicyRepositoryExt, WarehouseSkuPolicyRow,
};

pub(crate) mod directory;

pub use directory::authorized_warehouse_ids;

pub mod fulfillment_queue;
