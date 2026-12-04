use application_core::AuditActor;
use erp_core::ids::StockAdjustmentId;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::inventory;
use mongodb::Database;
use persistence_core::Executor;

use super::InventoryService;
use crate::dto::{StockAdjustmentLineView, StockAdjustmentView};
use crate::entity::inventory::{StockAdjustment, StockAdjustmentLine, StockMovement};
use crate::error::{Error, Result};
use crate::repository::InventoryExt;

/// 在审批材料读取的原快照中验证库存调整单详情权限，并按主键加载真实单据。
pub async fn readable_stock_adjustment(
    db: &Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<StockAdjustment> {
    ensure_adjustment_snapshot(executor)?;
    let target = AccessTarget::record(id).map_err(|error| hide_unreadable_adjustment(error.into()))?;
    authorization
        .require(actor, &inventory::STOCK_ADJUSTMENT_DETAIL, target, executor)
        .await
        .map_err(|error| hide_unreadable_adjustment(error.into()))?;
    load_adjustment(db, id, executor).await
}

fn ensure_adjustment_snapshot(executor: &dyn Executor) -> Result<()> {
    if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
        return Err(crate::error::messages::inventory::read_inventory_unreadable());
    }
    Ok(())
}

fn hide_unreadable_adjustment(error: Error) -> Error {
    match error {
        Error::Forbidden(_) | Error::NotFound(_) => {
            crate::error::messages::inventory::readable_stock_adjustment_inventory_not_found()
        },
        other => other,
    }
}

async fn load_adjustment(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<StockAdjustment> {
    db.stock_adjustments()
        .find_by_id(id, executor)
        .await?
        .ok_or_else(crate::error::messages::inventory::readable_stock_adjustment_inventory_not_found)
}

impl InventoryService {
    /// 在同一快照先验证完整对象授权再加载表头；拒绝结果隐藏资源存在性。
    /// 返回未删除且落在读取范围内的调整单。
    /// `id` 为调整单主键；`executor` 为调用方读取快照，不开启嵌套事务。
    /// 调整单不存在、账号未激活或仓库不在读取范围时返回 `Error::NotFound`。授权或仓储查询失败时返回对应错误。
    pub async fn readable_stock_adjustment(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<StockAdjustment> {
        ensure_adjustment_snapshot(executor)?;
        self.authorization
            .require_adjustment(actor, id, executor)
            .await
            .map_err(hide_unreadable_adjustment)?;
        load_adjustment(&self.db, id, executor).await
    }

    /// 按主键读取库存调整单，不做仓库范围校验。
    /// 返回未删除的调整单。
    /// `id` 为调整单主键；`executor` 为调用方已授权的原事务或读取阶段执行器。
    /// 不存在时返回 `Error::NotFound`。仓储查询失败时返回对应错误。
    pub async fn load_stock_adjustment(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<StockAdjustment> {
        load_adjustment(&self.db, id, executor).await
    }

    /// 按调整单主键读取全部明细。
    /// 返回该调整单的明细集合。
    /// `adjustment_id` 为调整单主键；`executor` 为调用方读取快照。
    /// 数据库查询失败时返回仓储错误。
    pub async fn load_adjustment_lines(
        &self,
        adjustment_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<StockAdjustmentLine>> {
        let id = StockAdjustmentId::new(adjustment_id.to_string());
        Ok(self
            .db
            .inventory()
            .adjustment_lines_by_adjustment_ids(std::slice::from_ref(&id), executor)
            .await?)
    }

    /// 按来源单据读取过账流水。
    /// 返回该来源单据产生的库存流水。
    /// `document_id` 为来源单据主键；`executor` 为调用方读取快照。
    /// 数据库查询失败时返回仓储错误。
    pub async fn load_movements_for_source_document(
        &self,
        document_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<StockMovement>> {
        Ok(self.db.inventory().movements_for_source_document(document_id, executor).await?)
    }
}

impl From<StockAdjustment> for StockAdjustmentView {
    // 从调整单实体构造视图；申请人与当前审批人须另按快照/开放任务投影。
    fn from(adjustment: StockAdjustment) -> Self {
        Self {
            id: adjustment.base.id,
            adjustment_no: adjustment.adjustment_no,
            warehouse_id: adjustment.warehouse_id.to_string(),
            reason_type: adjustment.reason_type,
            status: adjustment.status,
            prepared_by: adjustment.prepared_by,
            prepared_by_name: None,
            submitted_by: None,
            submitted_by_name: None,
            current_assignee: None,
            current_assignee_name: None,
            reviewed_by: adjustment.reviewed_by,
            finance_reviewed_by: adjustment.finance_reviewed_by,
            note: adjustment.note,
            occurred_at: adjustment.occurred_at.map(|instant| instant.unix_secs()),
            version: adjustment.base.version.to_string(),
            created_at: adjustment.base.created_at,
        }
    }
}

impl From<StockAdjustmentLine> for StockAdjustmentLineView {
    // 从调整明细实体构造视图。
    fn from(line: StockAdjustmentLine) -> Self {
        Self {
            id: line.base.id,
            sku_id: line.sku_id.to_string(),
            sku_code: None,
            sku_name: None,
            quantity: line.quantity,
            direction: line.direction,
        }
    }
}

#[cfg(test)]
mod people_projection_tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use erp_core::AccountKind;
    use mongodb::Client;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;
    use crate::ports::AuthorizationPort;

    struct DeniedAuthorization(bool);

    #[async_trait]
    impl AuthorizationPort for DeniedAuthorization {
        async fn require_adjustment_update(
            &self,
            _: &AuditActor,
            _: &str,
            _: &mut dyn Executor,
        ) -> Result<()> {
            panic!("详情读取不得检查修改资格")
        }

        async fn require_adjustment(
            &self,
            actor: &AuditActor,
            id: &str,
            executor: &mut dyn Executor,
        ) -> Result<()> {
            assert_eq!((actor.id(), id), ("reader", "adjustment"));
            assert!(executor.boundary().unwrap().is_snapshot());
            if self.0 {
                Err(Error::Internal("authorization-unavailable".into()))
            } else {
                Err(Error::Forbidden("denied".into()))
            }
        }
    }

    #[tokio::test]
    async fn adjustment_detail_authorizes_before_any_record_read_and_preserves_evidence_failures() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("adjustment_access_unit");
        let actor = AuditActor::new("reader".into(), "reader".into(), AccountKind::Admin);
        for unavailable in [false, true] {
            let service = InventoryService::new(db.clone(), Arc::new(DeniedAuthorization(unavailable)));

            let result = service
                .readable_stock_adjustment("adjustment", &actor, &mut SnapshotExecutor::default())
                .await;
            if unavailable {
                assert!(
                    matches!(result, Err(Error::Internal(value)) if value == "authorization-unavailable")
                );
            } else {
                assert!(matches!(result, Err(Error::NotFound(_))));
            }
        }
    }
}
