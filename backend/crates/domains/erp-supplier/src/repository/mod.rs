//! 供应商 MongoDB 仓储与访问器。

pub mod extensions;
/// [`persistence_core::Repository`] 的集合别名。
///
/// 领域方法是通用仓储上的扩展 trait。
pub mod owned {
    pub type SupplierAccountRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier::SupplierAccount>;
    pub type SupplierCapabilityRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier::SupplierCapability>;
    pub type SupplierCommercialProfileRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier::SupplierCommercialProfileRevision>;
    pub type SupplierProfileCommandRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier::SupplierProfileCommand>;
    pub type SupplierQualificationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier::SupplierQualification>;
    pub type SupplierQualificationCapabilityRepository<'a> =
        persistence_core::Repository<'a, crate::entity::supplier::SupplierQualificationCapability>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::scope::SupplierAccountRepositoryScopeExt;
    pub use super::supplier::{
        SupplierAccountRepositoryExt, SupplierCapabilityRepositoryExt,
        SupplierCommercialProfileRevisionRepositoryExt, SupplierProfileCommandRepositoryExt,
        SupplierQualificationCapabilityRepositoryExt, SupplierQualificationRepositoryExt,
    };
}
pub mod scope;
pub mod supplier;

pub use extensions::SupplierExt;
pub use owned::{
    SupplierAccountRepository, SupplierCapabilityRepository, SupplierCommercialProfileRevisionRepository,
    SupplierProfileCommandRepository, SupplierQualificationCapabilityRepository,
    SupplierQualificationRepository,
};
pub use scope::{SupplierAccountRepositoryScopeExt, SupplierReadScope, SupplierVersion};
pub use supplier::{
    SupplierAccountFilter, SupplierAccountRepositoryExt, SupplierAccountRow, SupplierCapabilityFilter,
    SupplierCapabilityRepositoryExt, SupplierCommercialProfileFilter,
    SupplierCommercialProfileRevisionRepositoryExt, SupplierDetailBundle, SupplierListBundle,
    SupplierListSearchInput, SupplierProfileCommandRepositoryExt,
    SupplierQualificationCapabilityRepositoryExt, SupplierQualificationFilter,
    SupplierQualificationHealthFilter, SupplierQualificationRepositoryExt, SupplierRepository,
};

pub mod handover_receipt;
