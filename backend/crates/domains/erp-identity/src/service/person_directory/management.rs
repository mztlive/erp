//! 显式维护查询资格。与角色和业务命令授权独立，支持自定义岗位和终止后再授予。

use application_core::AuditActor;
use erp_core::AccountKind;
use erp_core::common::time::Instant;
use erp_permissions::access_control;
use id_generator::next_id;
use persistence_core::{Executor, Transactional};
use serde::Deserialize;

use super::PersonDirectoryService;
use crate::entity::person_directory::{PersonDirectoryCategory, PersonQueryQualification, PersonQueryStatus};
use crate::repository::prelude::*;
use crate::{AccessControlExt, AccessTarget, AuthorizationService, Result};

/// 显式授予、终止或恢复账号的目录查询资格所需信息。
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualificationChange {
    /// 变更完成后的资格状态，例如有效或终止。
    pub status: PersonQueryStatus,
    /// 读取资格时取得的乐观锁版本；首次授予时留空。
    pub version: Option<u64>,
    /// 会写入资格记录及审计的维护原因，去除首尾空白后须为 1 到 500 字。
    pub reason: String,
}

impl PersonDirectoryService {
    /// 在同一事务中按目标账号及其有效组织检查管理权限，再读取或维护销售、采购查询资格。只读请求可返回 `None`；提交变更时按记录版本处理冲突。
    pub async fn qualification(
        &self,
        actor: AuditActor,
        category: PersonDirectoryCategory,
        account_id: String,
        change: Option<QualificationChange>,
    ) -> Result<Option<PersonQueryQualification>> {
        if category == PersonDirectoryCategory::Business {
            return Err(crate::error::messages::person_directory::staff_catalog_query_invalid());
        }
        let db = self.db.clone();
        let authorization = self.authorization.clone();
        db.client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    manage_target(&db, &authorization, &actor, category, &account_id, change, executor).await
                })
            })
            .await
    }
}

// 沿原事务检查目标记录权限及后台账号类型，读取当前资格并视请求写入新状态和审计。
async fn manage_target(
    db: &mongodb::Database,
    authorization: &AuthorizationService,
    actor: &AuditActor,
    category: PersonDirectoryCategory,
    account_id: &str,
    change: Option<QualificationChange>,
    executor: &mut dyn Executor,
) -> Result<Option<PersonQueryQualification>> {
    authorization
        .require(
            actor,
            &access_control::PERSON_DIRECTORY_CHANGE_QUALIFICATION,
            AccessTarget::record(account_id)?,
            executor,
        )
        .await?;

    let account = db
        .accounts()
        .find_by_id(account_id, executor)
        .await?
        .ok_or_else(crate::error::messages::person_directory::manage_target_not_found)?;
    if account.kind != AccountKind::Admin {
        return Err(crate::error::messages::person_directory::maintenance_query_invalid());
    }

    let current = db.person_query_qualifications().find_for_account(account_id, category, executor).await?;
    let Some(change) = change else {
        return Ok(current);
    };

    let exists = current.is_some();
    let mut updated = apply_change(current, account_id, category, &change, actor)?;
    if exists {
        db.person_query_qualifications().update(&mut updated, executor).await?;
    } else {
        db.person_query_qualifications().create(&updated, executor).await?;
    }
    record_change(db, actor, &updated, executor).await?;
    Ok(Some(updated))
}

// 按维护原因、记录版本和目标状态计算新资格。首次建立时须显式授予；已有终止资格可在匹配版本后恢复。
fn apply_change(
    current: Option<PersonQueryQualification>,
    account_id: &str,
    category: PersonDirectoryCategory,
    change: &QualificationChange,
    actor: &AuditActor,
) -> Result<PersonQueryQualification> {
    let reason = change.reason.trim();
    if reason.is_empty() || reason.chars().count() > 500 {
        return Err(crate::error::messages::person_directory::maintenance_reason_invalid());
    }

    let mut row = match current {
        Some(row) if Some(row.base.version) == change.version => row,
        Some(_) => return Err(crate::error::messages::person_directory::query_revision_changed()),
        None if change.version.is_none() && change.status == PersonQueryStatus::Active => {
            let mut row = PersonQueryQualification::grant(next_id(), account_id, category)?;
            row.grant_role_id = None;
            row
        },
        None => return Err(crate::error::messages::person_directory::query_not_found()),
    };

    row.status = change.status;
    row.terminated_at = (change.status == PersonQueryStatus::Terminated).then(Instant::now);
    row.managed_by = Some(actor.id().to_owned());
    row.management_reason = Some(reason.to_owned());
    Ok(row)
}

// 在资格写入的同一事务记录操作人、资格 ID、变更字段及维护原因，便于追溯显式维护。
async fn record_change(
    db: &mongodb::Database,
    actor: &AuditActor,
    row: &PersonQueryQualification,
    executor: &mut dyn Executor,
) -> Result<()> {
    use crate::entity::access_control::{AuditEvent, AuditEventData, AuditEventId, AuditEventResult};
    let event = AuditEvent::new(
        AuditEventId::new(next_id()),
        AuditEventData {
            actor_id: actor.id().to_owned(),
            actor_label: actor.account().to_owned(),
            actor_role: actor.kind().as_str().to_owned(),
            action_type: "person_query_qualification.change".into(),
            object_type: "person_query_qualification".into(),
            object_id: Some(row.base.id.clone()),
            object_label: None,
            request_id: None,
            trace_id: None,
            result: AuditEventResult::Success,
            changed_field_names: vec!["status".into()],
            safe_digest: row.management_reason.clone(),
            source_ip: None,
            device_context: None,
        },
    )?;
    db.audit_events().create(&event, executor).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // 验证首次授予可以无版本创建，已有资格的终止和恢复要求当前版本，陈旧请求产生冲突。
    #[test]
    fn explicit_grant_termination_and_restore_require_current_version() {
        let actor = AuditActor::new("admin".into(), "admin".into(), AccountKind::Admin);
        let mut request = QualificationChange {
            status: PersonQueryStatus::Active,
            version: None,
            reason: "岗位调整".into(),
        };
        let row =
            apply_change(None, "custom-role-user", PersonDirectoryCategory::Sales, &request, &actor).unwrap();
        assert_eq!(row.grant_role_id, None);

        request.status = PersonQueryStatus::Terminated;
        assert!(
            apply_change(
                Some(row.clone()),
                "custom-role-user",
                PersonDirectoryCategory::Sales,
                &request,
                &actor
            )
            .is_err()
        );

        request.version = Some(row.base.version);
        let terminated =
            apply_change(Some(row), "custom-role-user", PersonDirectoryCategory::Sales, &request, &actor)
                .unwrap();
        assert!(terminated.terminated_at.is_some());

        request.status = PersonQueryStatus::Active;
        let restored = apply_change(
            Some(terminated),
            "custom-role-user",
            PersonDirectoryCategory::Sales,
            &request,
            &actor,
        )
        .unwrap();
        assert_eq!(restored.status, PersonQueryStatus::Active);
        assert!(restored.terminated_at.is_none());

        request.reason.clear();
        assert!(
            apply_change(
                Some(restored),
                "custom-role-user",
                PersonDirectoryCategory::Sales,
                &request,
                &actor
            )
            .is_err()
        );
    }
}
