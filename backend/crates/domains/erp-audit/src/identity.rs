//! 流程与入口经 `erp-audit` 持久化身份审计。

use std::num::NonZeroU32;
use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use entity_core::BaseModel;
use erp_identity::{IdentityAuditPort, PreparedResourceAudit, SharedRbacService};
use mongodb::Database;
use persistence_core::Executor;

use crate::execution::persist_log;
use crate::{AuditActorLogs, AuditLog, AuditLogData, Error, Result, prepare_business_log};

/// 装配身份域的审计 Port，写入时复用调用方的事务执行器。
pub fn identity_audit(db: Database) -> Arc<dyn IdentityAuditPort> {
    Arc::new(MongoIdentityAudit { db })
}

/// 组装通过审计域记录身份变更的共享 RBAC 服务。
pub fn shared_rbac_service(db: Database) -> SharedRbacService {
    let audit = identity_audit(db.clone());
    erp_identity::shared_rbac_service(db, audit)
}

struct MongoIdentityAudit {
    db: Database,
}

#[async_trait]
impl IdentityAuditPort for MongoIdentityAudit {
    fn resource_log(
        &self,
        actor: AuditActor,
        action: &str,
        resource_type: &str,
        resource_id: String,
    ) -> erp_identity::Result<PreparedResourceAudit> {
        let log = actor.resource_log(action, resource_type, resource_id).map_err(map_audit_error)?;
        Ok(from_log(&log))
    }

    async fn persist(
        &self,
        audit: &PreparedResourceAudit,
        executor: &mut dyn Executor,
    ) -> erp_identity::Result<()> {
        let log = to_log(audit).map_err(map_audit_error)?;
        persist_log(&self.db, &log, executor).await.map_err(map_audit_error)?;
        Ok(())
    }
}

fn from_log(log: &AuditLog) -> PreparedResourceAudit {
    let event = log.structured_event.as_ref();
    PreparedResourceAudit::from_validated(
        &log.base,
        log.actor_id.clone(),
        log.actor_account.clone(),
        log.actor_type,
        log.action.clone(),
        log.resource_type.clone(),
        log.resource_id.clone(),
        log.success,
        log.message.clone(),
    )
    .with_actor_name_snapshot(event.and_then(|event| event.actor_name_snapshot.clone()))
    .with_request_id(event.and_then(|event| event.request_id.clone()))
    .with_event_sequence(event.map_or(NonZeroU32::MIN, |event| event.event_sequence))
}

fn to_log(audit: &PreparedResourceAudit) -> Result<AuditLog> {
    let context = audit.audit_context();
    let mut log = AuditLog::new(
        audit.id.clone(),
        AuditLogData {
            actor_id: context.actor_id,
            actor_account: context.actor_account,
            actor_type: context.actor_type,
            action: audit.action.clone(),
            resource_type: audit.resource_type.clone(),
            resource_id: audit.resource_id.clone(),
            success: audit.success,
            message: audit.message.clone(),
        },
    )?;
    log.base = BaseModel {
        id: audit.id.clone(),
        version: audit.version,
        created_at: audit.created_at,
        updated_at: audit.updated_at,
        deleted_at: audit.deleted_at,
    };
    prepare_business_log(&log)?
        .with_actor_name_snapshot(context.actor_name_snapshot)?
        .with_request_id(context.request_id)?
        .with_event_sequence(context.event_sequence.get())
}

fn map_audit_error(error: Error) -> erp_identity::Error {
    use erp_identity::Error as IdentityError;
    match error {
        Error::Internal(payload) => IdentityError::Internal(payload),
        Error::NotFound(payload) => IdentityError::NotFound(payload),
        Error::ValidationError(payload) => IdentityError::ValidationError(payload),
        Error::InvalidInput(payload) => IdentityError::InvalidInput(payload),
        Error::BusinessLogicError(payload) => IdentityError::BusinessLogicError(payload),
        Error::ConflictError(payload) => IdentityError::ConflictError(payload),
        Error::ReceiptDuplicate(payload) => IdentityError::ReceiptDuplicate(payload),
        Error::TransientTransaction(payload) => IdentityError::TransientTransaction(payload),
        Error::Forbidden(payload) => IdentityError::Forbidden(payload),
        Error::Unauthenticated(payload) => IdentityError::Unauthenticated(payload),
        Error::Logic(payload) => IdentityError::Logic(payload),
        Error::OutcomeUnknown(payload) => IdentityError::OutcomeUnknown(payload),
        Error::RepositoryError(payload) => IdentityError::RepositoryError(payload),
    }
}

#[cfg(test)]
mod tests {
    use erp_core::AccountKind;

    use super::*;

