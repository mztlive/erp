//! 精确申请对象授权供工作项、内部读取与命令统一复用。

use std::sync::Arc;

use application_core::AuditActor;
use erp_identity::AuthorizationService;
use mongodb::Database;
use persistence_core::Executor;

pub use super::repository::material_mappings;
use super::request_access::{RequestAction, RequestTarget, require_request};
use crate::{Error, Result};

/// 证明内部账号可读取当前精确申请对应的供应商及供给。
///
/// 数据库、内部权限来源、真实内部账号、精确申请与调用方执行器。
///
/// 对象在范围内为真；不存在或禁止为假。
///
/// 授权漂移、配置或基础设施错误保持失败关闭。
pub async fn request_readable(
    db: &Database,
    authorization: &Arc<AuthorizationService>,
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
