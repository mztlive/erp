//! 采购责任授权、规则维护审计事务与逐行解析预览。

use std::sync::Arc;

mod adapter;
mod authorization;
pub mod eligibility;
pub mod fulfillment;
mod preview;
mod resolver;
mod service;

use erp_identity::AuthorizationService;
use mongodb::Database;
pub use resolver::{AuthorizedResolutionLine, AuthorizedResolutionPlan, ResolutionInput};

/// 采购责任跨域用例根：持有共享授权服务并维护原策略版本提交栅栏。
pub struct ProcurementResponsibilityProcess {
    db: Database,
    rbac: Arc<AuthorizationService>,
}

impl ProcurementResponsibilityProcess {
    /// 注入当前数据库和共享授权服务，不创建独立策略快照。
    ///
    /// `rbac` 为共享授权服务。返回采购责任流程。
    pub fn new(db: Database, rbac: Arc<AuthorizationService>) -> Self {
        Self { db, rbac }
    }
}

mod pool;
