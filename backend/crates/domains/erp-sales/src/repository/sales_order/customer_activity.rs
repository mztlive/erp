//! 客户近期销售单与进行中销售单计数。
use mongodb::bson::doc;
use persistence_core::{Executor, PageResult, aggregate};
use serde::Deserialize;

use super::SalesOrderDomainRepository;
use super::scope::SalesReadScope;
use crate::entity::sales_order::{CloseStatus, CommercialStatus};
use crate::repository::SalesOrderExt;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CustomerCenterSalesOrderRow {
    pub id: String,
    pub order_no: String,
    pub commercial_status: CommercialStatus,
    pub close_status: CloseStatus,
    pub created_at: u64,
}

impl SalesOrderDomainRepository<'_> {
    /// 最近记录和状态计数使用同一客户、同一授权范围及同一读取执行器。
    pub async fn customer_activity(
        &self,
        customer_id: &str,
        limit: u32,
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<CustomerCenterSalesOrderRow>> {
        scope.ensure_current(executor)?;
        let mut stages = vec![aggregate::active_reference_match("customer_id", customer_id)];
        stages.extend(scope.stages());
        let projection = doc! {
            "_id": 0, "id": 1, "order_no": 1, "commercial_status": 1, "close_status": 1, "created_at": 1
        };
        let in_progress = doc! {
            "commercial_status": {"$ne": CommercialStatus::Voided.as_str()},
            "close_status": {"$ne": CloseStatus::Closed.as_str()},
        };
        let page = aggregate::recent_and_count(
            &self.db.sales_orders().collection().clone_with_type::<CustomerCenterSalesOrderRow>(),
            stages,
            limit,
            projection,
            in_progress,
            executor,
        )
        .await?;
        scope.ensure_current(executor)?;
        Ok(page)
    }
}
