use std::collections::BTreeSet;

use application_core::AuditActor;
use erp_permissions::{approval_instance, internal};
use persistence_core::Executor;

use super::targets::{SourceEvidence, TargetFacts};
use super::{AuthorizationService, approvals, definitions, operations, rules};
use crate::entity::authorization::{AccessContext, AccessRule, AccessTarget, ResourceTargets};
use crate::entity::resource_access::ResourceKind;
use crate::{Permission, Result};

impl AuthorizationService {
    /// 业务读写前，按固定权限检查真实记录、候选归属、精确任务或无对象操作。写入、精确任务、复用组织范围的授权管理入口及无对象操作须使用业务用例的快照事务。
    ///
    /// 不支持的目标、资格不足、必需事实缺失或依赖变化均拒绝。成功只证明本次检查，不签发可供后续写入复用的凭证。
    pub async fn require(
        &self,
        actor: &AuditActor,
        permission: &Permission,
        target: AccessTarget,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        executor.next_read();
        rules::ensure_target(permission, &target)?;
        let operation = matches!(&target, AccessTarget::Operation);
        if (operation
            || matches!(&target, AccessTarget::Task { .. })
            || !rules::is_read(permission)
            || operations::source(permission).is_some())
            && !executor.boundary().is_some_and(|boundary| boundary.is_snapshot())
        {
            return Err(if operation && rules::is_read(permission) {
                crate::error::messages::authorization::operation_read_requires_snapshot()
            } else {
                crate::error::messages::authorization::write_requires_snapshot()
            });
        }

        if permission == &internal::WORK_ITEM_EXECUTION_QUALIFICATION {
            return self.require_work_item_qualification(actor, &target, executor).await;
        }

        if matches!(&target, AccessTarget::Candidate(_)) && definitions::entry(permission).is_some() {
            return self.require_definition(actor, permission, &target, executor).await;
        }

        if operation {
            let boundary = executor.boundary();
            let qualified = self.qualify(actor, permission, executor).await?;
            self.require_operation_scope(actor, permission, &qualified, executor).await?;
            if boundary.is_some_and(|boundary| !boundary.is_current(executor)) {
                return Err(crate::error::messages::authorization::boundary_is_some_and_is_current_invalid());
            }
            return Ok(());
        }

        self.require_target(actor, permission, target, executor).await
    }

    // 检查已有记录、候选归属或精确任务时，加载完整根对象、实际来源和本次用到的记录补权。
    // 异步取证结束后复核依赖、原执行阶段与期限；其他分支放行不能掩盖必需事实缺失。
    async fn require_target(
        &self,
        actor: &AuditActor,
        permission: &Permission,
        target: AccessTarget,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let (proof, qualified) = self
            .resolve_target(
                actor,
                permission,
                None,
                None,
                matches!(&target, AccessTarget::Task { .. }),
                executor,
            )
            .await?;

        let facts =
            TargetFacts::load(&self.facts, &proof.context, &proof.resolved.rules.root, target, executor)
                .await?;

        let sources = if approvals::supports(permission) {
            SourceEvidence::from_proofs(self.approval_sources(&proof, &qualified, &facts, executor).await?)
        } else if permission == &approval_instance::SUBMIT_DECISION {
            SourceEvidence::from_proofs(
                self.approval_decision_sources(&proof, &qualified, &facts, executor).await?,
            )
        } else {
            self.work_item_sources(&proof, &qualified, &facts, executor).await?
        };

        let grants = self.target_grants(&proof.context, &proof.resolved.rules.root, &facts, executor).await?;
        facts.require(&proof.context, &proof.resolved.rules.root, &grants, executor)?;

        self.validate_proof(&proof, executor).await?;
        facts.revalidate(&self.facts, &proof.context, executor).await?;
        for (context, source_facts) in &sources.facts {
            source_facts.revalidate(&self.facts, context, executor).await?;
        }
        for source in &sources.proofs {
            self.validate_proof(source, executor).await?;
        }

        facts.ensure_current_stage(executor)?;
        for (_, source_facts) in &sources.facts {
            source_facts.ensure_current()?;
        }
        for source in &sources.proofs {
            source.validity.ensure_current(executor)?;
        }
        proof.validity.ensure_current(executor)
    }

    /// 仅当规则允许记录读取补充时，按本次根目标和真实来源的资源及 ID 查询有效授权，不拉取账号的授权全集。
    pub(super) async fn target_grants(
        &self,
        context: &AccessContext,
        rule: &AccessRule,
        facts: &TargetFacts,
        executor: &mut dyn Executor,
    ) -> Result<BTreeSet<(ResourceKind, String)>> {
        let mut resources = BTreeSet::new();
        rule.grant_resources(&mut resources);
        if resources.is_empty() {
            facts.ensure_current()?;
            return Ok(BTreeSet::new());
        }
        let flattened = facts.flattened()?;

        let mut grants = BTreeSet::new();
        for resource in resources {
            let ids = flattened
                .iter()
                .filter(|object| object.resource == resource.code())
                .map(|object| object.id.as_str())
                .collect::<Vec<_>>();
            if ids.is_empty() {
                continue;
            }
            let targets = ResourceTargets::new(&ids)?;
            let authorized = self.facilities.grants(context, resource, &targets, executor).await?;
            grants.extend(authorized.into_iter().map(|id| (resource, id)));
        }
        Ok(grants)
    }
}
