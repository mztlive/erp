//! 在调用方的原执行器读取与当前集成异常或差异精确绑定的证据。
use erp_integration::Result;
use erp_integration::dto::{ControlledEvidenceKind, ControlledEvidenceRef};
use erp_integration::entity::integration_ops::{
    ErrorClass, EvidenceRecordRef, InboxMessageStatus, IntegrationErrorTask, ResolutionAction,
};
use erp_integration::ports::evidence::EvidenceSubject;
use erp_integration::repository::IntegrationOpsExt;
use erp_integration::repository::prelude::*;
use erp_integration::service::evidence::evidence_reference_grammar;
use erp_returns::entity::returns::{CustomerRefundStatus, SupplierRefundStatus};
use erp_returns::repository::ReturnsExt;
use erp_supply::entity::supplier_api::{
    SupplierApiConnection, SupplierApiConnectionId, SupplierHealthCheckRun,
};
use erp_supply::repository::{SupplierApiExt, SupplierFulfillmentExt};
use mongodb::Database;
use persistence_core::Executor;

pub async fn discover(
    db: &Database,
    subject: &EvidenceSubject,
    executor: &mut dyn Executor,
) -> Result<Vec<ControlledEvidenceRef>> {
    let mut evidence = Vec::new();
    if let Some(message_id) = subject.message_id.as_deref()
        && let Some(message) = db.inbox_messages().find_by_id(message_id, executor).await?
        && message.status == InboxMessageStatus::Processed
        && message.processed_at.is_some()
    {
        evidence.push(controlled_ref(
            ControlledEvidenceKind::ExternalCaseResult,
            "inbox_message",
            &message.base.id,
            "已处理入站结果",
        )?);
    }

    if subject.business_object_type.as_deref() == Some("reconciliation_difference")
        || !subject.fact_references.is_empty()
    {
        let records = db
            .reconciliation_difference_resolutions()
            .search_resolutions(
                &erp_core::ids::ReconciliationDifferenceId::new(subject.item_id.clone()),
                executor,
            )
            .await?;
        for record in records {
            if record.resolution_action == ResolutionAction::AddEvidence
                && record.evidence_reference.is_some()
            {
                evidence.push(controlled_ref(
                    ControlledEvidenceKind::DistinctReview,
                    "reconciliation_difference_resolution",
                    &record.id,
                    "差异独立复核记录",
                )?);
            }
        }
    }

    discover_connection_recovery(db, subject, executor, &mut evidence).await?;
    discover_compensation(db, subject, executor, &mut evidence).await?;
    Ok(evidence)
}

async fn discover_compensation(
    db: &Database,
    subject: &EvidenceSubject,
    executor: &mut dyn Executor,
    evidence: &mut Vec<ControlledEvidenceRef>,
) -> Result<()> {
    let Some(id) = subject.business_object_id.as_deref() else {
        return Ok(());
    };
    let kind = subject.business_object_type.as_deref().unwrap_or_default().to_ascii_lowercase();

    if (kind.is_empty() || kind == "customer_refund")
        && let Some(refund) = db.customer_refunds().find_by_id(id, executor).await?
        && refund.status == CustomerRefundStatus::Posted
    {
        push_compensation_refs(evidence, "customer_refund", &refund.base.id, "已过账客户退款")?;
        return Ok(());
    }

    if (kind.is_empty() || kind == "supplier_refund")
        && let Some(refund) = db.supplier_refunds().find_by_id(id, executor).await?
        && refund.status == SupplierRefundStatus::Posted
    {
        push_compensation_refs(evidence, "supplier_refund", &refund.base.id, "已过账供应商退款")?;
        return Ok(());
    }

    if (kind.is_empty() || kind == "supplier_refund_fact")
        && let Some(refund) = db.supplier_refund_facts().find_by_id(id, executor).await?
    {
        push_compensation_refs(evidence, "supplier_refund_fact", &refund.base.id, "供应商退款成功事实")?;
        return Ok(());
    }
    Ok(())
}

fn push_compensation_refs(
    refs: &mut Vec<ControlledEvidenceRef>,
    kind: &str,
    id: &str,
    label: &str,
) -> Result<()> {
    refs.push(controlled_ref(ControlledEvidenceKind::CompensationResult, kind, id, label)?);
    refs.push(controlled_ref(ControlledEvidenceKind::FinancialReconciliation, kind, id, label)?);
    Ok(())
}

// 由权威对象类型与记录 ID 构造客户端证据引用。
//
// `evidence_kind`：受控证据类型；`record_kind`：权威对象类型；`id`：记录身份 ID；`label`：展示标签。
//
// 返回 `type:id` 记录引用。
//
// 对象类型或 ID 不符合精确 grammar 时返回校验错误。
//
// 语法由 [`EvidenceRecordRef`] 独占；本函数只做 Service DTO 装配。
fn controlled_ref(
    evidence_kind: ControlledEvidenceKind,
    record_kind: &str,
    id: &str,
    label: &str,
) -> Result<ControlledEvidenceRef> {
    Ok(ControlledEvidenceRef {
        kind: evidence_kind,
        record_id: evidence_reference_grammar(EvidenceRecordRef::new(record_kind, id))?.to_string(),
        label: label.to_string(),
    })
}

