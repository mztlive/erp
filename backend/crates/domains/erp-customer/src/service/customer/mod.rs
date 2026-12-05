//! 域 D08 `customer` 服务编排。
//!
//! 事务边界只在 Service（conventions §6.1）：
//! - 创建客户（customer_account + 首条 OWNER 归属 + 审计）→ 跨集合，必须事务；
//! - 更新/删除客户 → 单集合 + 审计；
//! - 归属变更（结束旧归属 + 建立新归属）→ 跨行跨集合，必须事务。
//!
//! 跨域事实只走消费方 Port：
//! - D07 `party`：创建客户前校验主体存在、详情补充主体编号/当前法定名称；
//!
//! 账号事实与姓名直接使用 identity 的公开账号目录。
//!
//! 组合层持有根事务时必须调用显式 `executor` 的事务内接口，不得再开事务。

use std::sync::Arc;

use application_core::AuditActor;
use erp_audit::PreparedBusinessAudit;
use erp_audit::execution::persist_prepared;
use erp_core::field_update::FieldUpdate;
use erp_identity::AccountDirectoryService;
use erp_permissions::customer as customer_permissions;
use id_generator::next_id;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use crate::dto::customer::{CreateCustomerRequest, CustomerView, UpdateCustomerRequest};
use crate::entity::customer::{
    AssignmentRole, CustomerAccount, CustomerAccountData, CustomerAccountId, CustomerAccountStatus,
    CustomerAccountUpdate, CustomerAssignment, CustomerAssignmentData, CustomerAssignmentId,
};
use crate::error::{Error, Result};
use crate::ports::PartyExistencePort;
use crate::repository::CustomerExt;
use crate::repository::prelude::*;

pub mod access;
pub mod assignment;
pub mod profile;

pub use access::CustomerAccess;
pub use assignment::CustomerAssignmentService;

/// 客户服务。
///
/// 提供客户角色与归属的创建、查询与更新编排（§6.2：一个 party 最多一个
/// 有效客户角色）。
#[derive(Clone)]
pub struct CustomerService {
    db: Database,

    party: Arc<dyn PartyExistencePort>,
    accounts: AccountDirectoryService,
    access: CustomerAccess,
}

impl CustomerService {
    /// 装配客户账户服务的仓储、授权以及审计，并接入主体事实端口，供客户建档和资料查询使用。
    ///
    /// # 参数
    /// * `party` - 主体事实端口
    /// * `access` - 客户统一授权访问器
    ///
    /// 范围解析必须由 identity 完整授权，不得补公司范围。
    pub fn new(db: Database, party: Arc<dyn PartyExistencePort>, access: CustomerAccess) -> Self {
        Self { accounts: AccountDirectoryService::new(db.clone()), db, party, access }
    }

