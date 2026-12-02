//! 把演示岗位放进部门；业务数据范围由人员配置维护。已符合的关系不重复写入。

use std::collections::HashMap;
use std::future::Future;

use application_core::AuditActor;
use erp_core::common::time::Instant;
use erp_identity::entity::organization::{OrgMembership, OrgUnit, OrgUnitKind};
use erp_identity::entity::organization_change::{OrganizationChangeRequest, OrganizationOperation};
use erp_identity::{AccessControlExt, AccountCoreRepositoryExt};
use erp_workflow::ports::WorkflowAuthorizationPort;

use super::DemoMasterDataProcess;
use super::spec::{self, DepartmentSpec};
use crate::{Error, Result};

struct OrgSnap {
    version: u64,
    units: Vec<OrgUnit>,
    memberships: Vec<OrgMembership>,
}

impl<A: WorkflowAuthorizationPort> DemoMasterDataProcess<A> {
    // 按演示配置补齐部门并把岗位账号安排到对应部门。账号已在其他部门时迁入目标部门，发生调整才追加提示。
    // 显式返回 `Send` 的 Future，供外层演示数据流程组合；组织读取、规格校验或写入失败时返回错误。
    #[expect(
        clippy::manual_async_fn,
        reason = "显式 Send 返回边界用于验证嵌套异步调用，避免调用方的高阶生命周期推导失败"
    )]
    pub(super) fn ensure_departments(
        &self,
        actor: &AuditActor,
        user_ids: &HashMap<String, String>,
        notices: &mut Vec<String>,
    ) -> impl Future<Output = Result<()>> + Send {
        async move {
            let spec = spec::foundation_spec();
            let mut snap = self.org_snapshot(actor).await?;
            let root_id = self.ensure_root(actor, &mut snap).await?;

            let mut changed = false;
            for department in &spec.departments {
                let unit_id = self.ensure_department(actor, &mut snap, &root_id, department).await?;
                changed |=
                    self.seat_members(actor, &mut snap, &unit_id, department, user_ids, notices).await?;
            }

            if changed {
                notices.push("已按演示部门放置岗位账号".to_string());
            }
            Ok(())
        }
    }

    async fn org_snapshot(&self, actor: &AuditActor) -> Result<OrgSnap> {
        let view = self.ports.organization.state(actor).await?;
        Ok(OrgSnap { version: view.version, units: view.units, memberships: view.memberships })
    }

    async fn ensure_root(&self, actor: &AuditActor, snap: &mut OrgSnap) -> Result<String> {
        let name = spec::foundation_spec().root_department.clone();
        if let Some(unit) = find_unit(&snap.units, &name, None)? {
            return live_unit(unit);
        }

        self.apply_org(
            actor,
            snap,
            "demo-org-unit-hq",
            OrganizationOperation::CreateUnit { name, parent_id: None, kind: OrgUnitKind::Department },
        )
        .await?;
        let created =
            find_unit(&snap.units, &spec::foundation_spec().root_department, None)?.ok_or_else(|| {
                Error::Internal(crate::errors::messages::demo_master_data::CREATE_FAILED.to_string())
            })?;
        Ok(created.base.id.clone())
    }

    async fn ensure_department(
        &self,
        actor: &AuditActor,
        snap: &mut OrgSnap,
        root_id: &str,
        department: &DepartmentSpec,
    ) -> Result<String> {
        if let Some(unit) = find_unit(&snap.units, &department.name, Some(root_id))? {
            return live_unit(unit);
        }

        self.apply_org(
            actor,
            snap,
            &format!("demo-org-unit-{}", department.key),
            OrganizationOperation::CreateUnit {
                name: department.name.clone(),
                parent_id: Some(root_id.to_string()),
                kind: OrgUnitKind::Department,
            },
        )
        .await?;
        let created = find_unit(&snap.units, &department.name, Some(root_id))?.ok_or_else(|| {
            Error::Internal(crate::errors::formatting::demo_master_data!(create_failed, department.name))
        })?;
        Ok(created.base.id.clone())
    }

    async fn seat_members(
        &self,
        actor: &AuditActor,
        snap: &mut OrgSnap,
        unit_id: &str,
        department: &DepartmentSpec,
        user_ids: &HashMap<String, String>,
        notices: &mut Vec<String>,
    ) -> Result<bool> {
        let mut changed = false;
        for login in &department.accounts {
            let Some(user_id) = self.login_id(login, user_ids).await? else {
                notices.push(format!("没有账号 {login}，未放入{}", department.name));
                continue;
            };
            if active_membership(snap, &user_id)?.is_some_and(|row| row.org_unit_id == unit_id) {
                continue;
            }

            self.apply_org(
                actor,
                snap,
                &format!("demo-org-member-{login}"),
                OrganizationOperation::TransferMember { user_id, org_unit_id: unit_id.to_string() },
            )
            .await?;
            changed = true;
        }
        Ok(changed)
    }

    // 按当前组织快照版本提交正式调整并读取新快照，使后续部门或人员操作不沿用已经过期的组织版本。
    async fn apply_org(
        &self,
        actor: &AuditActor,
        snap: &mut OrgSnap,
        key: &str,
        operation: OrganizationOperation,
    ) -> Result<()> {
        let request = organization_request(key, snap.version, operation);
        let service = &self.ports.organization;
        service.preview(actor, request.clone()).await?;
        service.change(actor, request).await?;
        *snap = self.org_snapshot(actor).await?;
        Ok(())
    }

    async fn login_id(&self, login: &str, user_ids: &HashMap<String, String>) -> Result<Option<String>> {
        if let Some(id) = user_ids.get(login) {
            return Ok(Some(id.clone()));
        }
        let found = self.db.accounts().find_by_account(login, &mut persistence_core::NoTransaction).await?;
        Ok(found.map(|account| account.base.id))
    }
}

