//! 客户对象中心的关联业务查询。
//!
//! 页面只接收最近摘要和跨页指标；Service 不返回可诱导客户端继续拉全量的分页游标。

use std::sync::Arc;

use application_core::AuditActor;
use erp_contract::{ContractAccess, ContractStatus};
use erp_core::common::time::Instant;
use erp_customer::CustomerAccess;
use erp_identity::AuthorizationService;
use erp_permissions::{contract, customer as customer_permissions, sales_order as sales_order_permissions};
use erp_sales::entity::sales_order::{CloseStatus, CommercialStatus};
use erp_sales::service::sales_order::access::SalesAccess;
use mongodb::Database;
use persistence_core::Transactional;
use serde::Serialize;

use super::repository::CustomerCenterRelatedRow;
use crate::{Error, Result, errors};

const RECENT_RELATED_LIMIT: u32 = 5;

/// 客户中心最近合同摘要。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CustomerCenterContractView {
    pub id: String,
    pub contract_no: String,
    pub status: ContractStatus,
}

/// 客户中心最近销售单摘要。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CustomerCenterSalesOrderView {
    pub id: String,
    pub order_no: String,
    pub commercial_status: CommercialStatus,
    pub close_status: CloseStatus,
    pub created_at: u64,
}

/// 客户中心合同与销售单读模型。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CustomerCenterRelatedView {
    pub active_contract_count: i64,
    pub in_progress_sales_order_count: i64,
    pub contracts: Vec<CustomerCenterContractView>,
    pub sales_orders: Vec<CustomerCenterSalesOrderView>,
    pub projected_at: Instant,
}

/// 客户对象中心只读用例服务。
#[derive(Clone)]
pub struct CustomerCenterReadService {
    db: Database,
    rbac: Arc<AuthorizationService>,
    contracts: ContractAccess,
    customers: CustomerAccess,
}

impl CustomerCenterReadService {
    /// 初始化客户中心时接入客户、合同与销售的授权设施，供关联摘要读取，不在构造时访问数据库。
    ///
    /// # 参数
    /// * `rbac` - 当前账号功能与销售范围授权服务
    /// * `contracts` - 合同独立责任范围访问器
    /// * `customers` - 客户资料范围访问器
    ///
    /// # 返回
    /// 返回绑定该数据库的只读服务，构造不访问数据库。
    pub fn new(
        db: Database,
        rbac: Arc<AuthorizationService>,
        contracts: ContractAccess,
        customers: CustomerAccess,
    ) -> Self {
        Self { db, rbac, contracts, customers }
    }

    /// 打开客户中心的关联业务区时，读取当前操作者可见的最近合同、销售单及跨页计数；不返回全量分页。
    ///
    /// # 参数
    /// * `customer_id` - 客户 ID
    /// * `actor` - 同一读取事务内重验客户、合同和销售范围的操作人
    ///
    /// # 返回
    /// 返回该客户的最近合同、销售单摘要和跨页计数。
    ///
    /// # 错误
    /// 客户不存在或聚合读取失败时返回错误。
    ///
    /// # 关键业务约束
    /// 在同一读取事务内重验客户对象 `customer:detail`、合同 `contract:list`、
    /// 销售 `sales_order:list` 三项；授权条件在关联查询的计数和分页前执行。
    pub async fn related(&self, customer_id: &str, actor: &AuditActor) -> Result<CustomerCenterRelatedView> {
        let this = self.clone();
        let actor = actor.clone();
        let customer_id = customer_id.to_string();
        let row = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    this.customers
                        .require_with(actor.clone(), &customer_permissions::DETAIL, &customer_id, executor)
                        .await?;

                    let repository = super::repository::CustomerCenterRepository::new(&this.db);
                    let contracts = this.contracts.resolve(&actor, &contract::LIST, executor).await?;
                    let mut result = repository
                        .customer_center_related(
                            &customer_id,
                            RECENT_RELATED_LIMIT,
                            Some(&contracts.stages()),
                            None,
                            executor,
                        )
                        .await?
                        .ok_or_else(errors::customer_not_found)?;
                    contracts.validate(executor).await?;

                    let (sales_context, sales) = SalesAccess::new(this.db.clone(), this.rbac.clone())
                        .resolve(&actor, &sales_order_permissions::LIST, executor)
                        .await?;
                    let sales_result = repository
                        .customer_center_related(
                            &customer_id,
                            RECENT_RELATED_LIMIT,
                            None,
                            Some(&sales.stages()),
                            executor,
                        )
                        .await?
                        .ok_or_else(errors::customer_not_found)?;
                    sales_context.validate(executor).await?;

                    result.sales_orders = sales_result.sales_orders;
                    result.in_progress_sales_order_count = sales_result.in_progress_sales_order_count;
                    Ok::<_, Error>(result)
                })
            })
            .await?;

        Ok(row.into())
    }
}

impl From<CustomerCenterRelatedRow> for CustomerCenterRelatedView {
    fn from(row: CustomerCenterRelatedRow) -> Self {
        Self {
            active_contract_count: row.active_contract_count,
            in_progress_sales_order_count: row.in_progress_sales_order_count,
            contracts: row
                .contracts
                .into_iter()
                .map(|contract| CustomerCenterContractView {
                    id: contract.id,
                    contract_no: contract.contract_no,
                    status: contract.status,
                })
                .collect(),
            sales_orders: row
                .sales_orders
                .into_iter()
                .map(|order| CustomerCenterSalesOrderView {
                    id: order.id,
                    order_no: order.order_no,
                    commercial_status: order.commercial_status,
                    close_status: order.close_status,
                    created_at: order.created_at,
                })
                .collect(),
            projected_at: Instant::now(),
        }
    }
}
