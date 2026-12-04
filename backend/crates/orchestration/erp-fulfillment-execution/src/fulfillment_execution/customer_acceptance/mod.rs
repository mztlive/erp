//! 客户验收登记、过账与反向验收的跨域根流程；单域数量规则与事实写入留履约。

mod commit;
mod completion;
mod create;
mod evidence;
mod number;
mod post;
mod registration;
mod replay;
mod reship_guard;
mod reverse;
pub mod task;

use std::sync::Arc;

use application_core::AuditActor;
use async_trait::async_trait;
use erp_core::ids::SalesOrderId;
use erp_identity::AuthorizationService;
use erp_sales::repository::SalesOrderExt;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
use crate::workflow::FulfillmentWorkflow;

/// 验收过账后，在原事务内按实收结果同步补发售后结案。
#[async_trait]
pub trait ReshipReturnCompletion: Send + Sync {
    /// 按销售单重新核对补发履约与客户净验收，完成满足结案条件的售后单。
    async fn sync_after_acceptance(
        &self,
        sales_order_id: &SalesOrderId,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()>;
}

/// 持有验收根事务，组合履约事实、销售进度、责任任务及原命令审计。
pub struct CustomerAcceptanceProcess {
    workflow: Arc<dyn FulfillmentWorkflow>,
    reship_returns: Arc<dyn ReshipReturnCompletion>,
    db: Database,
    authorization: Arc<AuthorizationService>,
}
impl CustomerAcceptanceProcess {
    /// 使用入口已有配置构造流程；查询及写入步骤共用调用方数据库。
    ///
    /// `db` 为业务数据库。读模型由此新建；`authorization` 为组合根构造并共享的统一授权服务；`workflow` 为应用装配的工作流绑定、材料和正式任务能力。
    ///
    /// `reship_returns` 在销售进度刷新前结案已完成重新验收的补发售后单。
    pub fn new(
        db: Database,
        authorization: Arc<AuthorizationService>,
        workflow: Arc<dyn FulfillmentWorkflow>,
        reship_returns: Arc<dyn ReshipReturnCompletion>,
    ) -> Self {
        Self { workflow, reship_returns, db, authorization }
    }
}

// 验收和售后数量须竞争同一销售单写入，避免不同事务同时占用一个发货批次。
async fn lock_sales_fulfillment(
    db: &Database,
    sales_order_id: &SalesOrderId,
    expected_version: Option<u64>,
    actor: &str,
    executor: &mut dyn Executor,
) -> Result<()> {
    let mut order = db
        .sales_orders()
        .find_by_id(sales_order_id.as_ref(), executor)
        .await?
        .ok_or_else(crate::errors::messages::fulfillment_execution::sales_order_not_found)?;
    if expected_version.is_some_and(|version| version != order.base.version) {
        return Err(crate::errors::messages::fulfillment_execution::sales_order_changed());
    }
    order.advance_procurement_guard(actor)?;
    db.sales_orders().update(&mut order, executor).await?;
    Ok(())
}
