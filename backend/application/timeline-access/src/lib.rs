//! 为销售时间线接入应用的审批来源授权。
use std::sync::Arc;

use erp_app::wiring::workflow::workflow_auth;
use erp_identity::{AuthorizationService, SharedRbacService};
use erp_read_timeline::sales_timeline::SalesTimelineReadService;
use mongodb::Database;

/// 绑定当前应用的统一授权和审批来源端口。
pub fn sales_timeline_service(
    db: Database,
    rbac: SharedRbacService,
    authorization: Arc<AuthorizationService>,
) -> SalesTimelineReadService {
    let approval = workflow_auth(db.clone(), rbac, authorization.clone());
    SalesTimelineReadService::new(db, authorization, approval)
}
