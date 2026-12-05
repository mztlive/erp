use std::num::NonZeroU32;

use application_core::AuditActor;

use crate::{AuditActorLogs, AuditLog, AuditLogData, Result, prepare_business_log};

/// 已校验的普通业务审计事件，可在业务写事务内保存。
#[derive(Clone, Debug)]
pub struct PreparedBusinessAudit(AuditLog);

impl PreparedBusinessAudit {
    /// 为已鉴权的业务动作生成事件 ID，并冻结操作人名称和请求编号。
    pub fn resource(
        actor: AuditActor,
        action: &str,
        resource_type: &str,
        resource_id: String,
    ) -> Result<Self> {
        actor.resource_log(action, resource_type, resource_id).map(Self)
    }

    /// 为普通业务动作准备审计，说明只参与长度校验，摘要由审计目录生成。
    pub fn resource_with_message(
        actor: AuditActor,
        action: &str,
        resource_type: &str,
        resource_id: String,
        message: Option<String>,
    ) -> Result<Self> {
        actor.resource_log_with_message(action, resource_type, resource_id, message).map(Self)
    }

    /// 从原始日志重建普通业务事件，复验身份、动作和关联信息并保留事件 ID 与时间。
    /// 原有自由说明和类型化投影不进入普通事件。
    pub fn from_log(log: &AuditLog) -> Result<Self> {
        let mut plain = AuditLog::new(
            log.base.id.clone(),
            AuditLogData {
                actor_id: log.actor_id.clone(),
                actor_account: log.actor_account.clone(),
                actor_type: log.actor_type,
                action: log.action.clone(),
                resource_type: log.resource_type.clone(),
                resource_id: log.resource_id.clone(),
                success: log.success,
                message: log.message.clone(),
            },
        )?;
        plain.base = log.base.clone();
        let event = log.structured_event.as_ref();
        let actor_name = event.and_then(|event| event.actor_name_snapshot.clone());
        let request_id = event.and_then(|event| event.request_id.clone());
        let sequence = event.map_or(NonZeroU32::MIN, |event| event.event_sequence);
        let prepared = prepare_business_log(&plain)?
            .with_actor_name_snapshot(actor_name)?
            .with_request_id(request_id)?
            .with_event_sequence(sequence.get())?;
        Ok(Self(prepared))
    }

    /// 借用经过校验的业务日志，保留原始事件元数据。
    pub fn to_log(&self) -> &AuditLog {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use entity_core::BaseModel;
    use erp_core::AccountKind;

    use super::*;

    #[test]
    fn prepared_business_audit_preserves_safe_metadata_and_rejects_unsafe_correlation() {
        let actor = AuditActor::new("actor-original".into(), "sales-original".into(), AccountKind::Admin)
            .with_actor_name_snapshot(Some("发生时名称".into()))
            .unwrap()
            .with_request_id(Some("request-original".into()))
            .unwrap();
        let prepared = PreparedBusinessAudit::resource_with_message(
            actor,
            "product.update",
            "product",
            "product-1".into(),
            Some("free description".into()),
        )
        .unwrap();
        let mut log = prepared.to_log().clone().with_event_sequence(7).unwrap();
        log.base = BaseModel {
            id: "audit-original".into(),
            version: 7,
            created_at: 11,
            updated_at: 19,
            deleted_at: 23,
        };
        log.structured_event.as_mut().unwrap().occurred_at = log.base.created_at;
        assert!(!log.message.as_ref().unwrap().contains("free description"));
        assert_eq!(PreparedBusinessAudit::from_log(&log).unwrap().to_log(), &log);

        let mut unsafe_log = log.clone();
        unsafe_log.structured_event.as_mut().unwrap().actor_name_snapshot = Some("unsafe\nname".into());
        assert!(PreparedBusinessAudit::from_log(&unsafe_log).is_err());

        log.structured_event.as_mut().unwrap().request_id = Some("unsafe\nrequest".into());
        assert!(PreparedBusinessAudit::from_log(&log).is_err());
    }

    #[test]
    fn prepared_legacy_log_uses_first_sequence_and_discards_free_description() {
        let actor = AuditActor::new("actor".into(), "login".into(), AccountKind::Admin);
        let mut log = PreparedBusinessAudit::resource(actor, "party.update", "party", "party-1".into())
            .unwrap()
            .to_log()
            .clone();
        log.structured_event = None;
        log.message = Some("private description".into());

        let prepared = PreparedBusinessAudit::from_log(&log).unwrap();
        let event = prepared.to_log().structured_event.as_ref().unwrap();
        assert_eq!(event.event_sequence, NonZeroU32::MIN);
        assert_eq!(event.actor_name_snapshot, None);
        assert_eq!(event.request_id, None);
        assert!(!prepared.to_log().message.as_ref().unwrap().contains("private description"));
    }
}
