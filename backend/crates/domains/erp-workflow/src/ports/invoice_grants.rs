//! 开票记录读取授权所需的财务事实。
use async_trait::async_trait;
use mongodb::Database;
use persistence_core::Executor;

/// 工作流核验开票指派所用的申请版本、关联与审批事实。
pub struct InvoiceGrantRequest {
    pub version: u64,
    pub approved: bool,
    pub approval_version: u32,
    pub task_id: Option<String>,
    pub account_id: String,
    pub sales_order_id: String,
}

/// 财务读取复用本轮取证的数据库和执行器。
#[async_trait]
pub trait InvoiceGrantFinance: Send + Sync {
    async fn request(
        &self,
        db: &Database,
        id: &str,
        ex: &mut dyn Executor,
    ) -> erp_identity::Result<Option<InvoiceGrantRequest>>;
    async fn request_id_for_task(
        &self,
        db: &Database,
        task_id: &str,
        ex: &mut dyn Executor,
    ) -> erp_identity::Result<Option<String>>;
    /// 返回应收账户主键及其关联销售单主键。
    async fn account_sales_order(
        &self,
        db: &Database,
        account_id: &str,
        ex: &mut dyn Executor,
    ) -> erp_identity::Result<Option<(String, String)>>;
}
