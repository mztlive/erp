//! 集成治理写入、正式责任与命令回执的跨域原子流程。
//!
//! 集成治理核心动作（W29 §7/§8.2，数据模型 §6.21、§7.7）：
//! - `inbox_message`：登记（消息层/业务事实层幂等由唯一索引保证，服务层不做
//!   「先查后插」重复性判断）、结果回写（processed / failed+错误任务）；
//! - `integration_error_task` 与 `reconciliation_difference` 的人工动作统一进入
//!   `task_decision` 强命令；非终结动作保持任务 `OPEN`，只有可验证终态允许完成；
//! - 无正式任务的差异只接受 decision-only 直接命令，不得隐式完成或关闭任务；
//! - 责任开始、退回、转交和关闭只由 W02 责任 API 承担。
//!
//! 单集合查询使用 `ReadExecutor`；根写入通过 `transaction::run_audited`
//! 复用唯一事务，把本域写入、正式 WorkItem 和审计日志原子提交。

use crate::wiring::CatalogWorkItems;
mod connection_evidence;
mod creation_writes;
mod error_task;
pub mod evidence_adapter;
mod inbox_message;
pub(crate) mod producer;
mod reconciliation_difference;
mod task_decision;
mod transaction;
pub mod w29_close;
pub mod w29_reassign;
mod work_item_factory;
use std::sync::Arc;

use erp_identity::AuthorizationService;
use erp_integration::IntegrationAccess;
use erp_integration::ports::evidence::IntegrationEvidenceAuthority;
use erp_integration::service::IntegrationOpsService;
use mongodb::Database;
/// 集成七类写入口；原事务和证据能力由组合根提供。
#[derive(Clone)]
pub struct IntegrationResolutionProcess {
    pub(super) work_items_factory: Arc<dyn Fn() -> Arc<dyn CatalogWorkItems> + Send + Sync>,
    pub(super) authorization: Arc<AuthorizationService>,
    pub(super) db: Database,
    pub(super) evidence: Arc<dyn IntegrationEvidenceAuthority>,
    pub(super) data_scope: IntegrationAccess,
}
impl IntegrationResolutionProcess {
    /// 绑定权威证据和范围，同时保留每次任务命令独立创建身份的工厂。
    pub fn scoped(
        db: Database,
        authorization: Arc<AuthorizationService>,
        work_items_factory: Arc<dyn Fn() -> Arc<dyn CatalogWorkItems> + Send + Sync>,
    ) -> Self {
        Self::new(
            db.clone(),
            Arc::new(evidence_adapter::MongoIntegrationEvidenceAuthority::new(db.clone())),
            IntegrationAccess::new(db, authorization.clone()),
            authorization,
            work_items_factory,
        )
    }

    /// 绑定同一权威证据实例与范围 Port；不在构造时执行授权或读取。
    ///
    /// - `evidence`：权威证据端口。
    /// - `data_scope`：集成数据范围端口。
    /// - `work_items_factory`：每次任务命令或重放独立创建身份的工作项工厂。
    ///
    /// 集成写入流程。
    pub fn new(
        db: Database,
        evidence: Arc<dyn IntegrationEvidenceAuthority>,
        data_scope: IntegrationAccess,
        authorization: Arc<AuthorizationService>,
        work_items_factory: Arc<dyn Fn() -> Arc<dyn CatalogWorkItems> + Send + Sync>,
    ) -> Self {
        Self { db, evidence, data_scope, authorization, work_items_factory }
    }
    fn domain(&self) -> IntegrationOpsService {
        IntegrationOpsService::new(self.db.clone(), self.data_scope.clone())
    }
}

#[cfg(test)]
pub(super) mod testing {
    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_identity::testing::unavailable_authorization;
    use mongodb::Client;

    use super::evidence_adapter::MongoIntegrationEvidenceAuthority;
    use super::*;
    use crate::{Error, Result};

    pub(super) async fn process() -> IntegrationResolutionProcess {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("integration_command_authorization");
        let authorization = unavailable_authorization();
        IntegrationResolutionProcess::new(
            db.clone(),
            Arc::new(MongoIntegrationEvidenceAuthority::new(db.clone())),
            IntegrationAccess::new(db, authorization.clone()),
            authorization,
            Arc::new(|| panic!("授权失败不得构造或改变正式工作项")),
        )
    }

    pub(super) fn actor() -> AuditActor {
        AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin)
    }

    pub(super) fn denied<T>(result: Result<T>) {
        assert!(matches!(result, Err(Error::Internal(message)) if message == "测试授权设施不可用"));
    }
}