    /// 为往来主体建立客户账户，并以当前操作人作为首位负责人。客户账户、首条归属和审计一起提交，避免留下没有负责人的客户。
    ///
    /// 前置校验：主体必须存在、创建人账号必须存在且启用、该主体不得已有客户
    /// 角色（§6.2：一个 party 最多一个有效客户角色，唯一索引兜底）。同一事务
    /// 建立首条 `OWNER` 归属，负责销售固定为创建人。
    ///
    /// # 参数
    /// * `req` - 创建请求；`owner_user_id` 即使提交也会被忽略
    /// * `actor` - 已通过鉴权的审计操作人；其账号 ID 写入首条 OWNER 归属
    ///
    /// 返回新建客户角色的响应视图。
    ///
    /// # 错误
    /// * `NotFound` - 主体或创建人账号不存在
    /// * `BusinessLogicError` - 创建人账号不能登录
    /// * `ConflictError` - 客户编号重复或该主体已有客户角色（唯一索引透出）
    /// * `ValidationError` - 请求体校验失败
    ///
    /// 编号、窗口或归属字段非法时返回领域错误；范围校验、审计或事务写入失败时返回对应错误。
    pub async fn create_customer(
        &self,
        req: CreateCustomerRequest,
        actor: &AuditActor,
    ) -> Result<CustomerView> {
        req.validate()?;
        let (account, assignment) = prepare_new_customer(&req, actor.id())?;

        let service = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.create_stage(account, assignment, &actor, executor).await })
            })
            .await
    }

    // 在建档事务里核对主体、操作账号与拟生效归属，资格成立后才一起保存账户、首位负责人和审计。
    async fn create_stage(
        &self,
        account: CustomerAccount,
        assignment: CustomerAssignment,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<CustomerView> {
        self.access.require_candidate(actor, &account.base.id, executor).await?;

        self.accounts
            .account(actor.id(), executor)
            .await?
            .ok_or_else(|| Error::NotFound(crate::error::messages::customer::CREATE_STAGE_NOT_FOUND.into()))?
            .ensure_can_login()
            .map_err(|error| Error::BusinessLogicError(error.to_string()))?;
        if !self.party.party_exists(&account.party_id, executor).await? {
            return Err(Error::NotFound(crate::error::messages::customer::PARTY_NOT_FOUND.into()));
        }

        let audit = PreparedBusinessAudit::resource(
            actor.clone(),
            "customer.create",
            "customer",
            account.base.id.clone(),
        )?;
        self.persist_new_account(&account, &assignment, executor).await?;
        persist_prepared(&self.db, &audit, executor).await?;
        Ok(account.into())
    }

    /// 在上层用例的事务中写入客户账户及首位负责人，使账户和归属对后续读取同时可见。
    ///
    /// 组合层持有根事务时必须调用本方法，不得再开事务。
    ///
    /// # 参数
    /// * `account` - 已构造的客户角色
    /// * `assignment` - 已构造的首条 OWNER 归属
    ///
    /// 客户角色与首条 OWNER 归属都写入完成。
    ///
    /// 唯一索引冲突或底层写入失败时返回对应错误。
    pub async fn persist_new_account(
        &self,
        account: &CustomerAccount,
        assignment: &CustomerAssignment,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        self.db.customer_accounts().create(account, executor).await?;
        self.db.customer_assignments().create(assignment, executor).await?;
        Ok(())
    }

    /// 修改客户账户可编辑资料。用请求版本防止覆盖他人已提交的改动，并把审计与账户更新一并提交。
    ///
    /// # 参数
    /// * `id` - 客户角色 ID
    /// * `req` - 更新请求（含期望版本）
    ///
    /// 返回更新后客户角色的响应视图。
    ///
    /// # 错误
    /// * `NotFound` - 客户角色不存在
    /// * `ConflictError` - 期望版本与当前版本不一致
    ///
    /// 请求校验或状态迁移非法时返回校验或领域错误；范围校验、仓储更新或审计失败时返回对应错误。
    pub async fn update_customer(
        &self,
        id: &str,
        req: UpdateCustomerRequest,
        actor: &AuditActor,
    ) -> Result<CustomerView> {
        req.validate()?;
        let service = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { service.update_stage(&id, req, &actor, executor).await })
            })
            .await
    }

    // 在更新事务里先校验目标客户的维护资格，再按版本更新账户并写审计。
    async fn update_stage(
        &self,
        id: &str,
        req: UpdateCustomerRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<CustomerView> {
        self.access.require_with(actor.clone(), &customer_permissions::UPDATE, id, executor).await?;

        let mut account =
            self.db.customer_accounts().find_customer(id, executor).await?.ok_or_else(|| {
                Error::NotFound(crate::error::messages::customer::CUSTOMER_NOT_FOUND.into())
            })?;
        account.ensure_version(req.version).map_err(|error| Error::ConflictError(error.to_string()))?;

        account.update(
            CustomerAccountUpdate {
                default_payment_term_id: FieldUpdate::from_optional_text(req.default_payment_term_id),
                status: req.status,
            },
            actor.id(),
        )?;

        let audit =
            PreparedBusinessAudit::resource(actor.clone(), "customer.update", "customer", id.to_owned())?;
        self.db.customer_accounts().update(&mut account, executor).await?;
        persist_prepared(&self.db, &audit, executor).await?;
        Ok(account.into())
    }
}

