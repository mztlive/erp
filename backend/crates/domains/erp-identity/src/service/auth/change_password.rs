//! 当前后台账号自助修改登录密码：验密与哈希在事务外，版本递增与审计写入在单一写事务内原子提交。

use std::sync::Arc;

use application_core::{AuditActor, ValidationIssues};
use erp_core::AccountKind as DomainAccountKind;
use persistence_core::{NoTransaction, Transactional};
use validator::Validate;

use super::{BackofficeAuthResult, BackofficeAuthService, invalid_session, password};
use crate::AccessControlExt;
use crate::dto::ChangePasswordRequest;
use crate::entity::account_core::AccountCore;
use crate::entity::auth::{LoginAccount, Secret};
use crate::error::{Error, Result};
use crate::ports::IdentityAuditPort;

impl BackofficeAuthService {
    /// 已认证的后台账号自助修改自己的密码。
    ///
    /// 事务外完成入参校验、原密码验证与 Argon2id 哈希；事务内重验当前账号状态及会话版本，
    /// 原子更新凭证并递增账号版本（使全部旧令牌失效），同时记录 `auth.change_password` 审计。
    pub async fn change_password(
        &self,
        identity: &BackofficeAuthResult,
        actor: AuditActor,
        request: &ChangePasswordRequest,
        audit: Arc<dyn IdentityAuditPort>,
    ) -> Result<BackofficeAuthResult> {
        validate_change_password_input(request)?;
        ensure_actor_matches_identity(identity, &actor)?;

        let current = self.db.accounts().find_by_id(identity.account_id(), &mut NoTransaction).await?;
        let current = ensure_account_matches_identity(current, identity)?;
        let secret = prepare_changed_secret(&current, identity, request).await?;
        #[cfg(feature = "test-support")]
        crate::integration_gate::pause_at(crate::integration_gate::IdentityTestPhase::PasswordSecretPrepared)
            .await?;

        let prepared_audit =
            audit.resource_log(actor, "auth.change_password", "auth", identity.account_id().to_string())?;

        let db = self.db.clone();
        let identity = identity.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let stored = db.accounts().find_by_id(identity.account_id(), executor).await?;
                    let mut account = ensure_account_matches_identity(stored, &identity)?;
                    account.secret = secret;
                    db.accounts().update(&mut account, executor).await?;
                    audit.persist(&prepared_audit, executor).await?;
                    Ok(BackofficeAuthResult::from(&account))
                })
            })
            .await
    }
}

/// 校验自助改密入参长度及新旧密码差异，避免与原密码相同的空转改密。
pub(super) fn validate_change_password_input(request: &ChangePasswordRequest) -> Result<()> {
    request.validate()?;
    if request.new_password == request.old_password {
        return Err(Error::InvalidInput(ValidationIssues::field(
            "new_password",
            crate::error::messages::auth::REQUEST_NEW_PASSWORD_OLD_PASSWORD_INVALID_FIELD,
        )));
    }
    Ok(())
}

/// 核对请求中携带的审计操作人与已认证身份快照完全一致。
pub(super) fn ensure_actor_matches_identity(
    identity: &BackofficeAuthResult,
    actor: &AuditActor,
) -> Result<()> {
    if identity.account_kind() != DomainAccountKind::Admin
        || actor.id() != identity.account_id()
        || actor.account() != identity.account()
        || actor.kind() != DomainAccountKind::Admin
    {
        return Err(invalid_session());
    }
    Ok(())
}

/// 核对持久化账号未被删除、仍为启用后台账号，且登录名、类型及版本与当前会话一致。
pub(super) fn ensure_account_matches_identity(
    account: Option<AccountCore>,
    identity: &BackofficeAuthResult,
) -> Result<AccountCore> {
    let Some(account) = account.filter(|stored| {
        !stored.base.is_deleted()
            && stored.is_active_backoffice()
            && identity.account_kind() == DomainAccountKind::Admin
            && stored.matches_session_identity(
                identity.account(),
                identity.account_kind(),
                identity.account_version(),
            )
    }) else {
        return Err(invalid_session());
    };
    Ok(account)
}

