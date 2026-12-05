//! 工作项与门户命令共用的精确申请资格。
use application_core::AuditActor;
use erp_core::AccountKind;
use erp_identity::{AccountDirectoryService, AuthorizationService};
use mongodb::Database;
use persistence_core::Executor;

use crate::{Error, RequestAction, RequestTarget, Result, require_request};

/// 证明内部账号可读取当前精确申请对应的供应商及供给。
///
/// 数据库、内部权限来源、真实内部账号、精确申请与调用方执行器。
///
/// 对象在范围内为真；不存在或禁止为假。
///
/// 授权漂移、配置或基础设施错误保持失败关闭。
pub async fn request_readable(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let Some(target) = RequestTarget::load(db, id, executor).await? else {
        return Ok(false);
    };
    match require_request(authorization, actor, target, RequestAction::Read, executor).await {
        Ok(()) => Ok(true),
        Err(Error::Forbidden(_) | Error::NotFound(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

/// 使用当前事务中的账号事实验证内部操作人。
pub async fn require_internal_actor(
    db: &Database,
    actor: &AuditActor,
    executor: &mut dyn Executor,
) -> Result<()> {
    if actor.kind() != AccountKind::Admin {
        return Err(crate::errors::supplier_disallowed());
    }

    let current = AccountDirectoryService::new(db.clone())
        .account(actor.id(), executor)
        .await?
        .ok_or_else(crate::errors::internal_actor_unauthenticated)?;
    if !current.matches_actor(actor) {
        return Err(crate::errors::current_matches_actor_actor_unauthenticated());
    }
    Ok(())
}

/// 为任务创建、转交和工作台提供同一具体申请业务处理资格。
///
/// 组合层数据库、权限来源、当前内部处理人、精确申请及调用方执行器。
///
/// 实际领域动作和对象范围均满足时为真；不存在或权限拒绝为假。
///
/// 身份、权限版本、配置或持久化错误保持失败关闭。
pub async fn request_reviewable(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<bool> {
    let Some(target) = RequestTarget::load(db, id, executor).await? else {
        return Ok(false);
    };
    decision_access_result(require_request_review(db, authorization, actor, target, executor).await)
}

/// 在原执行器中验证审核资格和内部账号身份。
pub async fn require_request_review(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    target: RequestTarget,
    executor: &mut dyn Executor,
) -> Result<()> {
    let result = require_request(authorization, actor, target, RequestAction::Review, executor).await;
    if matches!(&result, Err(Error::Forbidden(_))) {
        require_internal_actor(db, actor, executor).await?;
    }
    result
}

fn decision_access_result(result: Result<()>) -> Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(Error::Forbidden(_) | Error::NotFound(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualification_denials_are_distinct_from_policy_and_infrastructure_errors() {
        assert!(decision_access_result(Ok(())).unwrap());
        assert!(!decision_access_result(Err(Error::Forbidden("缺少供给创建资格".into()))).unwrap());
        assert!(!decision_access_result(Err(Error::NotFound("供给不在更新范围内".into()))).unwrap());
        assert!(matches!(
            decision_access_result(Err(Error::ConflictError("DATA_SCOPE_CHANGED".into()))),
            Err(Error::ConflictError(message)) if message == "DATA_SCOPE_CHANGED"
        ));
        assert!(matches!(
            decision_access_result(Err(Error::Internal("授权未装配".into()))),
            Err(Error::Internal(message)) if message == "授权未装配"
        ));
    }
}
