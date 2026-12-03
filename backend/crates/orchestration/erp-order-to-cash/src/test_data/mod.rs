//! 测试单据治理。隔离和恢复只改变可见性，单据链与审计批次在同一事务提交。

mod repository;

use std::sync::Arc;

use application_core::{AuditActor, CommandFingerprint};
use erp_audit::execution::{AuditedCommand, AuditedWrite, run_audited_event};
use erp_audit::{BusinessEventContent, BusinessEventContext, BusinessEventResult, registered_action};
use erp_core::common::time::Instant;
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::test_data;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use repository::{BatchRecord, Plan};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::errors::messages::test_data as messages;

const BATCH_LIMIT: usize = 20;
const RECORD_LIMIT: usize = 2_000;

#[derive(Clone)]
pub struct TestDataProcess {
    db: Database,
    authorization: Arc<AuthorizationService>,
}

#[derive(Debug, Deserialize)]
pub struct PreviewRequest {
    pub order_numbers: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct IsolateRequest {
    pub order_numbers: Vec<String>,
    pub preview_token: String,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct IsolationItem {
    pub kind: String,
    pub number: String,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocker: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct IsolationPreview {
    pub order_numbers: Vec<String>,
    pub items: Vec<IsolationItem>,
    pub preview_token: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct IsolationBatch {
    pub id: String,
    pub order_numbers: Vec<String>,
    pub items: Vec<IsolationItem>,
    pub reason: String,
    pub isolated_by: String,
    pub isolated_at: Instant,
    pub restored_by: Option<String>,
    pub restored_at: Option<Instant>,
}

#[derive(Debug, Serialize)]
pub struct IsolationHistory {
    pub items: Vec<IsolationBatch>,
    pub total: u64,
}

impl TestDataProcess {
    pub fn new(db: Database, authorization: Arc<AuthorizationService>) -> Self {
        Self { db, authorization }
    }

    pub async fn preview(&self, actor: AuditActor, request: PreviewRequest) -> Result<IsolationPreview> {
        let order_numbers = normalized_order_numbers(request.order_numbers)?;
        let process = self.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    process
                        .authorization
                        .require(&actor, &test_data::READ, AccessTarget::Operation, executor)
                        .await?;
                    let plan = Plan::read(&process.db, order_numbers, &repository::preview_nonce(), executor)
                        .await?;
                    process
                        .authorization
                        .require(&actor, &test_data::READ, AccessTarget::Operation, executor)
                        .await?;
                    Ok(plan.preview)
                })
            })
            .await
    }

    pub async fn history(&self, actor: AuditActor, page: u32) -> Result<IsolationHistory> {
        let process = self.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    process
                        .authorization
                        .require(&actor, &test_data::READ, AccessTarget::Operation, executor)
                        .await?;
                    let history = repository::list_batches(&process.db, page.max(1), executor).await?;
                    process
                        .authorization
                        .require(&actor, &test_data::READ, AccessTarget::Operation, executor)
                        .await?;
                    Ok(history)
                })
            })
            .await
    }

    pub async fn isolate(&self, actor: AuditActor, request: IsolateRequest) -> Result<IsolationBatch> {
        let reason = request.reason.trim().to_owned();
        if reason.is_empty() || reason.chars().count() > 200 {
            return Err(messages::invalid_reason());
        }
        let order_numbers = normalized_order_numbers(request.order_numbers)?;
        let (nonce, fingerprint) =
            request.preview_token.split_once(':').ok_or_else(messages::preview_changed)?;
        let nonce = repository::normalize_nonce(nonce).ok_or_else(messages::preview_changed)?;
        let fingerprint = CommandFingerprint::parse(fingerprint)?.as_str().to_owned();
        let preview_token = format!("{nonce}:{fingerprint}");
        let batch_id = format!("CS-{}", nonce.to_uppercase());
        let context = audit_context(&actor, "test_data.isolate", &batch_id)?;
        run_audited_event(
            &self.db,
            context,
            BatchCommand {
                process: self.clone(),
                actor,
                batch_id,
                operation: Operation::Isolate { nonce, order_numbers, preview_token, reason },
            },
        )
        .await
    }

    pub async fn restore(&self, actor: AuditActor, batch_id: String) -> Result<IsolationBatch> {
        if batch_id.strip_prefix("CS-").is_none_or(|suffix| repository::normalize_nonce(suffix).is_none()) {
            return Err(messages::batch_missing());
        }
        let context = audit_context(&actor, "test_data.restore", &batch_id)?;
        run_audited_event(
            &self.db,
            context,
            BatchCommand { process: self.clone(), actor, batch_id, operation: Operation::Restore },
        )
        .await
    }
}

