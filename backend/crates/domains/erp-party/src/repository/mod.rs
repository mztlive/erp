//! 主体 MongoDB 仓储与访问器。

pub mod extensions;
/// [`persistence_core::Repository`] 的集合别名。
///
/// 领域方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type PartyRepository<'a> = persistence_core::Repository<'a, crate::entity::party::Party>;
    pub type PartyRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::party::PartyRevision>;
    pub type PartyContactRepository<'a> =
        persistence_core::Repository<'a, crate::entity::party::PartyContact>;
    pub type PartyAddressRepository<'a> =
        persistence_core::Repository<'a, crate::entity::party::PartyAddress>;
    pub type PartyTaxProfileRepository<'a> =
        persistence_core::Repository<'a, crate::entity::party::PartyTaxProfile>;
    pub type PartyBankAccountRepository<'a> =
        persistence_core::Repository<'a, crate::entity::party::PartyBankAccount>;
}
pub mod party;
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::party::{
        PartyAddressRepositoryExt, PartyBankAccountRepositoryExt, PartyContactRepositoryExt,
        PartyRepositoryCompanyExt, PartyRepositoryExt, PartyRevisionRepositoryExt,
        PartyTaxProfileRepositoryExt,
    };
}

pub use extensions::PartyExt;
pub use owned::{
    PartyAddressRepository, PartyBankAccountRepository, PartyContactRepository, PartyRepository,
    PartyRevisionRepository, PartyTaxProfileRepository,
};
pub use party::{
    PartyAddressFilter, PartyAddressRepositoryExt, PartyBankAccountFilter, PartyBankAccountRepositoryExt,
    PartyContactFilter, PartyContactRepositoryExt, PartyDomainRepository, PartyFilter,
    PartyRepositoryCompanyExt, PartyRepositoryExt, PartyRevisionFilter, PartyRevisionRepositoryExt,
    PartyTaxProfileFilter, PartyTaxProfileRepositoryExt,
};

pub(crate) mod directory;

pub mod exact_identity;

pub mod identity_guard;
