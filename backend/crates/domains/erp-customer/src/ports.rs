//! 审计持久化与外部主体事实的消费端口。

/// 客户命令跨域审计持久化的消费端口。
mod audit {
    use std::num::NonZeroU32;

    use application_core::{AuditActor, AuditContext, impl_audit_context};
    use async_trait::async_trait;
    use entity_core::BaseModel;
    use erp_core::AccountKind;
    use persistence_core::Executor;

    use crate::error::Result;

    /// `from_validated` 的参数对象（erp-customer-012）。
    ///
    /// 九个调用参数收敛为整体输入，避免调用方传参顺序易错且难以扩展。
    /// `base` 保持引用：调用方（组合层 adapter）在转换后仍需使用原实体。
    pub struct ValidatedAuditSnapshot<'a> {
        /// 已构造审计的持久化元数据。
        pub base: &'a BaseModel,
        /// 操作人 ID。
        pub actor_id: String,
        /// 操作人登录账号。
        pub actor_account: String,
        /// 操作人类型。
        pub actor_type: AccountKind,
        /// 业务动作名。
        pub action: String,
        /// 资源类型。
        pub resource_type: String,
        /// 资源 ID。
        pub resource_id: Option<String>,
        /// 成功标记。
        pub success: bool,
        /// 业务说明。
        pub message: Option<String>,
    }

    /// Prepared successful resource audit that customer can persist through a port.
    ///
    /// Customer never depends on `erp-audit` types. Composition-root adapters convert
    /// this fact into an `AuditLog` and write it on the same [`Executor`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PreparedCustomerAudit {
        /// Stable audit document id.
        pub id: String,
        /// Optimistic-lock version captured at construction.
        pub version: u64,
        /// Creation timestamp captured at construction.
        pub created_at: u64,
        /// Update timestamp captured at construction.
        pub updated_at: u64,
        /// Soft-delete marker captured at construction.
        pub deleted_at: u64,
        /// Actor account id.
        pub actor_id: String,
        /// Actor login account.
        pub actor_account: String,
        /// 事件发生时已捕获的安全操作人名称；未知保持缺失。
        pub actor_name_snapshot: Option<String>,
        /// 认证请求的安全关联标识；无请求时保持缺失。
        pub request_id: Option<String>,
        /// 同一业务命令内事件的正整数序号。
        pub event_sequence: NonZeroU32,
        /// Actor kind.
        pub actor_type: AccountKind,
        /// Business action name.
        pub action: String,
        /// Resource type.
        pub resource_type: String,
        /// Resource id.
        pub resource_id: Option<String>,
        /// Success flag; customer only prepares successful resource audits.
        pub success: bool,
        /// Optional business message.
        pub message: Option<String>,
    }

    impl_audit_context!(PreparedCustomerAudit);

    impl PreparedCustomerAudit {
        /// 从已校验的审计实体快照捕获客户侧字段。
        ///
        /// 参数对象 [`ValidatedAuditSnapshot`] 收敛九个调用参数（erp-customer-012），
        /// 避免调用方传参顺序易错且难以扩展；本函数为新代码的参数对象入口。
        ///
        /// # 参数
        /// * `snapshot` - 已校验的审计实体快照
        ///
        /// 返回稍后持久化的不透明审计事实。
        ///
        /// 失败条件：无；输入字段由调用方预先校验。
        pub fn from_snapshot(snapshot: ValidatedAuditSnapshot) -> Self {
            Self {
                id: snapshot.base.id.clone(),
                version: snapshot.base.version,
                created_at: snapshot.base.created_at,
                updated_at: snapshot.base.updated_at,
                deleted_at: snapshot.base.deleted_at,
                actor_id: snapshot.actor_id,
                actor_account: snapshot.actor_account,
                actor_name_snapshot: None,
                request_id: None,
                event_sequence: NonZeroU32::MIN,
                actor_type: snapshot.actor_type,
                action: snapshot.action,
                resource_type: snapshot.resource_type,
                resource_id: snapshot.resource_id,
                success: snapshot.success,
                message: snapshot.message,
            }
        }

        /// 从已校验的审计实体快照捕获客户侧字段。
        ///
        /// 组合层调用方可使用九参入口捕获完整事件字段；
        /// 新代码优先使用参数对象入口 [`PreparedCustomerAudit::from_snapshot`]。
        ///
        /// # 参数
        /// * `base` - 已构造审计的持久化元数据
        /// * `actor_id` - 操作人 ID
        /// * `actor_account` - 操作人登录账号
        /// * `actor_type` - 操作人类型
        /// * `action` - 业务动作名
        /// * `resource_type` - 资源类型
        /// * `resource_id` - 资源 ID
        /// * `success` - 成功标记
        /// * `message` - 业务说明
        ///
        /// 返回稍后持久化的不透明审计事实。
        ///
        /// 失败条件：无；输入字段由调用方预先校验。
        #[allow(clippy::too_many_arguments)]
        pub fn from_validated(
            base: &BaseModel,
            actor_id: String,
            actor_account: String,
            actor_type: AccountKind,
            action: String,
            resource_type: String,
            resource_id: Option<String>,
            success: bool,
            message: Option<String>,
        ) -> Self {
            Self::from_snapshot(ValidatedAuditSnapshot {
                base,
                actor_id,
                actor_account,
                actor_type,
                action,
                resource_type,
                resource_id,
                success,
                message,
            })
        }

        /// 由已认证操作人构造一条成功的资源审计。
        ///
        /// # 参数
        /// * `action` - 业务动作名
        /// * `resource_type` - 资源类型
        /// * `resource_id` - 资源业务 ID，空白视为缺失
        ///
        /// 返回已校验的成功资源审计预制事实。
        ///
        /// 资源 ID 为空时返回校验错误。
        pub fn resource(
            actor: AuditActor,
            action: &str,
            resource_type: &str,
            resource_id: String,
        ) -> Result<Self> {
            if resource_id.trim().is_empty() {
                return Err(crate::error::messages::ports::object_number_required());
            }

            let context = AuditContext::from(actor);
            let id = id_generator::next_id();
            let base = BaseModel::new(id);
            Ok(Self::from_snapshot(ValidatedAuditSnapshot {
                base: &base,
                actor_id: context.actor_id,
                actor_account: context.actor_account,
                actor_type: context.actor_type,
                action: action.to_string(),
                resource_type: resource_type.to_string(),
                resource_id: Some(resource_id),
                success: true,
                message: None,
            })
            .with_actor_name_snapshot(context.actor_name_snapshot)
            .with_request_id(context.request_id))
        }
    }

    /// Port customer uses to prepare and persist resource audits on a caller executor.
    #[async_trait]
    pub trait CustomerAuditPort: Send + Sync {
        /// 在事务开始前校验并准备一条成功的资源审计。
        ///
        /// # 参数
        /// * `action` - 业务动作名
        /// * `resource_type` - 资源类型
        /// * `resource_id` - 资源业务 ID
        ///
        /// 返回可在调用方执行器上持久化的审计事实。
        ///
        /// 资源 ID 为空或审计事实无法准备时返回对应错误。
        fn resource_log(
            &self,
            actor: AuditActor,
            action: &str,
            resource_type: &str,
            resource_id: String,
        ) -> Result<PreparedCustomerAudit>;

        /// 在调用方选择的执行器上持久化已准备的审计。
        ///
        /// # 参数
        /// * `audit` - 已准备的审计事实
        ///
        /// 审计写入完成。
        ///
        /// 审计持久化失败时返回对应错误。
        async fn persist(&self, audit: &PreparedCustomerAudit, executor: &mut dyn Executor) -> Result<()>;
    }

    /// Fail-closed audit port used when composition has not injected an adapter.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedAuditPort;

    #[async_trait]
    impl CustomerAuditPort for FailClosedAuditPort {
        fn resource_log(
            &self,
            actor: AuditActor,
            action: &str,
            resource_type: &str,
            resource_id: String,
        ) -> Result<PreparedCustomerAudit> {
            PreparedCustomerAudit::resource(actor, action, resource_type, resource_id)
        }

        async fn persist(&self, _audit: &PreparedCustomerAudit, _executor: &mut dyn Executor) -> Result<()> {
            Err(crate::error::messages::ports::persist_failed())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn actor() -> AuditActor {
            AuditActor::new("actor".into(), "login".into(), AccountKind::Admin)
        }

        #[test]
        fn resource_captures_known_name_and_leaves_unknown_name_missing() {
            let named = actor()
                .with_actor_name_snapshot(Some("周晓彤".into()))
                .unwrap()
                .with_request_id(Some("request-original".into()))
                .unwrap();
            let prepared =
                PreparedCustomerAudit::resource(named, "customer.update", "customer", "object-1".into())
                    .unwrap();
            assert_eq!(prepared.actor_name_snapshot.as_deref(), Some("周晓彤"));
            assert_eq!(prepared.request_id.as_deref(), Some("request-original"));
            assert_eq!(prepared.event_sequence, NonZeroU32::MIN);
            assert_eq!(prepared.actor_id, "actor");
            assert_eq!(prepared.resource_id.as_deref(), Some("object-1"));

            let unknown =
                PreparedCustomerAudit::resource(actor(), "customer.update", "customer", "object-1".into())
                    .unwrap();
            assert_eq!(unknown.actor_name_snapshot, None);
            assert_eq!(unknown.request_id, None);
            assert_eq!(unknown.event_sequence, NonZeroU32::MIN);

            assert!(
                PreparedCustomerAudit::resource(actor(), "customer.update", "customer", " ".into(),).is_err()
            );
        }
    }
}
/// 客户命令所需的主体身份事实消费端口。
mod party {
    use async_trait::async_trait;
    use erp_core::ids::PartyId;
    use persistence_core::Executor;

