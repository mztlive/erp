//! 销售单附加费用列表。在同一事务校验成本读取资格和销售单详情范围，读取费用后复验原凭证。

use std::sync::Arc;

use application_core::AuditActor;
use erp_finance::dto::extra_cost::{SalesExtraCostListView, SalesExtraCostView};
use erp_finance::service::cost::order_costs;
use erp_identity::AuthorizationService;
use erp_permissions::internal;
use erp_procurement::service::purchase_order::expense_lines::purchase_expense_facts;
mod purchase_expenses;
use erp_sales::repository::sales_order::scope::SalesReadScope;
use erp_sales::repository::{SalesOrderExt, SalesOrderRepositoryScopeExt};
use mongodb::Database;
use persistence_core::{Executor, Transactional};
pub use purchase_expenses::extra_cost_category;
use purchase_expenses::purchase_expense_views;

use crate::Result;
use crate::errors::extra_cost::sales_fee_order_not_visible;

/// 销售单附加费用读取服务。
#[derive(Clone)]
pub struct SalesExtraCostReadModel {
    db: Database,
    rbac: Arc<AuthorizationService>,
}

impl SalesExtraCostReadModel {
    /// 装配销售附加费用时，绑定数据库与当前授权服务。
    ///
    /// # 参数
    /// * `rbac` - 当前 RBAC 服务
    ///
    /// # 返回
    /// 返回读取服务，构造不执行 I/O。
    pub fn new(db: Database, rbac: Arc<AuthorizationService>) -> Self {
        Self { db, rbac }
    }

    /// 读取销售附加费用时，列出销售单上的附加费用。
    ///
    /// # 参数
    /// * `sales_order_id` - 销售单
    /// * `actor` - 当前身份；本用例验证成本列表资格和销售详情授权。
    ///
    /// # 返回
    /// 返回按发生时间排序的附加费用及待发生、已发生合计。
    ///
    /// # 错误
    /// 成本资格缺失时拒绝；销售单不存在或不可见时返回 `NotFound`；读取或交付失败原样返回。
    pub async fn list(&self, sales_order_id: &str, actor: &AuditActor) -> Result<SalesExtraCostListView> {
        let this = self.clone();
        let actor = actor.clone();
        let sales_order_id = sales_order_id.to_owned();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.read(&sales_order_id, &actor, executor).await })
            })
            .await
    }

    // 读取销售附加费用时，以本次快照完成固定入口授权、费用读取和最终结果交付检查。
    async fn read(
        &self,
        sales_order_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<SalesExtraCostListView> {
        let access =
            Arc::new(self.rbac.query(actor, &internal::SALES_ORDER_EXTRA_COST_READ, executor).await?);
        let scope = SalesReadScope::from_compiled(access.clone(), self.rbac.clone());
        self.db
            .sales_orders()
            .find_authorized(sales_order_id, &scope, executor)
            .await?
            .ok_or_else(sales_fee_order_not_visible)?;

        let (entries, allocations) = order_costs(&self.db, sales_order_id, executor).await?;
        let mut items = SalesExtraCostView::registrations(&entries, &allocations);
        let facts = purchase_expense_facts(&self.db, &[sales_order_id.to_string()], executor).await?;
        items.extend(purchase_expense_views(&facts));

        self.rbac.validate(&access, executor).await?;
        Ok(SalesExtraCostListView::from_items(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 验证销售附加费用：缺少固定授权绑定必须在任何销售或费用数据库读取之前停止。
    #[tokio::test]
    async fn list_rejects_unavailable_authorization_before_reading_sales_or_expenses() {
        use erp_core::AccountKind;
        use erp_identity::testing::unbound_authorization;
        use persistence_core::testing::SnapshotExecutor;

        let client =
            mongodb::Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1").await.unwrap();
        let service = SalesExtraCostReadModel::new(
            client.database("extra_cost_authorization"),
            unbound_authorization(),
        );
        let actor = AuditActor::new("sales".into(), "销售".into(), AccountKind::Admin);
        let error = service
            .read("sales-order", &actor, &mut SnapshotExecutor::default())
            .await
            .expect_err("没有固定成本授权绑定不能读取费用");
        assert!(matches!(error, crate::Error::ValidationError(reason) if reason == "缺少查询 Mapping 绑定"));
    }
}
