//! D03 审批政策、定义管理与目标运行编排。
//!
//! 旧 bootstrap、编译期 registry、resolver 与 runtime 已删除。
//! 目标运行只通过 `execution` 进入 BPM，不得回退旧步骤模型。
pub mod dynamic_assignees;

pub mod action;
pub mod assignee_source;
pub mod binding;
pub mod business_adapter;
pub mod definition;
pub mod definition_assignees;
pub mod definition_dto;
use crate::dto::approval as dto;
pub mod document_runtime;
pub mod execution;
pub mod frozen_materials;
pub mod policy;
pub mod process_kind;
pub mod read;
pub mod resubmission;
pub mod runtime_summary;
mod scope;
pub mod stock_adjustment;
pub mod upgrade_subject;

pub use action::{
    ApprovalActionContext, ApprovalActionFuture, ApprovalDomainActionPort, BlockedCancelActionParams,
    DecisionActionParams, FailClosedApprovalActionPort,
};
pub use dto::{
    ApprovalCancelBlockedCommand, ApprovalCancelCommand, ApprovalDecisionCommand, ApprovalResumeCommand,
    ApprovalStartCommand,
};
pub(crate) use scope::approver_qualification;
pub use scope::{
    approval_participant_permissions_with_executor, definition_management_visibility_with_executor,
    require_approval_management_with_executor,
};
pub use upgrade_subject::{
    ApprovalUpgradeSubjectFacts, ensure_initial_unsubmitted_approval_upgrade_subject,
    load_approval_upgrade_subject_facts,
};

pub mod copies;
