//! 审计日志与尝试记录的仓储及集合访问器。

mod attempt;
mod audit_log;
pub mod extensions;
/// [`persistence_core::Repository`] 的集合范围别名。
///
/// 领域方法是通用仓储上的扩展 trait。
pub mod owned {
    pub type AuditLogRepository<'a> = persistence_core::Repository<'a, crate::entity::AuditLog>;
}
/// 集合仓储的扩展 trait。
pub mod prelude {
    pub use super::audit_log::AuditLogRepositoryExt;
}
mod timeline;

pub use attempt::AuditAttemptExt;
pub use audit_log::{AuditLogFilter, AuditLogRepositoryExt};
pub use extensions::AuditExt;
pub use owned::AuditLogRepository;
pub use timeline::{AuditTimelineRepositoryExt, TimelineTarget};
