//! 销售全流程及任务办理动态；只读归集，不从展示事件反推业务状态。
use erp_identity::AuthorizationService;
mod access;
mod approval;
mod dto;
mod finance;
mod history;
mod invoice_access;
mod policy;
mod query;
mod repository;
mod sources;
mod task;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
pub use dto::{
    TaskTimeline, TimelineApproval, TimelineApprovalResult, TimelineCategory, TimelineEvent, TimelinePage,
    TimelineQuery, TimelineSalesSource,
};
use mongodb::Database;
use persistence_core::Executor;
pub use sources::TimelineDocument;

use crate::Result;

/// 时间线对每个关联对象的详情授权。
#[async_trait]
trait TimelineAccessPort: Send + Sync {
    /// 处理销售全流程动态时，重验精确单据的详情范围。
    ///
    /// # 参数
    /// `actor` 为认证账号，`document` 为通过正式外键发现的单据，`executor` 为原事务。
    ///
    /// # 返回
    /// 单据全部来源可读时返回 true。
    ///
    /// # 错误
    /// 授权配置及基础设施故障继续传播。
    async fn readable(
        &self,
        actor: &AuditActor,
        document: &TimelineDocument,
        executor: &mut dyn Executor,
    ) -> Result<bool>;
}

/// 统一时间线读取服务。
#[derive(Clone)]
pub struct SalesTimelineReadService {
    db: Database,
    rbac: Arc<AuthorizationService>,
    access: Arc<dyn TimelineAccessPort>,
}

impl SalesTimelineReadService {
    /// 装配销售全流程动态时，接入数据库与各领域授权入口，不缓存授权结论。
    ///
    /// # 参数
    /// `db`、`rbac` 和工作流来源授权由组合根提供。
    ///
    /// # 返回
    /// 返回只读服务。
    ///
    /// 构造不执行 I/O。
    pub fn new<A: erp_workflow::WorkflowAuthorizationPort>(
        db: Database,
        rbac: Arc<AuthorizationService>,
        approval: A,
    ) -> Self {
        let purchase = erp_procurement::service::purchase_order::access::PurchaseAccess::new(
            db.clone(),
            erp_procurement::PurchaseDataScope::shared(db.clone(), rbac.clone()),
        );
        let access = Arc::new(access::DocumentAccess {
            db: db.clone(),
            authorization: rbac.clone(),
            purchase,
            approval,
        });
        Self { db, rbac, access }
    }
}
