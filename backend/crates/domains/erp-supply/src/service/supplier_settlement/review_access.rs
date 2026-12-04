//! 复核重放通过固定入口重验精确任务身份及当前指派。

use application_core::AuditActor;
use erp_identity::{AccessTarget, AuthorizationService, Result};
use erp_permissions::supplier_settlement;
use persistence_core::Executor;

/// 确定供应商结算复核的适用条件时，在原事务核验原复核任务的当前责任和完整功能资格。
///
/// # 参数
/// task_id 和 task_version 来自原事务读取的复核任务。
///
/// # 返回
/// 精确任务版本、当前指派与确认资格都有效时成功。
///
/// # 错误
/// 授权、版本及事实读取失败原样传播。
pub async fn require_reviewer(
    authorization: &AuthorizationService,
    actor: &AuditActor,
    task_id: &str,
    task_version: u64,
    executor: &mut dyn Executor,
) -> Result<()> {
    authorization
        .require(
            actor,
            &supplier_settlement::STATEMENT_REVIEW_DECIDE,
            AccessTarget::Task { id: task_id.to_owned(), version: task_version.to_string() },
            executor,
        )
        .await?;
    Ok(())
}
