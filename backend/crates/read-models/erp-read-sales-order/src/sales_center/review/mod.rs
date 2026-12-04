//! 销售变更单详情与审批绑定的跨域只读服务。

use std::sync::Arc;

use erp_identity::AuthorizationService;
mod approval_query;
mod dto;
mod list;
mod procurement;
mod projection;
mod query;
mod submitted_target;

pub use dto::*;
pub use query::SalesChangeListView;

/// 销售变更详情读取器；不负责审批命令或业务写入。
#[derive(Clone)]
pub struct SalesChangeReadService {
    db: mongodb::Database,
    rbac: Arc<AuthorizationService>,
    coverage: Arc<dyn erp_procurement::ports::coverage::ProcurementCoveragePort>,
}
impl SalesChangeReadService {
    /// 装配销售变更时，使用数据库句柄和共享授权服务构造只读查询服务。
    ///
    /// # 参数
    /// * `rbac` - 应用启动时完整装配的共享授权服务
    ///
    /// # 返回
    /// 返回可解析销售范围的服务；构造不执行查询。
    ///
    /// # 关键业务约束
    /// 变更单沿原销售单当前负责人和 `business_org_unit_id` 接入。
    pub fn new(
        db: mongodb::Database,
        rbac: Arc<AuthorizationService>,
        coverage: Arc<dyn erp_procurement::ports::coverage::ProcurementCoveragePort>,
    ) -> Self {
        Self { db, rbac, coverage }
    }
}