    use crate::error::Result;

    /// Minimal Party identity snapshot used to hydrate customer views.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PartyIdentityFact {
        /// Party stable id.
        pub party_id: String,
        /// Party business number.
        pub party_no: String,
        /// Current legal name when a current revision exists.
        pub legal_name: Option<String>,
        /// Current short name when a current revision exists.
        pub short_name: Option<String>,
    }

    /// Port customer uses to read Party existence and identity facts.
    #[async_trait]
    pub trait PartyFactPort: Send + Sync {
        /// 返回给定主体 ID 的身份事实。
        ///
        /// 缺失的主体省略；调用方把缺口当作静默降级。
        ///
        /// # 参数
        /// * `party_ids` - 待读取的主体 ID。
        /// * `executor` - 客户读取所用的原事务或读取阶段执行器。
        ///
        /// 返回能读到的身份事实；缺失主体不出现在结果中。
        ///
        /// 主体事实读取失败时返回对应错误。
        async fn identities_by_ids(
            &self,
            party_ids: &[PartyId],
            executor: &mut dyn Executor,
        ) -> Result<Vec<PartyIdentityFact>>;

        /// 返回当前法定名称、简称或统一社会信用代码匹配 `keyword` 的主体 ID。
        ///
        /// # 参数
        /// * `keyword` - 名称或统一社会信用代码关键词。
        /// * `executor` - 客户查询所用的原执行器。
        ///
        /// 返回命中的主体 ID；无命中时为空集合。
        ///
        /// 主体检索失败时返回对应错误。
        async fn matching_ids_by_name(
            &self,
            keyword: &str,
            executor: &mut dyn Executor,
        ) -> Result<Vec<String>>;
    }

    /// Fail-closed Party fact port used when composition has not injected an adapter.
    #[derive(Debug, Default, Clone, Copy)]
    pub struct FailClosedPartyFactPort;

    #[async_trait]
    impl PartyFactPort for FailClosedPartyFactPort {
        async fn identities_by_ids(
            &self,
            _party_ids: &[PartyId],
            _executor: &mut dyn Executor,
        ) -> Result<Vec<PartyIdentityFact>> {
            Err(crate::error::messages::ports::identities_by_ids_failed())
        }

        async fn matching_ids_by_name(
            &self,
            _keyword: &str,
            _executor: &mut dyn Executor,
        ) -> Result<Vec<String>> {
            Err(crate::error::messages::ports::identities_by_ids_failed())
        }
    }
}

pub use audit::{CustomerAuditPort, FailClosedAuditPort, PreparedCustomerAudit, ValidatedAuditSnapshot};
pub use party::{FailClosedPartyFactPort, PartyFactPort, PartyIdentityFact};
