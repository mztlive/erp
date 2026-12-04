//! 审批启动、冻结材料及精确命令结果恢复的跨域执行合同。
pub mod approval_materials;
pub mod approval_recovery;
pub mod approval_start;
pub mod approver_directory;
pub mod commerce_authorization;
mod errors;
pub mod notifications;
pub use errors::{Error, Result};
pub mod runtime_port;
pub mod workflow_audit;
pub use runtime_port::{ApprovalRuntime, ApprovalRuntimePort};

pub mod resource_grants;

pub mod upgrade;

pub mod repository;
pub mod startup;

pub mod order_source;
pub mod supplier_catalog;
pub mod workflow;