// 把建档数据和真实操作人转换成客户账户与首条负责人归属。负责人从服务端操作身份取得。
fn prepare_new_customer(
    req: &CreateCustomerRequest,
    actor_id: &str,
) -> Result<(CustomerAccount, CustomerAssignment)> {
    let account = CustomerAccount::new(
        CustomerAccountId::new(next_id()),
        CustomerAccountData {
            party_id: req.party_id.clone(),
            customer_no: req.customer_no.clone(),
            default_payment_term_id: req.default_payment_term_id.clone(),
            status: req.status.unwrap_or(CustomerAccountStatus::Active),
        },
        actor_id,
    )?;
    let assignment = CustomerAssignment::new(
        CustomerAssignmentId::new(next_id()),
        CustomerAssignmentData {
            customer_id: CustomerAccountId::new(account.base.id.clone()),
            user_id: actor_id.to_string(),
            assignment_role: AssignmentRole::Owner,
            valid_from: req.valid_from,
            valid_to: req.valid_to,
            change_reason: req.change_reason.clone(),
        },
    )?;
    Ok((account, assignment))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_core::ids::PartyId;
    use erp_identity::testing::unavailable_authorization;
    use persistence_core::testing::SnapshotExecutor;
    use serde_json::json;

    use super::{CustomerService, prepare_new_customer};
    use crate::CustomerAccess;
    use crate::dto::customer::{CreateCustomerRequest, customer_status_blockers};
    use crate::entity::customer::{AssignmentRole, CustomerAccountStatus};
    use crate::error::Error;
    use crate::ports::FailClosedPartyExistencePort;

    #[tokio::test]
    async fn update_authorizes_before_customer_existence_and_version_reads() {
        let client =
            mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1").await.unwrap();
        let db = client.database("customer_update_authorization");
        let service = CustomerService::new(
            db.clone(),
            Arc::new(FailClosedPartyExistencePort),
            CustomerAccess::new(db, unavailable_authorization()),
        );
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);
        for version in [1, 999] {
            let request = serde_json::from_value(json!({"version": version})).unwrap();
            let error = service
                .update_stage("unread-customer", request, &actor, &mut SnapshotExecutor::default())
                .await
                .expect_err("授权失败不得探测客户存在性或版本");
            assert!(matches!(error, Error::Internal(message) if message == "测试授权设施不可用"));
        }
    }

    #[test]
    fn create_customer_ignores_submitted_owner_and_uses_actor() {
        let req: CreateCustomerRequest = serde_json::from_value(json!({
            "party_id": "party-1",
            "customer_no": "C-2026-001",
            "owner_user_id": "someone-else",
            "valid_from": "2026-01-01",
            "change_reason": "首次建档",
        }))
        .unwrap();
        let (account, assignment) = prepare_new_customer(&req, "actor-1").unwrap();
        assert_eq!(account.party_id, PartyId::new("party-1"));
        assert_eq!(assignment.user_id, "actor-1");
        assert_eq!(assignment.assignment_role, AssignmentRole::Owner);
        assert_eq!(assignment.customer_id.to_string(), account.base.id);
    }

    #[test]
    fn disabled_customer_blocks_new_business_actions() {
        assert!(customer_status_blockers(CustomerAccountStatus::Active).is_empty());
        let blockers = customer_status_blockers(CustomerAccountStatus::Disabled);
        assert_eq!(blockers.len(), 2);
        assert!(blockers.iter().all(|item| item.code == "CUSTOMER_DISABLED"));
    }
}
