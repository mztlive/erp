//! 库存调整普通撤回授权：原提交人和运行管理员沿调用方快照重新证明身份。

use application_core::AuditActor;
use bpm::model::ApprovalProcessInstance;
use erp_identity::AuthorizationService;
use erp_workflow::entity::approval_integration::ApprovalSubjectSnapshot;
use erp_workflow::service::approval::stock_adjustment::{
    cancel_authorization_snapshot, require_cancel_snapshot,
};
use mongodb::Database;
use persistence_core::Executor;

use super::InventoryAdjustmentProcess;
use crate::Result;

/// 普通撤回的授权身份，用于审计应急代办路径。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CancelAuthority {
    Submitter,
    RuntimeAdmin,
}

/// 事务内重新证明的普通撤回授权事实。
pub struct CancelAuthorization {
    pub(crate) authority: CancelAuthority,
    pub(crate) submitted_by: String,
    pub(crate) responsible_org_id: String,
}

impl CancelAuthority {
    // 将撤回时使用的身份转换成中文名称，区分原提交人和审批管理员。
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Submitter => "原提交人",
            Self::RuntimeAdmin => "审批管理员",
        }
    }
}

// 读取取消计划所需的冻结提交人及责任组织；写事务另行执行完整授权。
//
// service、instance为当前用例与精确实例，actor为待执行操作人，executor为已授权准备快照。仅用于准备计划的责任事实，不代表授权通过。
//
// 冻结快照缺失或与实例不匹配时返回错误。
pub(crate) async fn cancel_authority_facts(
    service: &InventoryAdjustmentProcess,
    instance: &ApprovalProcessInstance,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<CancelAuthorization> {
    let snapshot = cancel_authorization_snapshot(&service.db, instance, executor).await?;
    Ok(cancel_facts(snapshot, actor))
}

// 写事务按已校验的审批实例重新证明根资格和完整来源资格。
pub(crate) async fn authorize_with(
    identity_service: &AuthorizationService,
    db: &Database,
    instance: &ApprovalProcessInstance,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<CancelAuthorization> {
    let snapshot = require_cancel_snapshot(identity_service, db, instance, actor, executor).await?;
    Ok(cancel_facts(snapshot, actor))
}

fn cancel_facts(snapshot: ApprovalSubjectSnapshot, actor: &AuditActor) -> CancelAuthorization {
    CancelAuthorization {
        authority: if snapshot.payload.submitted_by == actor.id() {
            CancelAuthority::Submitter
        } else {
            CancelAuthority::RuntimeAdmin
        },
        submitted_by: snapshot.payload.submitted_by,
        responsible_org_id: snapshot.payload.responsible_org_id,
    }
}
