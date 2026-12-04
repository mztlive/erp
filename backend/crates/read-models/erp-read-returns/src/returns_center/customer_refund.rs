//! CustomerRefund 详情与分页视图装配（含记录级数据范围隔离与售后/销售单筛选）。
use std::collections::HashSet;

use application_core::AuditActor;
use erp_identity::{AccessTarget, Error as IdentityError};
use erp_permissions::policy_permission::FINANCE_LEDGER_READ;
use erp_permissions::{customer as customer_permissions, returns, sales_order as sales_order_permissions};
use erp_returns::repository::ReturnsExt;
use erp_sales::service::sales_order::access::SalesAccess;
use erp_workflow::DocumentRegistryExt;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::repository::prelude::*;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ReturnsReadService;
use super::customer_refund_list::{
    CustomerRefundListFacts, customer_refund_view_from_facts, enrich_customer_refund_sales_orders,
    map_customer_refund_list_page,
};
use super::dto::{CustomerRefundListParams, CustomerRefundView, PageView, SortDir};
use super::repository::customer_refund as repo;
use crate::Result;

/// 客户退款列表筛选条件类型。
type CustomerRefundFilter = <mongodb::Database as ReturnsExt>::CustomerRefundFilter;

impl ReturnsReadService {
    // -----------------------------------------------------------------------