/// 事务外校验原密码并生成新密码的 Argon2id 凭证；原密码错误返回业务规则错误（HTTP 422）而非 401。
pub(super) async fn prepare_changed_secret(
    account: &AccountCore,
    identity: &BackofficeAuthResult,
    request: &ChangePasswordRequest,
) -> Result<Secret> {
    if !password::verify_password(Some(account.secret.clone()), request.old_password.clone()).await? {
        return Err(Error::BusinessLogicError(
            crate::error::messages::auth::PASSWORD_VERIFY_PASSWORD_ACCOUNT_BLOCKED.to_string(),
        ));
    }
    password::hash_secret(LoginAccount::new(identity.account())?, request.new_password.clone()).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use application_core::AuditActor;
    use async_trait::async_trait;
    use erp_core::AccountKind;
    use mongodb::Client;
    use persistence_core::Executor;

    use super::{
        ensure_account_matches_identity, ensure_actor_matches_identity, prepare_changed_secret,
        validate_change_password_input,
    };
    use crate::dto::ChangePasswordRequest;
    use crate::entity::account_core::{AccountCore, AccountCoreData, AccountStatus};
    use crate::entity::auth::{LoginAccount, Secret};
    use crate::error::Error;
    use crate::ports::{IdentityAuditPort, PreparedResourceAudit};
    use crate::service::auth::password::verify_password;
    use crate::service::auth::{BackofficeAuthResult, BackofficeAuthService};

    struct NoopIdentityAudit;

    #[async_trait]
    impl IdentityAuditPort for NoopIdentityAudit {
        fn resource_log(
            &self,
            _actor: AuditActor,
            _action: &str,
            _resource_type: &str,
            _resource_id: String,
        ) -> crate::Result<PreparedResourceAudit> {
            unreachable!("fail-closed prechecks should not prepare audit")
        }

        async fn persist(
            &self,
            _audit: &PreparedResourceAudit,
            _executor: &mut dyn Executor,
        ) -> crate::Result<()> {
            unreachable!("fail-closed prechecks should not persist audit")
        }
    }

    fn make_account(kind: AccountKind, status: AccountStatus, password: &str) -> AccountCore {
        AccountCore::new(
            "admin-1".to_string(),
            AccountCoreData {
                secret: Secret::new(LoginAccount::new("alice").unwrap(), password).unwrap(),
                name: "Alice".to_string(),
                kind,
                status,
            },
        )
        .unwrap()
    }

    #[tokio::test]
    async fn prepare_changed_secret_verifies_old_password_and_hashes_new_preserving_spaces() {
        let account = make_account(AccountKind::Admin, AccountStatus::Active, " old-pass ");
        let identity = BackofficeAuthResult::from(&account);
        let request =
            ChangePasswordRequest { old_password: " old-pass ".into(), new_password: " new-pass ".into() };

        validate_change_password_input(&request).unwrap();
        let next = prepare_changed_secret(&account, &identity, &request).await.unwrap();

        assert_eq!(next.account(), "alice");
        assert!(verify_password(Some(next.clone()), " new-pass ".into()).await.unwrap());
        assert!(!verify_password(Some(next.clone()), "new-pass".into()).await.unwrap());
        assert!(!verify_password(Some(next.clone()), " old-pass ".into()).await.unwrap());

        let debug = format!("{next:?}");
        assert!(!debug.contains("$argon2"));
        assert!(!debug.contains("new-pass"));
    }

    #[tokio::test]
    async fn wrong_old_password_returns_business_logic_error_not_unauthenticated() {
        let account = make_account(AccountKind::Admin, AccountStatus::Active, "password123");
        let identity = BackofficeAuthResult::from(&account);
        let request = ChangePasswordRequest {
            old_password: "wrong-password".into(),
            new_password: "next-password".into(),
        };

        let error = prepare_changed_secret(&account, &identity, &request).await.unwrap_err();
        assert!(matches!(
            error,
            Error::BusinessLogicError(ref message) if message == "原密码不正确，请核对后重新输入"
        ));
    }

    #[test]
    fn same_old_and_new_password_returns_field_validation_error() {
        let request =
            ChangePasswordRequest { old_password: "password123".into(), new_password: "password123".into() };
        let error = validate_change_password_input(&request).unwrap_err();
        match error {
            Error::InvalidInput(issues) => {
                assert_eq!(
                    issues.fields().get("new_password").map(String::as_str),
                    Some("新密码不能与原密码相同")
                );
            },
            other => panic!("expected InvalidInput, got {other:?}"),
        }
    }

    #[test]
    fn mismatched_actor_returns_unauthenticated() {
        let account = make_account(AccountKind::Admin, AccountStatus::Active, "password123");
        let identity = BackofficeAuthResult::from(&account);

        let valid_actor = AuditActor::new("admin-1".into(), "alice".into(), AccountKind::Admin);
        assert!(ensure_actor_matches_identity(&identity, &valid_actor).is_ok());

        for bad_actor in [
            AuditActor::new("admin-2".into(), "alice".into(), AccountKind::Admin),
            AuditActor::new("admin-1".into(), "bob".into(), AccountKind::Admin),
            AuditActor::new("admin-1".into(), "alice".into(), AccountKind::Supplier),
        ] {
            let error = ensure_actor_matches_identity(&identity, &bad_actor).unwrap_err();
            assert!(matches!(error, Error::Unauthenticated(_)));
        }
    }

    #[test]
    fn missing_inactive_deleted_or_drifted_account_returns_unauthenticated() {
        let active = make_account(AccountKind::Admin, AccountStatus::Active, "password123");
        let identity = BackofficeAuthResult::from(&active);
        assert!(ensure_account_matches_identity(Some(active.clone()), &identity).is_ok());

        assert!(matches!(ensure_account_matches_identity(None, &identity), Err(Error::Unauthenticated(_))));

        let suspended = make_account(AccountKind::Admin, AccountStatus::Suspended, "password123");
        assert!(matches!(
            ensure_account_matches_identity(Some(suspended), &identity),
            Err(Error::Unauthenticated(_))
        ));

        let archived = make_account(AccountKind::Admin, AccountStatus::Archived, "password123");
        assert!(matches!(
            ensure_account_matches_identity(Some(archived), &identity),
            Err(Error::Unauthenticated(_))
        ));

        let mut deleted = active.clone();
        deleted.base.deleted_at = 1;
        assert!(matches!(
            ensure_account_matches_identity(Some(deleted), &identity),
            Err(Error::Unauthenticated(_))
        ));

        let supplier = make_account(AccountKind::Supplier, AccountStatus::Active, "password123");
        assert!(matches!(
            ensure_account_matches_identity(Some(supplier), &identity),
            Err(Error::Unauthenticated(_))
        ));

        let mut renamed = active.clone();
        renamed.secret.change_account(LoginAccount::new("alice-renamed").unwrap());
        assert!(matches!(
            ensure_account_matches_identity(Some(renamed), &identity),
            Err(Error::Unauthenticated(_))
        ));

        let mut version_bumped = active;
        version_bumped.base.version += 1;
        assert!(matches!(
            ensure_account_matches_identity(Some(version_bumped), &identity),
            Err(Error::Unauthenticated(_))
        ));
    }

    #[tokio::test]
    async fn change_password_rejects_invalid_input_and_mismatched_actor_before_db() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1").await.unwrap().database("unit_test");
        let service = BackofficeAuthService::new(db);
        let account = make_account(AccountKind::Admin, AccountStatus::Active, "password123");
        let identity = BackofficeAuthResult::from(&account);
        let audit = Arc::new(NoopIdentityAudit);

        let same_req =
            ChangePasswordRequest { old_password: "password123".into(), new_password: "password123".into() };
        let err = service
            .change_password(
                &identity,
                AuditActor::new("admin-1".into(), "alice".into(), AccountKind::Admin),
                &same_req,
                audit.clone(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)));

        let valid_req =
            ChangePasswordRequest { old_password: "password123".into(), new_password: "password456".into() };
        let err = service
            .change_password(
                &identity,
                AuditActor::new("other".into(), "alice".into(), AccountKind::Admin),
                &valid_req,
                audit,
            )
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Unauthenticated(_)));
    }
}