async fn discover_connection_recovery(
    db: &Database,
    subject: &EvidenceSubject,
    executor: &mut dyn Executor,
    evidence: &mut Vec<ControlledEvidenceRef>,
) -> Result<()> {
    let Some((task, connection)) = connection_failure_context(db, subject, executor).await? else {
        return Ok(());
    };

    let runs = db
        .supplier_api()
        .recent_health_runs(&SupplierApiConnectionId::new(&connection.base.id), 50, executor)
        .await?;
    if let Some(run) = SupplierHealthCheckRun::latest_authentication(&runs)
        && run.verifies_authentication_after(&connection, task.base.created_at)
    {
        evidence.push(controlled_ref(
            ControlledEvidenceKind::BusinessObjectVerification,
            "supplier_api_health_check_run",
            &run.base.id,
            "当前配置鉴权检查通过",
        )?);
    }
    Ok(())
}

pub async fn connection_failure_context(
    db: &Database,
    subject: &EvidenceSubject,
    executor: &mut dyn Executor,
) -> Result<Option<(IntegrationErrorTask, SupplierApiConnection)>> {
    let Some(suffix) = subject.item_id.strip_prefix("w20-error-") else { return Ok(None) };
    if suffix.len() != 64 || !suffix.chars().all(|ch| ch.is_ascii_hexdigit()) || subject.message_id.is_some()
    {
        return Ok(None);
    }

    let Some(task) = db.integration_error_tasks().find_by_id(&subject.item_id, executor).await? else {
        return Ok(None);
    };
    if !accepts_connection_recovery(&task, subject) {
        return Ok(None);
    }

    let Some(id) = task.business_object_id.as_deref() else { return Ok(None) };
    let connection = db.supplier_api().connection(&SupplierApiConnectionId::new(id), executor).await?;
    Ok(connection.map(|connection| (task, connection)))
}

fn accepts_connection_recovery(task: &IntegrationErrorTask, subject: &EvidenceSubject) -> bool {
    task.error_class == ErrorClass::AuthSignature
        && task.message_id.is_none()
        && task.business_object_id.is_some()
        && task.business_object_id == subject.business_object_id
        && subject.business_object_type.is_none()
}

#[cfg(test)]
mod tests {
    use erp_core::ids::IntegrationErrorTaskId;
    use erp_supply::entity::supplier_api::{
        SupplierHealthCheckRunData, SupplierHealthCheckStatus, SupplierHealthCheckType,
    };

    use super::*;

    #[test]
    fn newer_failed_authentication_blocks_older_success() {
        let run = |id: &str, status| {
            let mut run = SupplierHealthCheckRun::new(
                id,
                SupplierHealthCheckRunData {
                    connection_id: SupplierApiConnectionId::new("conn-1"),
                    background_job_id: id.into(),
                    check_type: SupplierHealthCheckType::Authentication,
                    technical_config_version: 1,
                    capability_versions: vec![],
                    requested_by: "admin".into(),
                    idempotency_key_hash: "hash".into(),
                    request_fingerprint: "fingerprint".into(),
                },
            )
            .unwrap();
            run.status = status;
            run
        };

        let runs = vec![
            run("newer", SupplierHealthCheckStatus::Failed),
            run("older", SupplierHealthCheckStatus::Succeeded),
        ];

        assert_eq!(SupplierHealthCheckRun::latest_authentication(&runs).unwrap().base.id, "newer");
        assert_eq!(
            SupplierHealthCheckRun::latest_authentication(&runs).unwrap().status,
            SupplierHealthCheckStatus::Failed
        );
        assert!(SupplierHealthCheckRun::latest_authentication(&[]).is_none());
    }

    #[test]
    fn connection_recovery_only_handles_matching_authentication_error() {
        let mut task = IntegrationErrorTask::with_derived_owner_role(
            IntegrationErrorTaskId::new("error-1"),
            None,
            Some("connection-1".into()),
            ErrorClass::AuthSignature,
            "admin".into(),
            "org-1".into(),
        )
        .unwrap();
        let mut subject = EvidenceSubject::error(&task);
        assert!(accepts_connection_recovery(&task, &subject));

        subject.business_object_id = Some("connection-2".into());
        assert!(!accepts_connection_recovery(&task, &subject));

        subject = EvidenceSubject::error(&task);
        task.error_class = ErrorClass::MappingError;
        assert!(!accepts_connection_recovery(&task, &subject));
    }
}
