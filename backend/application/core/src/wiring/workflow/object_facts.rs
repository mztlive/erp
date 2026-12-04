//! 由所属领域读取工作项命令核验的版本与责任。

use std::collections::HashMap;

use async_trait::async_trait;
use erp_core::common::time::Instant;
use erp_procure_to_pay::procure_to_pay::responsibility::fulfillment as purchase_responsibility;
use erp_supplier_catalog::integration_resolution::{w29_close, w29_reassign};
use erp_workflow::Result as WorkflowResult;
use erp_workflow::entity::work_item::WorkItem;
use erp_workflow::ports::{ObjectFactPort, ObjectKind, TaskSubject, W29CloseFact};
use mongodb::Database;
use persistence_core::Executor;

use super::map_service;
use crate::wiring::errors::Error;

/// 工作项命令消费的领域对象事实。
#[derive(Clone)]
pub struct WorkflowObjectFacts {
    pub(super) db: Database,
}
impl WorkflowObjectFacts {
    /// 绑定工作项授权要用的领域仓库，构造时不读取。
    /// 沿用调用方的数据库与执行器。
    pub fn new(db: Database) -> Self {
        Self { db }
    }
    fn db(&self) -> &Database {
        &self.db
    }
}
#[async_trait]
impl ObjectFactPort for WorkflowObjectFacts {
    async fn task_subject(
        &self,
        kind: ObjectKind,
        id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<Option<TaskSubject>> {
        super::task_subject::load(&self.db, kind, id, executor)
            .await
            .map_err(|error| map_service(Error::from(error)))
    }
    async fn counterparty_is_active(
        &self,
        kind: &str,
        id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<bool> {
        self.active(kind, id, executor).await
    }
    async fn counterparty_numbers(
        &self,
        kind: &str,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> WorkflowResult<HashMap<String, String>> {
        self.numbers(kind, ids, executor).await
    }
    async fn external_identity_map_exists(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<bool> {
        use erp_support::SourceRegistryExt;
        Ok(self.db.external_identity_maps().find_by_id(id, executor).await?.is_some())
    }
    async fn assignment_separation_actors(
        &self,
        item: &WorkItem,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<Vec<String>> {
        let _ = (item, executor);
        Ok(Vec::new())
    }
    async fn purchase_order_fulfillment_scope(
        &self,
        selected: &WorkItem,
        purchase_order_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<(String, Vec<WorkItem>)> {
        purchase_responsibility::purchase_order_fulfillment_scope(
            self.db(),
            selected,
            purchase_order_id,
            executor,
        )
        .await
    }
    async fn reassign_purchase_order_owner(
        &self,
        purchase_order_id: &str,
        target_user_id: &str,
        actor_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<()> {
        purchase_responsibility::reassign_purchase_order_owner(
            self.db(),
            purchase_order_id,
            target_user_id,
            actor_id,
            executor,
        )
        .await
    }
    async fn reassign_integration_handler(
        &self,
        item: &mut WorkItem,
        target_user_id: &str,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<()> {
        w29_reassign::reassign_handler(self.db(), item, target_user_id, executor).await
    }
    fn prepare_w29_close(
        &self,
        reason_code: &str,
        comment: Option<&str>,
        replacement_work_item_id: Option<&str>,
    ) -> WorkflowResult<W29CloseFact> {
        w29_close::prepare_w29_close(reason_code, comment, replacement_work_item_id)
    }
    async fn persist_w29_close(
        &self,
        item: &WorkItem,
        decision: &W29CloseFact,
        evidence_reference: &str,
        actor_id: &str,
        receipt_id: &str,
        closed_at: Instant,
        executor: &mut dyn Executor,
    ) -> WorkflowResult<()> {
        w29_close::persist_w29_close(
            self.db(),
            w29_close::W29CloseInput { item, decision, evidence_reference, actor_id, receipt_id, closed_at },
            executor,
        )
        .await
    }
}
