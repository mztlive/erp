//! 消费方拥有的端口：授权、对象读取、升级事实与工作项事实。
/// 审批授权所需真实业务源由组合根提供；工作流不反向依赖业务领域。
mod approval_subject_facts {
    use async_trait::async_trait;
    use erp_identity::Result;
    use erp_identity::entity::authorization::{AccessContext, RelatedObjects};
    use persistence_core::Executor;

    /// 按冻结单据类型和业务主键读取真实授权源及完整强外键。
    #[async_trait]
    pub trait ApprovalSubjectFactsPort: Send + Sync {
        /// 读取审批管理要求的完整来源。
        /// expected_ids 为业务强外键，不得从成功读取的对象集合反推；objects 保留实际资源和版本。
        ///
        /// 类型未接入、源身份不完整或持久化失败时返回错误，不使用展示根或结算主体替代。
        ///
        /// context 为同次授权身份；document_type/business_id 来自不可变审批快照；executor 沿用原事务。
        async fn load(
            &self,
            context: &AccessContext,
            document_type: &str,
            business_id: &str,
            executor: &mut dyn Executor,
        ) -> Result<RelatedObjects>;
    }
}
pub mod approver_directory;
pub use approval_subject_facts::ApprovalSubjectFactsPort;
pub use approver_directory::{
    ApproverDirectory, ApproverResolutionContext, DynamicResolutionOutcome, ResolvedApprover,
};

mod audit;
mod authorization;
/// 绑定升级需要的当前订单事实；普通对象读权由各来源领域证明。
mod binding_facts {
    use super::OrderTaskSource;

    /// 已确认存在的审批主体及其订单绑定事实；非订单类型不填写订单维度。
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct ApprovalBindingFacts {
        pub order_source: Option<OrderTaskSource>,
        pub owner_user_id: String,
        pub business_org_unit_id: Option<String>,
    }
}
/// 工作项查询阶段批量加载往来方名称与稳定 ID 的只读端口。
mod counterparties {
    use std::collections::HashMap;

    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::entity::work_item::{WorkItemLink, WorkItemType};
    use crate::error::Result;

    /// 已授权工作项的往来方解析键。
    #[derive(Debug, Clone)]
    pub struct WorkItemCounterpartyLookup {
        pub work_item_id: String,
        pub work_item_type: WorkItemType,
        pub business_object_type: String,
        pub business_object_id: String,
        pub subject_version: String,
        pub links: Vec<WorkItemLink>,
    }

    /// 已解析的任务往来方事实；仅用于任务队列与统计内的搜索和筛选。
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct WorkItemCounterpartyFact {
        pub counterparty_ids: Vec<String>,
        pub counterparty_label: Option<String>,
    }

    /// 批量解析已授权工作项的往来方名称和稳定 ID。
    #[async_trait]
    pub trait WorkItemCounterpartyPort: Send + Sync {
        async fn load_counterparties(
            &self,
            items: &[WorkItemCounterpartyLookup],
            executor: &mut dyn Executor,
        ) -> Result<HashMap<String, WorkItemCounterpartyFact>>;
    }
}
/// 财务任务生产时的原子责任分配合同，沿用调用方事务及当前轮次。
mod finance_responsibility {
    use async_trait::async_trait;
    use persistence_core::Executor;

    use crate::entity::work_item::{FinanceResponsibilityOperation, WorkItemType};
    use crate::service::work_item::{ResolvedFinanceResponsibility, WorkItemService};
    use crate::{Result, WorkflowAuthorizationPort};

    /// 执行业务任务的真实负责人资格核验与责任池推进。
    #[async_trait]
    pub trait FinanceResponsibilityPort: Send + Sync {
        /// 在调用方事务内匹配财务负责人并推进一次轮次。
        /// 返回已经冻结的负责人及责任键。
        ///
        /// 零或多条规则、资格失效、版本冲突或持久化失败时返回原错误。
        ///
        /// `operation`、`counterparty` 与 `executor` 为原操作、往来方和执行器。
        async fn resolve_finance_responsibility(
            &self,
            operation: FinanceResponsibilityOperation,
            counterparty: &str,
            executor: &mut dyn Executor,
        ) -> Result<ResolvedFinanceResponsibility>;

        /// 按退货任务类型核验财务负责人及退货处理权限。
        /// 返回已核验退货资格的负责人和责任键。
        ///
        /// 责任解析或退货处理权限失败时返回原错误。
        ///
        /// `kind`、`counterparty` 与 `executor` 为原任务类型、往来方及执行器。
        async fn resolve_return_finance_responsibility(
            &self,
            kind: WorkItemType,
            counterparty: &str,
            executor: &mut dyn Executor,
        ) -> Result<ResolvedFinanceResponsibility>;
    }

    #[async_trait]
    impl<A: WorkflowAuthorizationPort> FinanceResponsibilityPort for WorkItemService<A> {
        async fn resolve_finance_responsibility(
            &self,
            operation: FinanceResponsibilityOperation,
            counterparty: &str,
            executor: &mut dyn Executor,
        ) -> Result<ResolvedFinanceResponsibility> {
            WorkItemService::resolve_finance_responsibility(self, operation, counterparty, executor).await
        }

        async fn resolve_return_finance_responsibility(
            &self,
            kind: WorkItemType,
            counterparty: &str,
            executor: &mut dyn Executor,
        ) -> Result<ResolvedFinanceResponsibility> {
            WorkItemService::resolve_return_finance_responsibility(self, kind, counterparty, executor).await
        }
    }
}
pub use finance_responsibility::FinanceResponsibilityPort;
mod object_facts;
mod upgrade_subject;

#[cfg(test)]
pub use audit::WorkflowAuditFact;
pub use audit::{
    FailClosedAuditPort, PreparedWorkflowAudit, WorkflowAuditAttemptResult, WorkflowAuditOperation,
    WorkflowAuditPort,
};
#[cfg(test)]
pub(crate) use authorization::FailClosedWorkflowAuthorizationPort;
pub use authorization::{TaskReadAction, WorkflowAuthorizationPort};
pub use binding_facts::ApprovalBindingFacts;
pub use counterparties::{WorkItemCounterpartyFact, WorkItemCounterpartyLookup, WorkItemCounterpartyPort};
pub use object_facts::{
    FailClosedObjectFactPort, ObjectFact, ObjectFactKey, ObjectFactMap, ObjectFactPort, ObjectKind,
    OrderTaskSource, SubjectBrief, W29CloseFact,
};
pub use upgrade_subject::{ApprovalUpgradeSubjectFacts, FailClosedUpgradeSubjectPort, UpgradeSubjectPort};

pub mod work_item_authorization;
