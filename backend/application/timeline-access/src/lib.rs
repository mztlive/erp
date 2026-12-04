//! 为销售时间线接入应用的审批来源授权。
use std::sync::Arc;

use erp_approval_runtime::workflow::WorkflowAuth;
use erp_identity::AuthorizationService;
use erp_read_timeline::sales_timeline::SalesTimelineReadService;
use mongodb::Database;

/// 绑定当前应用的统一授权和审批来源端口。
pub fn sales_timeline_service(
    db: Database,
    authorization: Arc<AuthorizationService>,
) -> SalesTimelineReadService {
    let approval = WorkflowAuth::new(db.clone(), authorization.clone());
    SalesTimelineReadService::new(db, authorization, approval)
}
