//! 集成异常与差异详情：组合本域事实、正式责任与权威证据。
mod display;
mod error_detail;
mod error_task;
mod list;
pub use erp_integration::dto::diagnostics::{
    connection_job_failure_note, health_check_failure_note, integration_attempt_note,
    integration_error_next_step, skipped_item_note,
};
pub use error_detail::IntegrationErrorDetailView;
mod error_labels;
pub mod evidence;
mod object_labels;
mod reconciliation_difference;

use erp_integration::IntegrationAccess;
use mongodb::Database;

/// 读取集成详情、关联业务对象与权威证据。
#[derive(Clone)]
pub struct IntegrationCenterReadService {
    db: Database,
    access: IntegrationAccess,
}

impl IntegrationCenterReadService {
    /// 装配集成异常与对账差异时，绑定数据库和授权服务。
    ///
    /// # 参数
    /// * `db` - 集成集合所在数据库
    /// * `access` - 组合层注入的集成授权服务
    ///
    /// # 返回
    /// 返回未执行 I/O 的详情读取服务。
    ///
    /// # 关键业务约束
    /// HTTP 详情使用组合根装配的授权服务。
    pub fn new(db: Database, access: IntegrationAccess) -> Self {
        Self { db, access }
    }
}

#[cfg(test)]
mod testing {
    use erp_identity::testing::unbound_authorization;
    use mongodb::Client;

    use super::*;

    // 处理集成异常与对账差异时，创建不连接数据库的拒绝式服务；业务读取一旦执行便无法成功。
    pub(super) async fn service() -> IntegrationCenterReadService {
        let client = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .expect("合法测试地址");
        let db = client.database("integration_detail_authorization");
        IntegrationCenterReadService::new(db.clone(), IntegrationAccess::new(db, unbound_authorization()))
    }
}
