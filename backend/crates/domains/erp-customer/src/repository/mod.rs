//! 客户 MongoDB 仓储与访问器。

pub mod customer;
pub mod customer_shared;
pub mod extensions;
/// [`persistence_core::Repository`] 的集合别名。
///
/// 领域方法是通用仓储上的扩展 trait。
pub mod owned {
    pub type CustomerAccountRepository<'a> =
        persistence_core::Repository<'a, crate::entity::customer::CustomerAccount>;
    pub type CustomerAssignmentRepository<'a> =
        persistence_core::Repository<'a, crate::entity::customer::CustomerAssignment>;
    pub type CustomerProfileCommandRepository<'a> =
        persistence_core::Repository<'a, crate::entity::customer::CustomerProfileCommand>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::customer::{
        CustomerAccountRepositoryExt, CustomerAssignmentRepositoryExt, CustomerProfileCommandRepositoryExt,
    };
}
pub mod scope;

pub use customer::{
    CustomerAccountFilter, CustomerAccountRepositoryExt, CustomerAccountRow, CustomerAssignmentFilter,
    CustomerAssignmentRepositoryExt, CustomerAssignmentRow, CustomerProfileCommandRepositoryExt,
};
pub use extensions::CustomerExt;
pub use owned::{CustomerAccountRepository, CustomerAssignmentRepository, CustomerProfileCommandRepository};
pub use scope::{CustomerReadScope, CustomerVersion};