    /// 调用此入口时，分页查询客户退款列表（按财务整账资格或客户/销售数据范围执行记录级隔离）。
    pub async fn customer_refund_list(
        &self,
        actor: &AuditActor,
        params: &CustomerRefundListParams,
    ) -> Result<PageView<CustomerRefundView>> {
        let this = self.clone();
        let actor = actor.clone();
        let params = params.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move { this.customer_refund_list_snapshot(&actor, &params, executor).await })
            })
            .await
    }

    // 处理客户退款时，授权、完整过滤及结果投影共用调用方快照。
    async fn customer_refund_list_snapshot(
        &self,
        actor: &AuditActor,
        params: &CustomerRefundListParams,
        executor: &mut dyn Executor,
    ) -> Result<PageView<CustomerRefundView>> {
        self.authorization
            .require(actor, &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_LIST, AccessTarget::Operation, executor)
            .await?;

        params.validate()?;
        let query = params.normalized()?;
        let filter = CustomerRefundFilter {
            refund_no: query.refund_no,
            customer_id: query.customer_id,
            sales_return_case_id: query.sales_return_case_id,
            sales_order_id: query.sales_order_id,
            status: query.status,
            page: query.paging.page,
            page_size: query.paging.page_size,
            sort_by: Some(query.paging.sort_by.to_string()),
            sort_ascending: matches!(query.paging.sort_dir, SortDir::Asc),
        };

        let Some(prepared) = repo::prepare_filter(&self.db, &filter, executor).await? else {
            return Ok(PageView {
                items: Vec::new(),
                total: 0,
                page: filter.page,
                page_size: filter.page_size,
            });
        };

        let has_ledger_read =
            self.authorization.has_permission(actor, &FINANCE_LEDGER_READ, executor).await?;

        let (rows, total) = if has_ledger_read {
            repo::search_page(&self.db, &prepared, &filter, executor).await?
        } else {
            let has_customer =
                self.authorization.has_permission(actor, &customer_permissions::LIST, executor).await?;
            let has_sales =
                self.authorization.has_permission(actor, &sales_order_permissions::LIST, executor).await?;
            let mut authorized_ids: HashSet<String> = HashSet::new();
            if has_customer {
                let compiled = self.authorization.query(actor, &customer_permissions::LIST, executor).await?;
                let matched =
                    repo::authorized_ids_by_customer(&self.db, &prepared, &compiled, executor).await?;
                self.authorization.validate(&compiled, executor).await?;
                authorized_ids.extend(matched);
            }
            if has_sales {
                let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
                let (sales_ctx, sales_scope) =
                    access.resolve(actor, &sales_order_permissions::LIST, executor).await?;
                let matched =
                    repo::authorized_ids_by_sales(&self.db, &prepared, &sales_scope, executor).await?;
                sales_ctx.validate(executor).await?;
                authorized_ids.extend(matched);
            }
            if authorized_ids.is_empty() {
                (Vec::new(), 0)
            } else {
                let id_list: Vec<String> = authorized_ids.into_iter().collect();
                repo::search_by_ids(&self.db, &id_list, &filter, executor).await?
            }
        };

        let document_ids = rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let documents = self.db.business_documents().find_documents_by_ids(&document_ids, executor).await?;
        let case_ids = rows
            .iter()
            .filter_map(|row| row.sales_return_case_id.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let case_sales_orders = repo::load_case_sales_order_ids(&self.db, &case_ids, executor).await?;
        let mut facts: Vec<CustomerRefundListFacts> =
            rows.into_iter().map(CustomerRefundListFacts::from).collect();
        enrich_customer_refund_sales_orders(&mut facts, &case_sales_orders);

        let items = map_customer_refund_list_page(facts, documents);
        Ok(PageView { items, total, page: filter.page, page_size: filter.page_size })
    }

    /// 读取客户退款详情（执行记录级数据范围校验，越权统一返回 NotFound 不泄露存在性）。
    pub async fn customer_refund_detail(&self, id: &str, actor: &AuditActor) -> Result<CustomerRefundView> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_owned();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    this.authorization
                        .require(
                            &actor,
                            &returns::CUSTOMER_REFUND_CUSTOMER_REFUND_DETAIL,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;

                    let refund = this
                        .db
                        .customer_refunds()
                        .find_by_id(&id, executor)
                        .await?
                        .ok_or_else(crate::errors::customer_refund_not_visible)?;
                    if !this.can_view_customer_refund(&refund, &actor, executor).await? {
                        return Err(crate::errors::customer_refund_not_visible());
                    }
                    this.load_customer_refund_view(&id, executor).await
                })
            })
            .await
    }

    async fn can_view_customer_refund(
        &self,
        refund: &erp_returns::entity::returns::CustomerRefund,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        if self.authorization.has_permission(actor, &FINANCE_LEDGER_READ, executor).await? {
            return Ok(true);
        }
        if self.authorization.has_permission(actor, &customer_permissions::DETAIL, executor).await? {
            match self
                .authorization
                .require(
                    actor,
                    &customer_permissions::DETAIL,
                    AccessTarget::record(refund.customer_id.as_ref())?,
                    executor,
                )
                .await
            {
                Ok(()) => return Ok(true),
                Err(IdentityError::Forbidden(_)) => {},
                Err(err) => return Err(err.into()),
            }
        }
        if self.authorization.has_permission(actor, &sales_order_permissions::DETAIL, executor).await? {
            let mut candidate_sales_orders: HashSet<String> = HashSet::new();
            if let Some(case_id) = refund.sales_return_case_id.as_ref()
                && let Some(case) =
                    self.db.sales_return_cases().find_by_id(case_id.as_ref(), executor).await?
            {
                candidate_sales_orders.insert(case.sales_order_id.to_string());
            }
            if let Some(receipt_id) = refund.original_receipt_id.as_ref() {
                let so_ids =
                    erp_finance::service::receivable::receipt_reversal::receipt_allocation_sales_order_ids(
                        &self.db, receipt_id, executor,
                    )
                    .await?;
                for so_id in so_ids {
                    candidate_sales_orders.insert(so_id.to_string());
                }
            }
            for so_id in candidate_sales_orders {
                match self
                    .authorization
                    .require(actor, &sales_order_permissions::DETAIL, AccessTarget::record(&so_id)?, executor)
                    .await
                {
                    Ok(()) => return Ok(true),
                    Err(IdentityError::Forbidden(_)) => {},
                    Err(err) => return Err(err.into()),
                }
            }
        }
        Ok(false)
    }

    // -----------------------------------------------------------------------
    // 私有视图装配
    // -----------------------------------------------------------------------

    /// 读取客户退款时，调用方必须先完成所属命令授权，并传入原执行器。
    /// 装配客户退款单视图。
    pub async fn load_customer_refund_view(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<CustomerRefundView> {
        Self::ensure_command_snapshot(executor)?;
        let id = id.to_owned();

        let refund = self
            .db
            .customer_refunds()
            .find_by_id(&id, executor)
            .await?
            .ok_or_else(erp_returns::query_errors::customer_refund_not_found)?;
        let binding = super::approval::optional_approval_binding(&self.db, &id, executor).await?;
        let mut facts = CustomerRefundListFacts::from_refund(&refund);
        if let Some(case_id) = refund.sales_return_case_id.as_ref() {
            let case_sales_orders =
                repo::load_case_sales_order_ids(&self.db, &[case_id.to_string()], executor).await?;
            enrich_customer_refund_sales_orders(std::slice::from_mut(&mut facts), &case_sales_orders);
        }

        let mut view = customer_refund_view_from_facts(facts, binding.as_ref());
        view.approval = super::approval::load_runtime(
            &self.db,
            DocumentType::CustomerRefund,
            &id,
            view.approval,
            executor,
        )
        .await?;
        Ok(view)
    }
}
