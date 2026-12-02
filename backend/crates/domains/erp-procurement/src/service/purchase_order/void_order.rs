//! 采购草稿作废的目标约束、当前提交校验和状态持久化。

use persistence_core::Executor;

use crate::entity::purchase_order::{PurchaseOrder, PurchaseOrderStatus, SubmissionStatus};
use crate::repository::PurchaseOrderExt;
use crate::{Error, Result};

/// 按 ID 加载待作废采购单。
///
/// 本函数不把采购单状态转换为幂等回放语义。
///
/// 返回存在的采购单。采购单不存在或仓储读取失败时返回错误。
///
/// 沿用调用方的执行器，不另开事务。
pub async fn load_purchase_order(
    db: &mongodb::Database,
    purchase_order_id: &str,
    executor: &mut dyn Executor,
) -> Result<PurchaseOrder> {
    super::shared::load_order_by_id(db, purchase_order_id, executor).await
}

/// 校验采购草稿作废目标的创建人、已作废状态、版本和草稿状态。
///
/// 只有命中稳定收据的请求可以把已作废结果标记为回放。
///
/// 当前账号可作废且版本、状态匹配时返回 `Ok(())`。非创建人返回不存在；已作废但无收据返回 409；其余版本或状态不匹配返回对应错误。
///
/// - `current_version`：采购单当前乐观锁版本。
/// - `status`：采购单当前状态。
pub fn ensure_void_target(
    created_by: &str,
    current_version: u64,
    status: PurchaseOrderStatus,
    expected_lock_version: u64,
    actor_id: &str,
) -> Result<()> {
    if created_by != actor_id {
        return Err(Error::NotFound(
            crate::error::messages::purchase_order::PURCHASE_ORDER_VOID_NOT_FOUND.to_string(),
        ));
    }
    if status == PurchaseOrderStatus::Voided {
        return Err(Error::ConflictError(
            crate::error::messages::purchase_order::PURCHASE_ORDER_VOID_ALREADY_VOIDED.to_string(),
        ));
    }
    if current_version != expected_lock_version {
        return Err(Error::ConflictError(
            crate::error::messages::purchase_order::LOAD_CHANGEABLE_ORDER_UPDATE_REVISION_CONFLICT
                .to_string(),
        ));
    }
    if !matches!(status, PurchaseOrderStatus::Draft | PurchaseOrderStatus::Rejected) {
        return Err(Error::BusinessLogicError(
            crate::error::messages::purchase_order::ENSURE_VOID_TARGET_REQUIRES_DRAFT.to_string(),
        ));
    }
    Ok(())
}

/// 校验采购单当前提交仍为可作废草稿。
///
/// 已形成不可变提交的采购单禁止直接作废。
///
/// 当前提交存在且仍为草稿时返回 `Ok(())`。当前提交引用缺失、提交不存在、提交已冻结或仓储读取失败时返回错误。
///
/// 沿用调用方的执行器，不另开事务。
pub async fn ensure_current_submission_is_draft(
    db: &mongodb::Database,
    order: &PurchaseOrder,
    executor: &mut dyn Executor,
) -> Result<()> {
    let submission_id = order.current_submission_id.as_deref().ok_or_else(|| {
        Error::BusinessLogicError(
            crate::error::messages::purchase_order::PURCHASE_ORDER_DRAFT_MISSING.to_string(),
        )
    })?;
    let submission =
        db.purchase_order_submissions().find_by_id(submission_id, executor).await?.ok_or_else(|| {
            Error::NotFound(crate::error::messages::purchase_order::PROCUREMENT_DRAFT_NOT_FOUND.to_string())
        })?;
    if submission.status != SubmissionStatus::Draft {
        return Err(Error::BusinessLogicError(
            crate::error::messages::purchase_order::PROCUREMENT_SUBMISSION_DISALLOWED.to_string(),
        ));
    }
    Ok(())
}

/// 在调用方执行器中推进已校验采购草稿为作废状态并执行版本 CAS。
///
/// 调用方必须先完成来源销售 guard 写入；本方法不得另开事务。
///
/// 原状态不允许作废时返回 `Logic`；版本冲突或仓储写入失败时保留原错误。
///
/// `order` 为已校验、带期望版本的采购单。
pub async fn persist_voided_order(
    db: &mongodb::Database,
    order: &mut PurchaseOrder,
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    order.transition(PurchaseOrderStatus::Voided, actor_id).map_err(Error::Logic)?;
    db.purchase_orders().update(order, executor).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{PurchaseOrderStatus, ensure_void_target};
    use crate::Error;

    // 验证没有匹配收据的已作废采购单不会被标记为任意请求回放。
    #[test]
    fn voided_order_without_receipt_is_conflict() {
        let result = ensure_void_target("actor-1", 5, PurchaseOrderStatus::Voided, 4, "actor-1");
        assert!(matches!(result, Err(Error::ConflictError(_))));
    }
}
