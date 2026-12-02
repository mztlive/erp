//! 身份领域供消费方与组合根使用的端口。

mod access {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use async_trait::async_trait;
    use erp_core::common::time::Instant;
    use mongodb::bson::{Bson, Document};
    use persistence_core::Executor;

    use super::{QueryFragment, RelationMapping};
    use crate::Result;
    use crate::entity::authorization::{
        AccessContext, AccessFact, ObjectFacts, QueryModel, RelationKey, ResourceTargets,
    };

    /// 业务字段与关系映射，只构造数据库条件，不执行查询外取数。所有组合规则由身份域编译器执行。
    pub trait AccessMapping: Send + Sync {
        /// 返回固定的资源、集合、行身份和输出粒度，供启动校验绑定及查询编译使用。此方法只读取静态描述。
        fn model(&self) -> &QueryModel;

        /// 在启动时列出全部固定来源及映射，供授权服务校验规则依赖。没有来源时返回空映射；声明内容与请求无关。
        fn relations(&self) -> BTreeMap<RelationKey, Arc<dyn AccessMapping>> {
            BTreeMap::new()
        }

        /// 提供授权过滤前需要的固定聚合阶段，例如 `$lookup` 或 `$set`。阶段必须保持根记录的成员和数量，且独立于请求和授权结果。
        fn stages(&self) -> Vec<Document> {
            Vec::new()
        }

        /// 按本次授权时点计算静态条件的失效时间，例如下一自然日的起点，用于限制查询凭证期限。无时间约束时返回 `None`。
        fn valid_until(&self, _context: &AccessContext) -> Option<Instant> {
            None
        }

        /// 返回产出标量资源 ID 的表达式，供记录授权和来源关联使用。无法表达资源身份时返回错误。
        fn key(&self, context: &AccessContext) -> Result<Bson>;

        /// 为根查询和来源关联提供记录存在性与软删除条件。无软删除的专用模型可返回空条件；无法确认记录集合时返回错误，业务状态筛选由业务查询负责。
        fn records(&self, context: &AccessContext) -> Result<QueryFragment>;

        /// 将单条业务事实转换为字段过滤或关联存在性条件。使用本次上下文，维度不受支持时返回错误；规则组合由授权编译器负责。
        fn predicate(&self, fact: &AccessFact, context: &AccessContext) -> Result<QueryFragment>;

        /// 返回已登记关系的完整来源 ID 表达式及相应映射，供授权编译器核验来源。须保留无权或缺失的引用；关系未知或引用不完整时返回错误。
        fn relation(&self, relation: &RelationKey, context: &AccessContext) -> Result<RelationMapping>;
    }

    /// 拥有领域提供当前对象事实；不得读取其他领域的集合。
    #[async_trait]
    pub trait AccessFactsPort: Send + Sync {
        /// 沿调用方的执行器按本次身份和授权时点读取指定根对象和真实来源，供对象授权使用。只返回实际读取的对象，让授权服务识别缺失目标；读取错误原样传播。
        async fn load(
            &self,
            context: &AccessContext,
            ids: &ResourceTargets,
            executor: &mut dyn Executor,
        ) -> Result<Vec<ObjectFacts>>;
    }
}
/// 身份命令把跨域资源审计交给消费方持久化的端口。
mod audit {
    use std::num::NonZeroU32;

    use application_core::{AuditActor, impl_audit_context};
    use async_trait::async_trait;
    use entity_core::BaseModel;
    use erp_core::AccountKind;
    use persistence_core::Executor;

    use crate::error::Result;

    /// 已校验并等待落库的成功资源审计。组合层将它转换为审计记录，在业务命令使用的同一执行器上写入。
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct PreparedResourceAudit {
        /// 审计记录的稳定标识，用于存储和追溯。
        pub id: String,
        /// 构造审计记录时保存的乐观锁版本。
        pub version: u64,
        /// 审计记录的创建时间戳。
        pub created_at: u64,
        /// 审计记录快照的最后更新时间戳。
        pub updated_at: u64,
        /// 持久化模型快照中的软删除标记。
        pub deleted_at: u64,
        /// 执行操作的账号 ID，用于关联审计主体。
        pub actor_id: String,
        /// 操作发生时的登录账号，用于检索和展示。
        pub actor_account: String,
        /// 操作发生时捕获的安全显示名；未取得名称时留空。
        pub actor_name_snapshot: Option<String>,
        /// 串联认证请求和审计记录的标识；无请求时留空。
        pub request_id: Option<String>,
        /// 同一业务命令产生多条审计时的顺序，从 1 开始。
        pub event_sequence: NonZeroU32,
        /// 操作人账号类型，用于区分后台、门户等身份。
        pub actor_type: AccountKind,
        /// 审计目录中标识本次业务操作的动作名。
        pub action: String,
        /// 被操作资源的业务类型，用于分类查询。
        pub resource_type: String,
        /// 被操作的资源 ID；无具体对象时留空。
        pub resource_id: Option<String>,
        /// 本次操作是否成功；身份用例通过此端口准备成功事件。
        pub success: bool,
        /// 补充本次操作上下文的可选业务说明。
        pub message: Option<String>,
    }