    #[test]
    fn prepared_audit_preserves_frozen_name_original_metadata_and_safe_business_fields() {
        let mut log = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin)
            .with_actor_name_snapshot(Some("周晓彤".into()))
            .unwrap()
            .with_request_id(Some("request-original".into()))
            .unwrap()
            .resource_log("admin.update", "admin", "object-1".into())
            .unwrap()
            .with_event_sequence(7)
            .unwrap();
        log.base = BaseModel {
            id: "audit-original".into(),
            version: 7,
            created_at: 11,
            updated_at: 19,
            deleted_at: 23,
        };
        log.structured_event.as_mut().unwrap().occurred_at = log.base.created_at;
        let log = prepare_business_log(&log).unwrap();
        let prepared = from_log(&log);
        assert_eq!(prepared.actor_name_snapshot.as_deref(), Some("周晓彤"));
        assert_eq!(prepared.request_id.as_deref(), Some("request-original"));
        assert_eq!(prepared.event_sequence.get(), 7);
        let renamed_actor = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin)
            .with_actor_name_snapshot(Some("新名称".into()))
            .unwrap()
            .with_request_id(Some("request-next".into()))
            .unwrap();
        assert_eq!(renamed_actor.actor_name_snapshot(), Some("新名称"));
        assert_eq!(renamed_actor.request_id(), Some("request-next"));
        let restored = to_log(&prepared).unwrap();
        assert_eq!(restored, log);
        assert!(restored.message.as_deref().unwrap().contains("周晓彤"));
        let mut invalid = prepared;
        invalid.actor_id = " ".into();
        invalid.action = " ".into();
        assert!(to_log(&invalid).unwrap_err().to_string().contains("操作人ID不能为空"));
    }

    #[test]
    fn prepared_audit_unknown_name_and_private_body_remain_outside_safe_event() {
        let log = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin)
            .resource_log("admin.update", "admin", "object-1".into())
            .unwrap();
        let mut prepared = from_log(&log);
        prepared.message = Some("password bank-account ciphertext private-request".into());
        let restored = to_log(&prepared).unwrap();
        let event = restored.structured_event.as_ref().unwrap();
        assert_eq!(event.actor_name_snapshot, None);
        assert_eq!(event.request_id, None);
        assert_eq!(event.event_sequence, NonZeroU32::MIN);
        assert_eq!(event.actor_account, "login");
        let serialized = serde_json::to_string(&restored).unwrap();
        assert!(!serialized.contains("password"));
        assert!(!serialized.contains("bank-account"));
        assert!(!serialized.contains("ciphertext"));
        assert!(!serialized.contains("private-request"));
        assert!(!serialized.contains("actor_name_snapshot"));
        assert!(!serialized.contains("request_id"));
        assert!(restored.message.as_deref().unwrap().contains("login"));
    }

    #[test]
    fn prepared_audit_rejects_invalid_request_id() {
        let log = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin)
            .resource_log("admin.update", "admin", "object-1".into())
            .unwrap();
        for request_id in ["unsafe\nrequest".into(), "x".repeat(129)] {
            let prepared = from_log(&log).with_request_id(Some(request_id));
            assert!(to_log(&prepared).unwrap_err().to_string().contains("请求编号"));
        }
    }

    #[test]
    fn prepared_audit_rejects_invalid_name_snapshot() {
        let log = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin)
            .resource_log("admin.update", "admin", "object-1".into())
            .unwrap();
        let prepared = from_log(&log).with_actor_name_snapshot(Some("unsafe\nname".into()));
        assert!(to_log(&prepared).is_err());
    }

    #[test]
    fn audit_error_mapping_preserves_typed_transaction_sources() {
        let duplicate =
            map_audit_error(Error::ReceiptDuplicate(persistence_core::Error::OptimisticLockingError));
        assert!(matches!(
            duplicate,
            erp_identity::Error::ReceiptDuplicate(persistence_core::Error::OptimisticLockingError)
        ));
        let transient =
            map_audit_error(Error::TransientTransaction(persistence_core::Error::OptimisticLockingError));
        assert!(matches!(
            transient,
            erp_identity::Error::TransientTransaction(persistence_core::Error::OptimisticLockingError)
        ));
        let unknown = map_audit_error(Error::OutcomeUnknown(persistence_core::Error::OptimisticLockingError));
        assert!(matches!(
            unknown,
            erp_identity::Error::OutcomeUnknown(persistence_core::Error::OptimisticLockingError)
        ));
        let repository =
            map_audit_error(Error::RepositoryError(persistence_core::Error::OptimisticLockingError));
        assert!(matches!(
            repository,
            erp_identity::Error::RepositoryError(persistence_core::Error::OptimisticLockingError)
        ));
        assert!(
            matches!(map_audit_error(Error::Forbidden("original".into())), erp_identity::Error::Forbidden(message) if message == "original")
        );
    }
}
