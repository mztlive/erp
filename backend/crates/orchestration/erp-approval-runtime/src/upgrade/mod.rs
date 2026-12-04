//! 审批绑定升级在原命令事务中向各拥有领域核对单据和来源。
mod errors;
mod sales_subject;
mod upgrade_documents;
mod upgrade_shared;
mod upgrade_subject;
pub use upgrade_subject::ApprovalUpgradeSubjects;