fn audit_context(actor: &AuditActor, action: &str, batch_id: &str) -> Result<BusinessEventContext> {
    Ok(BusinessEventContext::new(actor.clone(), registered_action(action, "test_data_batch")?)?
        .with_target(Some(batch_id.to_owned()), Some(batch_id.to_owned()))?)
}

enum Operation {
    Isolate { nonce: String, order_numbers: Vec<String>, preview_token: String, reason: String },
    Restore,
}

struct BatchCommand {
    process: TestDataProcess,
    actor: AuditActor,
    batch_id: String,
    operation: Operation,
}

#[async_trait::async_trait]
impl AuditedCommand for BatchCommand {
    type Error = crate::Error;
    type Output = IsolationBatch;

    async fn execute(&self, executor: &mut dyn Executor) -> Result<AuditedWrite<Self::Output>> {
        self.process
            .authorization
            .require(&self.actor, &test_data::READ, AccessTarget::Operation, executor)
            .await?;
        self.process
            .authorization
            .require(&self.actor, &test_data::MANAGE, AccessTarget::Operation, executor)
            .await?;
        let db = &self.process.db;
        let actor = self.actor.actor_name_snapshot().unwrap_or_else(|| self.actor.account());
        let summary = match &self.operation {
            Operation::Isolate { nonce, order_numbers, preview_token, reason } => {
                if let Some(existing) = repository::find_batch(db, &self.batch_id, executor).await? {
                    if existing.token != *preview_token
                        || existing.actor_id != self.actor.id()
                        || existing.summary.order_numbers != *order_numbers
                        || existing.summary.reason != *reason
                        || existing.summary.restored_at.is_some()
                    {
                        return Err(messages::preview_changed());
                    }
                    return Ok(AuditedWrite::Replayed(existing.summary));
                }

                let plan = Plan::read(db, order_numbers.clone(), nonce, executor).await?;
                if plan.preview.preview_token.as_deref() != Some(preview_token) {
                    return Err(messages::preview_changed());
                }

                let summary = IsolationBatch {
                    id: self.batch_id.clone(),
                    order_numbers: order_numbers.clone(),
                    items: plan.preview.items,
                    reason: reason.clone(),
                    isolated_by: actor.into(),
                    isolated_at: Instant::now(),
                    restored_by: None,
                    restored_at: None,
                };
                repository::save_batch(
                    db,
                    &BatchRecord {
                        key: self.batch_id.clone(),
                        summary: summary.clone(),
                        targets: plan.targets,
                        token: preview_token.clone(),
                        actor_id: self.actor.id().into(),
                    },
                    executor,
                )
                .await?;
                summary
            },
            Operation::Restore => {
                let mut batch = repository::find_batch(db, &self.batch_id, executor)
                    .await?
                    .ok_or_else(messages::batch_missing)?;
                if batch.summary.restored_at.is_some() {
                    return Ok(AuditedWrite::Replayed(batch.summary));
                }
                repository::restore_batch(db, &mut batch, actor, executor).await?;
                batch.summary
            },
        };

        Ok(AuditedWrite::Fresh {
            content: BusinessEventContent {
                target_id: summary.id.clone(),
                target_number: Some(summary.id.clone()),
                result: BusinessEventResult::Succeeded,
                field_changes: Vec::new(),
                facts: Vec::new(),
            },
            result: summary,
        })
    }
}

fn normalized_order_numbers(numbers: Vec<String>) -> Result<Vec<String>> {
    if numbers.is_empty() || numbers.len() > BATCH_LIMIT {
        return Err(messages::invalid_order_numbers());
    }
    let mut numbers = numbers.into_iter().map(|number| number.trim().to_string()).collect::<Vec<_>>();
    if numbers.iter().any(|number| number.is_empty() || number.len() > 128) {
        return Err(messages::invalid_order_numbers());
    }
    numbers.sort_unstable();
    numbers.dedup();
    Ok(numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_exact_order_numbers_for_preview_and_retry() {
        assert_eq!(
            normalized_order_numbers(vec![" XS-2 ".into(), "XS-1".into(), "XS-2".into()]).unwrap(),
            ["XS-1", "XS-2"]
        );
        assert!(normalized_order_numbers(vec![" ".into()]).is_err());
        assert!(normalized_order_numbers(vec!["XS-1".into(); BATCH_LIMIT + 1]).is_err());
    }
}