    impl_audit_context!(PreparedResourceAudit);

    impl PreparedResourceAudit {
        /// 从已校验的审计字段与持久化元数据生成身份侧快照，供业务事务落库。名称和请求标识默认留空，序号从 1 开始，调用方可补齐上下文。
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
            Self {
                id: base.id.clone(),
                version: base.version,
                created_at: base.created_at,
                updated_at: base.updated_at,
                deleted_at: base.deleted_at,
                actor_id,
                actor_account,
                actor_name_snapshot: None,
                request_id: None,
                event_sequence: NonZeroU32::MIN,
                actor_type,
                action,
                resource_type,
                resource_id,
                success,
                message,
            }
        }
    }

    /// 在业务事务前准备审计事实，并沿调用方执行器写入。
    #[async_trait]
    pub trait IdentityAuditPort: Send + Sync {
        /// 开启写事务前校验操作人与资源标识，并准备本次成功操作的审计快照。输入违反审计约束时提前返回错误。
        fn resource_log(
            &self,
            actor: AuditActor,
            action: &str,
            resource_type: &str,
            resource_id: String,
        ) -> Result<PreparedResourceAudit>;

        /// 将准备好的审计写入业务命令的执行器，使审计与业务变更共用事务。持久化失败交回调用方处理。
        async fn persist(&self, audit: &PreparedResourceAudit, executor: &mut dyn Executor) -> Result<()>;
    }
}
pub use access::{AccessFactsPort, AccessMapping};
/// 组织停用的外域未结业务检查由实际组合层提供。
mod organization {
    use async_trait::async_trait;
    use persistence_core::Executor;

    /// 只读取阻止组织停用的未结业务事实，不修改业务归属或任务。
    #[async_trait]
    pub trait OrganizationBusinessPort: Send + Sync {
        /// 停用组织前向所属业务域确认该组织是否仍有待交接事项。存在未结业务时返回 `true`；查询失败直接返回错误，让停用流程终止。
        async fn has_unsettled_business(
            &self,
            org_unit_id: &str,
            executor: &mut dyn Executor,
        ) -> crate::Result<bool>;
    }
}
pub use audit::{IdentityAuditPort, PreparedResourceAudit};
pub use organization::OrganizationBusinessPort;

/// 范围配置中的外部身份存在性由所属业务域提供，身份域不读取跨域集合。
mod scope_targets {
    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::Result;
    use crate::access_control::ScopeDimension;

    /// 结算主体及仓库目标的配置校验；只校验身份，不提供正向授权。
    #[async_trait]
    pub trait ScopeTargetPort: Send + Sync {
        /// 保存人员范围配置前，在原事务内向所属业务域批量确认结算主体或仓库 ID 存在。目标缺失、维度未接入或读取失败时拒绝配置。
        async fn validate_targets(
            &self,
            dimension: ScopeDimension,
            ids: &[String],
            executor: &mut dyn Executor,
        ) -> Result<()>;
    }
}
pub use scope_targets::ScopeTargetPort;

/// 授权发布所需的可信业务事实。
mod resource_grants {
    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::Result;
    use crate::entity::resource_access::event::GrantEvent;
    use crate::entity::resource_access::{GrantTarget, SourceUpdate};

    /// 由组合根注入的可信业务事实；identity 不直接读取业务集合。
    #[async_trait]
    pub trait ResourceGrantFacts: Send + Sync {
        /// 发布记录读取授权前，在原事务内确认每个目标都存在且可授权。缺失、删除、类型不符或读取失败时终止发布。
        async fn validate_targets(&self, targets: &[GrantTarget], executor: &mut dyn Executor) -> Result<()>;
        /// 沿调用方执行器核验事件的正式业务证据、实际接收人及事实版本，返回该自动来源的完整结果。
        /// 开票来源还须确认最终审批通过及申请、审批实例和执行任务的关联；证据不足、版本回退或关联冲突时返回错误。
        async fn compute_source(
            &self,
            event: &GrantEvent,
            executor: &mut dyn Executor,
        ) -> Result<SourceUpdate>;
    }
}
pub use resource_grants::ResourceGrantFacts;

mod query {
    use std::sync::Arc;

    use mongodb::bson::{Bson, Document};

    use super::AccessMapping;

    /// 单个事实条件。存在性关联不会在准备阶段过滤根记录。
    #[derive(Debug, Clone)]
    pub enum QueryFragment {
        Match(Document),
        Exists { collection: String, bindings: Document, pipeline: Vec<Document> },
    }

    /// 查询编译使用的来源关系描述，承载根记录引用的完整 ID 集合以及对应来源模型。
    pub struct RelationMapping {
        /// 产出所有来源 ID 的 MongoDB 数组表达式；缺失和 `null` 按空集合处理。
        pub expected_ids: Bson,
        /// 启动时为该关系登记的来源映射，供编译器生成来源有效性及访问范围条件。
        pub mapping: Arc<dyn AccessMapping>,
    }
}
pub use query::{QueryFragment, RelationMapping};
