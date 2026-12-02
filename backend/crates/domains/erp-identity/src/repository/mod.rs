//! 身份领域的 MongoDB 仓储、策略存储与集合访问器。

pub mod access_control;
mod account_core;
pub mod authorization;
pub(crate) mod database_reset;
pub mod extensions;
pub mod organization;
/// 按集合别名包装 [`persistence_core::Repository`]。
///
/// 领域特有方法是通用仓储上的扩展 trait。
pub mod owned {
    pub type AccountCoreRepository<'a> = persistence_core::Repository<'a, crate::entity::AccountCore>;
    pub type PersonQueryQualificationRepository<'a> =
        persistence_core::Repository<'a, crate::entity::person_directory::PersonQueryQualification>;
    pub type AuditEventRepository<'a> =
        persistence_core::Repository<'a, crate::entity::access_control::AuditEvent>;
    pub type RoleRepository<'a> = persistence_core::Repository<'a, crate::entity::Role>;

    pub type PersonDataScopeRepository<'a> =
        persistence_core::Repository<'a, crate::entity::access_control::person_scope::PersonDataScope>;
}
mod person_directory;
pub(crate) mod person_directory_query;
pub(crate) mod policy_receipt;
pub mod policy_store;
pub mod portal;
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::access_control::AuditEventRepositoryExt;
    pub use super::account_core::AccountCoreRepositoryExt;
    pub use super::person_directory::PersonQueryQualificationRepositoryExt;
    pub use super::role::RoleRepositoryExt;
}
mod role;
pub use access_control::{AuditEventFilter, AuditEventRepositoryExt, AuditEventRow};
pub use account_core::AccountCoreRepositoryExt;
pub use extensions::AccessControlExt;
pub use organization::OrganizationRepository;
pub use owned::{
    AccountCoreRepository, AuditEventRepository, PersonQueryQualificationRepository, RoleRepository,
};
pub use person_directory::PersonQueryQualificationRepositoryExt;
pub use policy_store::{CASBIN_RULES, PolicyStore};
pub use role::RoleRepositoryExt;

pub mod resource_grants;

pub(crate) mod fingerprint;
