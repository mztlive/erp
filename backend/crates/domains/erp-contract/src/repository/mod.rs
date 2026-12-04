//! 合同 MongoDB 仓储与访问器。

pub mod authorization;
pub mod contract;
pub mod customer_activity;
pub mod extensions;
/// [`persistence_core::Repository`] 的集合范围别名。
///
/// 领域专用方法是泛型仓储上的扩展 trait。
pub mod owned {
    pub type ContractRepository<'a> = persistence_core::Repository<'a, crate::entity::contract::Contract>;

    pub type ContractRevisionRepository<'a> =
        persistence_core::Repository<'a, crate::entity::contract::ContractRevision>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::contract::{ContractRepositoryExt, ContractRevisionRepositoryExt};
    pub use super::scope::ContractRepositoryScopeExt;
}

pub mod scope;
pub mod templates;

pub use contract::{
    ContractDomainRepository, ContractFilter, ContractRepositoryExt, ContractRevisionRepositoryExt,
    ContractRow,
};
pub use extensions::ContractExt;
pub use owned::{ContractRepository, ContractRevisionRepository};
pub use scope::{ContractReadScope, ContractRepositoryScopeExt};

pub mod list_search;

pub mod recognition;