// 将组织版本纳入命令键，同一快照可安全重试，组织变化后的归属修复则不会回放历史调整。
fn organization_request(key: &str, version: u64, change: OrganizationOperation) -> OrganizationChangeRequest {
    OrganizationChangeRequest {
        expected_version: version,
        idempotency_key: format!("{key}-v{version}"),
        reason: "演示主数据岗位部门".to_string(),
        change,
    }
}

fn find_unit<'a>(units: &'a [OrgUnit], name: &str, parent_id: Option<&str>) -> Result<Option<&'a OrgUnit>> {
    let matches = units
        .iter()
        .filter(|unit| unit.name == name && unit.parent_id.as_deref() == parent_id)
        .collect::<Vec<_>>();
    if matches.len() > 1 {
        return Err(Error::ValidationError(crate::errors::formatting::demo_master_data!(
            find_unit_invalid,
            name = name
        )));
    }
    Ok(matches.first().copied())
}

fn live_unit(unit: &OrgUnit) -> Result<String> {
    if unit.enabled && unit.kind == OrgUnitKind::Department {
        Ok(unit.base.id.clone())
    } else {
        Err(Error::ValidationError(crate::errors::formatting::demo_master_data!(
            unit_enabled_kind_invalid,
            unit.name
        )))
    }
}

fn active_membership<'a>(snap: &'a OrgSnap, user_id: &str) -> Result<Option<&'a OrgMembership>> {
    let matches = snap
        .memberships
        .iter()
        .filter(|row| row.user_id == user_id && row.validity.contains(Instant::now()))
        .collect::<Vec<_>>();
    if matches.len() > 1 {
        return Err(Error::ValidationError(crate::errors::formatting::demo_master_data!(
            matches_len_invalid,
            user_id = user_id
        )));
    }
    Ok(matches.first().copied())
}

#[cfg(test)]
mod tests {
    use erp_identity::Error as IdentityError;
    use erp_identity::entity::organization_change::OrganizationState;

    use super::*;

    /// 创建可确定时间下执行真实归属迁移的部门状态。
    fn state() -> OrganizationState {
        let unit = |id: &str| {
            OrgUnit::new(id.into(), id.into(), None, OrgUnitKind::Department, "admin".into(), "初始化".into())
                .unwrap()
        };
        OrganizationState {
            version: 1,
            units: vec![unit("sales"), unit("other")],
            ..OrganizationState::default()
        }
    }

    // 验证同版本重试请求保持一致，而人工调动后的归属修复生成新命令身份并能恢复预期部门。
    #[test]
    fn member_repair_after_org_change_uses_new_receipt_identity() {
        let target =
            OrganizationOperation::TransferMember { user_id: "seller".into(), org_unit_id: "sales".into() };
        let original = organization_request("demo-org-member-seller", 1, target.clone());
        let retry = organization_request("demo-org-member-seller", 1, target.clone());
        assert_eq!(original, retry);
        original.validate().unwrap();
        let seated = state().changed(&original, "seat-1", "admin", Instant::from_unix_secs(10)).unwrap();

        let move_request = organization_request(
            "manual-transfer",
            seated.version,
            OrganizationOperation::TransferMember { user_id: "seller".into(), org_unit_id: "other".into() },
        );
        let moved = seated.changed(&move_request, "seat-2", "admin", Instant::from_unix_secs(20)).unwrap();
        assert_eq!(moved.own_org("seller", Instant::from_unix_secs(20)).unwrap(), Some("other"));

        let repair = organization_request("demo-org-member-seller", moved.version, target);
        assert_ne!(repair.idempotency_key, original.idempotency_key);
        let repaired = moved.changed(&repair, "seat-3", "admin", Instant::from_unix_secs(30)).unwrap();
        assert_eq!(repaired.own_org("seller", Instant::from_unix_secs(30)).unwrap(), Some("sales"));

        assert!(matches!(
            moved.changed(&original, "stale", "admin", Instant::from_unix_secs(30)),
            Err(IdentityError::ConflictError(_))
        ));
    }
}
