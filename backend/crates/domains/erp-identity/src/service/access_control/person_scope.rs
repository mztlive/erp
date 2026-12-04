//! 原子保存所选操作的附加授权，审计与策略版本同事务提交。

use application_core::AuditActor;
use entity_core::BaseModel;
use persistence_core::Executor;

use super::AccessControlService;
use crate::access_control::ScopeDimension;
use crate::dto::person_scope::PersonScopeCommand;
use crate::entity::access_control::person_scope::PersonDataScope;
use crate::entity::access_control::scope_spec;
use crate::entity::organization::OrgTree;
use crate::entity::organization_change::OrganizationState;
use crate::repository::OrganizationRepository;
use crate::repository::access_control::person_scope::PersonDataScopeRepositoryExt;
use crate::{AccessControlExt, Permission, Result};

impl AccessControlService {
    /// 管理员保存人员范围时，完整替换所选业务动作的附加授权，不改变角色授予的操作权限。
    /// 范围、审计及策略版本原子提交；越权、版本过期、目标无效或人员缺少动作资格时拒绝整次保存。
    pub async fn save_person_scope(
        &self,
        user: &str,
        req: PersonScopeCommand,
        actor: &AuditActor,
    ) -> Result<()> {
        let event = self
            .build_audit_event(
                actor,
                "person_data_scope.replace",
                "person_data_scope",
                Some(user.into()),
                vec!["resource".into(), "actions".into(), "expression".into()],
            )
            .await?;

        let service = self.clone();
        let (user, actor) = (user.to_owned(), actor.clone());
        self.rbac
            .clone()
            .run_authorized_policy_transaction(req.expected_policy_version, move |executor| {
                Box::pin(async move {
                    service.authorize_person_scope(&actor, true, executor).await?;
                    let organizations = OrganizationRepository::new(&service.db).state(executor).await?;
                    let granted =
                        service.person_granted_actions(&user, Some(&req.resource), executor).await?;
                    ensure_granted_actions(&granted, &req.actions)?;
                    service.validate_person_scope_targets(req.targets(), &organizations, executor).await?;

                    service.replace_person_scope(&user, &req, executor).await?;
                    service.db.audit_events().create(&event, executor).await?;
                    Ok(())
                })
            })
            .await
    }

    /// 保存或审核配置前，沿原事务按输入顺序核对规范化命令引用的目标是否存在且适用于指定维度。
    /// 首次遇到明确部门目标才构建组织树；部门失效、维度不符、外域校验未装配或读取失败时拒绝。
    pub(super) async fn validate_person_scope_targets<'a>(
        &self,
        targets: impl IntoIterator<Item = (ScopeDimension, &'a [String])>,
        organizations: &OrganizationState,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let mut tree = None;
        for (dimension, ids) in targets {
            if dimension == ScopeDimension::InternalOrg {
                if tree.is_none() {
                    tree = Some(OrgTree::new(&organizations.units)?);
                }
                for id in ids {
                    if !tree.as_ref().expect("首次显式组织目标已加载组织树").is_active(id)? {
                        return Err(crate::error::messages::access_control::tree_as_ref_expect_invalid());
                    }
                }
            } else {
                let active = self.targets.active_ids(dimension, ids, executor).await?;
                if ids.iter().any(|id| !active.contains(id)) {
                    return Err(crate::error::messages::access_control::scope_target_missing());
                }
            }
        }
        Ok(())
    }

    // 范围校验通过后，按动作更新或新增；不触碰未选动作，也不软删除占用唯一键的行。
    async fn replace_person_scope(
        &self,
        user: &str,
        req: &PersonScopeCommand,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let mut existing =
            self.db.person_data_scopes().for_person(user, Some(&req.resource), None, executor).await?;

        ensure_scope_replacements(&existing, &req.actions, req.replace_legacy)?;
        for action in &req.actions {
            let expression = req.expression(action);
            if let Some(scope) = existing.iter_mut().find(|s| s.action == *action) {
                scope.expression = expression;
                self.db.person_data_scopes().update(scope, executor).await?;
            } else {
                let scope = PersonDataScope {
                    base: BaseModel::new(id_generator::next_id()),
                    user_id: user.into(),
                    resource: req.resource.clone(),
                    action: action.clone(),
                    expression,
                };
                self.db.person_data_scopes().create(&scope, executor).await?;
            }
        }
        Ok(())
    }
}

fn ensure_scope_replacements(
    existing: &[PersonDataScope],
    actions: &[String],
    confirmed: bool,
) -> Result<()> {
    if !confirmed
        && let Some(scope) =
            existing.iter().find(|row| row.requires_scope_replacement() && actions.contains(&row.action))
    {
        return Err(scope.scope_replacement_required());
    }
    Ok(())
}

// `granted` 只包含同一业务的公共动作，保留无业务资格与部分动作缺失的错误区别。
fn ensure_granted_actions(granted: &[Permission], actions: &[String]) -> Result<()> {
    if granted.is_empty() {
        return Err(crate::error::messages::access_control::permission_invalid());
    }
    if actions.iter().any(|action| {
        !granted.iter().any(|permission| {
            permission.action() == action && scope_spec::is_configurable(permission.resource(), action)
        })
    }) {
        return Err(crate::error::messages::access_control::ensure_granted_actions_selection_invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use erp_permissions::{customer, purchase_order};

    use super::*;
    use crate::Error;

    #[test]
    fn saves_require_confirmation_only_for_selected_old_complete_actions() {
        let row: PersonDataScope = serde_json::from_value(serde_json::json!({
            "id": "legacy", "version": 1, "created_at": 10, "updated_at": 10, "deleted_at": 0,
            "user_id": "alice", "resource": "sales_order", "action": "detail",
            "expression": {"additive": false, "history_read": false, "condition": null, "alternatives": [[]]},
        }))
        .unwrap();
        assert!(ensure_scope_replacements(std::slice::from_ref(&row), &["list".into()], false).is_ok());
        assert!(ensure_scope_replacements(std::slice::from_ref(&row), &["detail".into()], false).is_err());
        assert!(ensure_scope_replacements(&[row], &["detail".into()], true).is_ok());
    }

    #[test]
    fn save_checks_granted_configurable_actions() {
        let list = ["list".into()];
        let list_and_detail = ["list".into(), "detail".into()];
        assert!(ensure_granted_actions(&[customer::LIST, customer::DETAIL], &list_and_detail).is_ok());
        assert!(matches!(
            ensure_granted_actions(&[], &list),
            Err(Error::ValidationError(message)) if message == "此人没有该业务操作权限"
        ));
        for (granted, actions) in
            [(customer::LIST, list_and_detail.as_slice()), (purchase_order::LIST, list.as_slice())]
        {
            assert!(matches!(
                ensure_granted_actions(&[granted], actions),
                Err(Error::ValidationError(message)) if message == "请选择此人当前具备的操作"
            ));
        }
    }
}
