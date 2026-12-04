//! 审批绑定升级在原命令事务中向各拥有领域核对单据和来源。
mod binding_facts;
mod errors;
pub use binding_facts::{document_binding_facts, order_binding_facts};
mod sales_subject;
mod upgrade_documents;
mod upgrade_shared;
mod upgrade_subject;
pub use upgrade_subject::ApprovalUpgradeSubjects;
