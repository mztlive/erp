//! 销售退货/履约异常处理单的跨域授权查询、展示字段补齐与仓储责任解析。
use std::collections::{HashMap, HashSet};

use application_core::{
    AuditActor, PageView, SortDir, normalize_sort, normalized_text, page_or_default, page_size_or_default,
};
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::{CustomerAccountId, SalesOrderId, SalesOrderRevisionId, SalesReturnCaseId};
use erp_customer::CustomerExt;
use erp_customer::repository::prelude::*;
use erp_identity::AccessTarget;
use erp_party::PartyExt;
use erp_permissions::{
    internal, purchase_order as purchase_order_permissions, returns, sales_order as sales_order_permissions,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_procurement::repository::purchase_order::scope::PurchaseReadScope;
use erp_returns::dto::{
    SalesReturnCaseListParams, SalesReturnCaseView, SalesReturnLineView, SalesReturnSiblingCaseSummary,
};
use erp_returns::entity::command_receipt::SalesReturnCaseBatchResult;
use erp_returns::entity::returns::{SalesReturnCase, SalesReturnLine};
use erp_returns::repository::ReturnsExt;
use erp_returns::repository::prelude::*;
use erp_returns::repository::returns::{SalesReturnCaseFilter, SalesReturnCaseRow};
use erp_returns::service::direct_return_completion::evaluate_sales_return_gross_valuation;
use erp_sales::repository::SalesOrderExt;
use erp_sales::repository::prelude::*;
use erp_warehouse::repository::prelude::*;
use erp_warehouse::{WarehouseExt, WarehouseFulfillmentOperation};
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::work_item::WorkItemType;
use erp_workflow::repository::prelude::*;
use erp_workflow::{DocumentRegistryExt, WorkItemExt};
use mongodb::Database;
use mongodb::bson::doc;
use mongodb::options::FindOptions;
use persistence_core::{Executor, Transactional, aggregate, mongo_ops};
use serde::Deserialize;
use validator::Validate;

use super::ReturnsReadService;
use super::approval::{load_runtime, optional_approval_binding, sales_return_case_approval_view};
use super::dto::{BatchCreateSalesReturnCasesView, SalesReturnCaseApprovalView};
use super::repository::sales_return as repo;
use crate::fulfillment_center::purchase_source::load_purchase_source_summaries;
use crate::sales_center::access::SalesAccess;
use crate::{Error, Result};

const SALES_RETURN_SORT_FIELDS: &[&str] = &["discovered_at", "created_at"];

/// 审批指派使用的原采购单事实，不授予采购单读取权限。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SalesReturnProcurementSource {
    pub purchase_order_id: String,
    pub purchase_order_no: String,
    pub owner_user_id: Option<String>,
}

/// 沿用调用方的执行器读取售后单和原采购单。仅已确认无采购来源（BSON null）返回 `None`；旧单须先确认来源。
pub async fn resolve_sales_return_procurement_source(
    db: &Database,
    case_id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<SalesReturnProcurementSource>> {
    let Some(purchase_id) = repo::source_purchase_order_id(db, case_id, executor).await? else {
        return Ok(None);
    };
    let order = db
        .purchase_orders()
        .find_by_id(&purchase_id, executor)
        .await?
        .ok_or_else(|| Error::NotFound("售后单关联的原采购单不存在，请核对采购来源后再提交".into()))?;
    Ok(Some(SalesReturnProcurementSource {
        purchase_order_id: order.base.id,
        purchase_order_no: order.purchase_no,
        owner_user_id: order.owner_user_id,
    }))
}

impl ReturnsReadService {
    /// 按当前账号的销售单范围（或仓储退换货职责范围）分页查询销售退货/履约异常处理单，
    /// 并批量补齐销售单号、客户名称、商品名称、规格与计量单位。
    pub async fn sales_return_case_list(
        &self,
        params: &SalesReturnCaseListParams,
        actor: &AuditActor,
    ) -> Result<PageView<SalesReturnCaseApprovalView>> {
        let this = self.clone();
        let params = params.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.sales_return_case_list_snapshot(&params, &actor, executor).await })
            })
            .await
    }

    /// 按当前账号的销售单范围（或仓储退换货职责范围）读取销售退货/履约异常处理单详情，
    /// 并补齐销售单号、客户名称与逐行商品信息。
    pub async fn sales_return_case_detail(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<SalesReturnCaseApprovalView> {
        let this = self.clone();
        let id = id.to_owned();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.sales_return_case_detail_snapshot(&id, &actor, executor).await })
            })
            .await
    }

    async fn sales_return_case_list_snapshot(
        &self,
        params: &SalesReturnCaseListParams,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<PageView<SalesReturnCaseApprovalView>> {
        self.authorization
            .require(actor, &returns::SALES_RETURN_SALES_RETURN_CASE_LIST, AccessTarget::Operation, executor)
            .await?;
        params.validate()?;
        let filter = build_sales_return_filter(params)?;
        let has_sales =
            self.authorization.has_permission(actor, &sales_order_permissions::LIST, executor).await?;
        let has_purchase =
            self.authorization.has_permission(actor, &purchase_order_permissions::LIST, executor).await?;
        let duty = self.resolve_return_duty_scope(actor, executor).await?;

        if has_sales && has_purchase {
            let page = self.query_dual_scoped_list_rows(&filter, &duty, actor, executor).await?;
            let mut views = self.assemble_row_views(page.items, executor).await?;
            enrich_sales_return_case_views(&self.db, &mut views, executor).await?;
            self.mark_sales_order_accessibility(&mut views, actor, executor).await?;
            self.attach_batch_siblings(&mut views, Some(actor), executor).await?;
            let items = self.attach_sales_return_list_approvals(views, executor).await?;
            return Ok(PageView { items, total: page.total, page: filter.page, page_size: filter.page_size });
        }

        let (rows, total, sales_ctx, purchase_scope) = self
            .query_single_scoped_list_rows(&filter, has_sales, has_purchase, &duty, actor, executor)
            .await?;
        let mut views = self.assemble_row_views(rows, executor).await?;
        enrich_sales_return_case_views(&self.db, &mut views, executor).await?;
        validate_return_read_scopes(sales_ctx.as_ref(), purchase_scope.as_ref(), executor).await?;
        self.mark_sales_order_accessibility(&mut views, actor, executor).await?;
        self.attach_batch_siblings(&mut views, Some(actor), executor).await?;
        let items = self.attach_sales_return_list_approvals(views, executor).await?;
        Ok(PageView { items, total, page: filter.page, page_size: filter.page_size })
    }

    /// 检查当前账号在原快照事务内是否可查看指定销售退货/异常处理单（供销售时间线与详情共享同一授权口径）。
    pub async fn can_view_sales_return_case(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        match self.authorize_detail_scope(id, actor, executor).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound(_) | Error::Forbidden(_)) => Ok(false),
            Err(err) => Err(err),
        }
    }

    // 在独立读取阶段按 `sales_order:detail` 校验当前页关联原销售单的可见性，避免前端向无权范围渲染 403 跳转链接。
    async fn mark_sales_order_accessibility(
        &self,
        views: &mut [SalesReturnCaseView],
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if views.is_empty()
            || !self.authorization.has_permission(actor, &sales_order_permissions::DETAIL, executor).await?
        {
            return Ok(());
        }
        let so_ids: Vec<String> = views
            .iter()
            .map(|view| view.sales_order_id.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
        let (detail_ctx, detail_scope) =
            access.resolve(actor, &sales_order_permissions::DETAIL, executor).await?;
        let visible = self.db.sales_orders().scope_order_versions(&so_ids, &detail_scope, executor).await?;
        detail_ctx.validate(executor).await?;
        let allowed: HashSet<String> = visible.into_iter().map(|v| v.id).collect();
        for view in views {
            view.can_view_sales_order = allowed.contains(&view.sales_order_id);
        }
        Ok(())
    }

    async fn query_single_scoped_list_rows(
        &self,
        filter: &SalesReturnCaseFilter,
        has_sales: bool,
        has_purchase: bool,
        duty: &repo::ReturnDutyScope,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<(
        Vec<SalesReturnCaseRow>,
        i64,
        Option<crate::sales_center::access::SalesReadContext>,
        Option<PurchaseReadScope>,
    )> {
        let sales_resolved = if has_sales {
            let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
            Some(access.resolve(actor, &sales_order_permissions::LIST, executor).await?)
        } else {
            None
        };
        let purchase_scope = if has_purchase {
            let (_, scope) =
                self.purchase_access().resolve(actor, &purchase_order_permissions::LIST, executor).await?;
            Some(scope)
        } else {
            None
        };
        let page = repo::search_authorized(
            &self.db,
            filter,
            sales_resolved.as_ref().map(|(_, s)| s),
            purchase_scope.as_ref(),
            duty,
            executor,
        )
        .await?;
        Ok((page.items, page.total, sales_resolved.map(|(ctx, _)| ctx), purchase_scope))
    }

    // 同一快照事务中分两阶段解析销售与采购范围，避免两次 `AuthorizationService::query` 推进读取阶段后使前序凭证失效。
    async fn query_dual_scoped_list_rows(
        &self,
        filter: &SalesReturnCaseFilter,
        duty: &repo::ReturnDutyScope,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<persistence_core::PageResult<SalesReturnCaseRow>> {
        let mut union_ids: HashSet<String> = HashSet::new();
        let empty_duty = repo::ReturnDutyScope::default();
        {
            let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
            let (sales_ctx, sales_scope) =
                access.resolve(actor, &sales_order_permissions::LIST, executor).await?;
            let ids = repo::authorized_ids(&self.db, filter, Some(&sales_scope), None, &empty_duty, executor)
                .await?;
            sales_ctx.validate(executor).await?;
            union_ids.extend(ids);
        }
        {
            let (_, purchase_scope) =
                self.purchase_access().resolve(actor, &purchase_order_permissions::LIST, executor).await?;
            let ids =
                repo::authorized_ids(&self.db, filter, None, Some(&purchase_scope), duty, executor).await?;
            purchase_scope.validate(executor).await?;
            union_ids.extend(ids);
        }
        let ids: Vec<String> = union_ids.into_iter().collect();
        repo::search_by_ids(&self.db, &ids, filter, executor).await
    }

    async fn assemble_row_views(
        &self,
        rows: Vec<SalesReturnCaseRow>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnCaseView>> {
        let case_ids: Vec<SalesReturnCaseId> =
            rows.iter().map(|row| SalesReturnCaseId::new(row.id.clone())).collect();
        let all_lines = self.db.sales_return_lines().find_lines_by_cases(&case_ids, executor).await?;
        let mut lines_by_case: HashMap<String, Vec<SalesReturnLine>> = HashMap::new();
        for line in all_lines {
            lines_by_case.entry(line.sales_return_case_id.to_string()).or_default().push(line);
        }
        Ok(rows
            .into_iter()
            .map(|row| {
                let lines = lines_by_case.remove(&row.id).unwrap_or_default();
                sales_return_row_view(row, lines)
            })
            .collect())
    }

    async fn attach_sales_return_list_approvals(
        &self,
        views: Vec<SalesReturnCaseView>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesReturnCaseApprovalView>> {
        if views.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = views.iter().map(|v| v.id.clone()).collect();
        let docs: HashMap<String, _> = self
            .db
            .business_documents()
            .find_documents_by_ids(&ids, executor)
            .await?
            .into_iter()
            .map(|d| (d.base.id.clone(), d))
            .collect();
        Ok(views
            .into_iter()
            .map(|inner| {
                let binding = docs.get(&inner.id).and_then(|d| d.approval_binding.as_ref());
                let approval = sales_return_case_approval_view(binding, None, inner.status);
                SalesReturnCaseApprovalView { inner, approval, disposition: None }
            })
            .collect())
    }

    /// 供已授权写命令在同一事务快照内装配完整带审批摘要的销售售后处理单详情。
    pub async fn load_sales_return_case_approval_view(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseApprovalView> {
        Self::ensure_command_snapshot(executor)?;
        let (case, lines) = self.load_sales_return_case_facts(id, executor).await?;
        let mut views = vec![self.assemble_entity_detail_inner(case, lines, executor).await?];
        views[0].can_view_sales_order = true;
        enrich_sales_return_case_views(&self.db, &mut views, executor).await?;
        self.attach_batch_siblings(&mut views, None, executor).await?;
        let inner = views.pop().expect("单条详情视图必存在");
        self.wrap_sales_return_detail_approval(inner, executor).await
    }

    /// 依据已授权的批量回执装配有序分单，检查结果仍属于该销售单及批次。
    pub async fn load_sales_return_batch_approval_view(
        &self,
        result: &SalesReturnCaseBatchResult,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<BatchCreateSalesReturnCasesView> {
        Self::ensure_command_snapshot(executor)?;
        let case_ids: Vec<String> = result.case_ids.iter().map(ToString::to_string).collect();
        let mut cases_by_id: HashMap<_, _> = self
            .db
            .sales_return_cases()
            .list_active_by_ids(&case_ids, executor)
            .await?
            .into_iter()
            .map(|case| (case.base.id.clone(), case))
            .collect();
        let mut lines_by_case = HashMap::<_, Vec<_>>::new();
        for line in self.db.sales_return_lines().find_lines_by_cases(&result.case_ids, executor).await? {
            lines_by_case.entry(line.sales_return_case_id.clone()).or_default().push(line);
        }

        let mut views = Vec::with_capacity(case_ids.len());
        for id in &result.case_ids {
            let case = cases_by_id
                .remove(id.as_ref())
                .filter(|case| {
                    &case.sales_order_id == sales_order_id
                        && case.application_batch_id == result.application_batch_id
                })
                .ok_or_else(|| Error::Internal("售后批量建单回执与分单记录不一致".into()))?;
            let lines = lines_by_case.remove(id).unwrap_or_default();
            let mut view = self.assemble_entity_detail_inner(case, lines, executor).await?;
            view.can_view_sales_order = true;
            views.push(view);
        }
        enrich_sales_return_case_views(&self.db, &mut views, executor).await?;
        let summaries: Vec<_> = views
            .iter()
            .map(|view| SalesReturnSiblingCaseSummary {
                id: view.id.clone(),
                return_no: view.return_no.clone(),
                status: view.status,
                source_purchase_order_id: view.source_purchase_order_id.clone(),
            })
            .collect();
        let mut cases = Vec::with_capacity(views.len());
        for mut view in views {
            view.sibling_cases = summaries.iter().filter(|summary| summary.id != view.id).cloned().collect();
            cases.push(self.wrap_sales_return_detail_approval(view, executor).await?);
        }
        Ok(BatchCreateSalesReturnCasesView {
            application_batch_id: result.application_batch_id.clone(),
            cases,
        })
    }

    // 对命令结果和用户查询沿用已核验的来源范围。执行职责只能交付在详情范围内的同批单据。
    async fn attach_batch_siblings(
        &self,
        views: &mut [SalesReturnCaseView],
        actor: Option<&AuditActor>,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let groups: HashSet<_> = views
            .iter()
            .filter_map(|view| {
                view.application_batch_id.as_ref().map(|id| (id.clone(), view.sales_order_id.clone()))
            })
            .collect();
        if groups.is_empty() {
            return Ok(());
        }
        if let Some(actor) = actor
            && !self
                .authorization
                .has_permission(actor, &returns::SALES_RETURN_SALES_RETURN_CASE_DETAIL, executor)
                .await?
        {
            return Ok(());
        }

        let members = repo::batch_members(&self.db, groups, executor).await?;
        let visible_sales: HashSet<_> = views
            .iter()
            .filter(|view| view.can_view_sales_order)
            .map(|view| view.sales_order_id.clone())
            .collect();
        let restricted_ids: Vec<_> = members
            .iter()
            .filter(|member| !visible_sales.contains(&member.sales_order_id))
            .map(|member| member.summary.id.clone())
            .collect();
        let authorized_members = match actor {
            Some(actor) if !restricted_ids.is_empty() => {
                self.load_authorized_batch_members(&restricted_ids, actor, executor).await?
            },
            _ => HashSet::new(),
        };
        assign_batch_siblings(views, members, &visible_sales, &authorized_members);
        Ok(())
    }

    async fn load_authorized_batch_members(
        &self,
        restricted_ids: &[String],
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<HashSet<String>> {
        let duty = self.resolve_return_duty_scope(actor, executor).await?;
        let purchase_scope = if self
            .authorization
            .has_permission(actor, &purchase_order_permissions::DETAIL, executor)
            .await?
        {
            let (_, scope) =
                self.purchase_access().resolve(actor, &purchase_order_permissions::DETAIL, executor).await?;
            Some(scope)
        } else {
            None
        };
        let authorized = repo::authorized_batch_member_ids(
            &self.db,
            restricted_ids,
            purchase_scope.as_ref(),
            &duty,
            executor,
        )
        .await?;
        if let Some(scope) = purchase_scope {
            scope.validate(executor).await?;
        }
        Ok(authorized.into_iter().collect())
    }

    async fn load_sales_return_case_facts(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<(SalesReturnCase, Vec<SalesReturnLine>)> {
        let case = self
            .db
            .sales_return_cases()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(|| Error::NotFound("销售退货处理单不存在或无权查看".into()))?;
        let lines = self
            .db
            .sales_return_lines()
            .find_lines_by_cases(&[SalesReturnCaseId::new(case.base.id.clone())], executor)
            .await?;
        Ok((case, lines))
    }

    async fn assemble_entity_detail_inner(
        &self,
        case: SalesReturnCase,
        lines: Vec<SalesReturnLine>,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseView> {
        let valuation = evaluate_sales_return_gross_valuation(&self.db, &case, &lines, executor).await?;
        let mut view = sales_return_entity_view(case, lines);
        view.expected_return_gross = Some(valuation.expected_return_gross);
        for line_view in &mut view.lines {
            if let Some((unit_price, line_gross)) = valuation.line_valuations.get(&line_view.id) {
                line_view.unit_price_gross = *unit_price;
                line_view.return_gross_amount = Some(*line_gross);
            }
        }
        Ok(view)
    }

    async fn wrap_sales_return_detail_approval(
        &self,
        inner: SalesReturnCaseView,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseApprovalView> {
        let binding = optional_approval_binding(&self.db, &inner.id, executor).await?;
        let initial = sales_return_case_approval_view(binding.as_ref(), None, inner.status);
        let approval =
            load_runtime(&self.db, DocumentType::SalesReturnCase, &inner.id, initial, executor).await?;
        Ok(SalesReturnCaseApprovalView { inner, approval, disposition: None })
    }

    async fn sales_return_case_detail_snapshot(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<SalesReturnCaseApprovalView> {
        self.authorization
            .require(
                actor,
                &returns::SALES_RETURN_SALES_RETURN_CASE_DETAIL,
                AccessTarget::Operation,
                executor,
            )
            .await?;
        let can_view_sales_order = self.authorize_detail_scope(id, actor, executor).await?;
        let (case, lines) = self.load_sales_return_case_facts(id, executor).await?;
        let disposition = self.sales_return_disposition(&case, &lines, actor, executor).await?;
        let mut views = vec![self.assemble_entity_detail_inner(case, lines, executor).await?];
        views[0].can_view_sales_order = can_view_sales_order;
        enrich_sales_return_case_views(&self.db, &mut views, executor).await?;
        self.attach_batch_siblings(&mut views, Some(actor), executor).await?;
        let inner = views.pop().expect("单条详情视图必存在");
        let mut view = self.wrap_sales_return_detail_approval(inner, executor).await?;
        view.disposition = Some(disposition);
        Ok(view)
    }

    // 在同一快照事务内按独立读取阶段依次核验销售范围、采购范围与精确仓储/待办职责，避免多凭证互相覆盖读取阶段。
    // 返回值表示当前账号是否具备原销售单的 `sales_order:detail` 查看资格。
    async fn authorize_detail_scope(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let has_sales =
            self.authorization.has_permission(actor, &sales_order_permissions::DETAIL, executor).await?;
        let has_purchase =
            self.authorization.has_permission(actor, &purchase_order_permissions::DETAIL, executor).await?;
        let duty = self.resolve_return_duty_scope(actor, executor).await?;
        let empty_duty = repo::ReturnDutyScope::default();

        if has_sales {
            let access = SalesAccess::new(self.db.clone(), self.authorization.clone());
            let (sales_ctx, sales_scope) =
                access.resolve(actor, &sales_order_permissions::DETAIL, executor).await?;
            let visible =
                repo::exists_authorized(&self.db, id, Some(&sales_scope), None, &empty_duty, executor)
                    .await?;
            sales_ctx.validate(executor).await?;
            if visible {
                return Ok(true);
            }
        }
        if has_purchase {
            let (_, purchase_scope) =
                self.purchase_access().resolve(actor, &purchase_order_permissions::DETAIL, executor).await?;
            let visible =
                repo::exists_authorized(&self.db, id, None, Some(&purchase_scope), &duty, executor).await?;
            purchase_scope.validate(executor).await?;
            if visible {
                return Ok(false);
            }
        } else if !duty.is_empty()
            && repo::exists_authorized(&self.db, id, None, None, &duty, executor).await?
        {
            return Ok(false);
        }
        Err(Error::NotFound("销售退货处理单不存在或无权查看".into()))
    }

    /// 在独立读取阶段解析当前账号的精确仓库授权范围（仅当持有入仓验收权时生效）与明确指派的售后待办处理单范围。
    async fn resolve_return_duty_scope(
        &self,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<repo::ReturnDutyScope> {
        let mut authorized_warehouse_ids = Vec::new();
        let has_inspect = self
            .authorization
            .has_permission(actor, &returns::SALES_RETURN_SALES_RETURN_CASE_INSPECT, executor)
            .await?;
        if has_inspect
            && self
                .authorization
                .has_permission(actor, &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES, executor)
                .await?
        {
            let compiled = self
                .authorization
                .query(actor, &internal::INVENTORY_BALANCE_DETAIL_WAREHOUSES, executor)
                .await?;
            let mut pipeline = vec![doc! { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON } }];
            pipeline.extend_from_slice(compiled.stages());
            pipeline.push(doc! { "$project": { "_id": 0, "id": 1 } });
            let rows = aggregate::rows::<IdOnlyRow>(
                &self.db.collection::<IdOnlyRow>(<Database as WarehouseExt>::WAREHOUSES),
                pipeline,
                executor,
            )
            .await?;
            self.authorization.validate(&compiled, executor).await?;
            authorized_warehouse_ids = rows.into_iter().map(|row| row.id).collect();
        }

        let assigned_rows: Vec<WorkItemLinksRow> = mongo_ops::find_many(
            &self.db.collection::<WorkItemLinksRow>(<Database as WorkItemExt>::WORK_ITEMS),
            doc! {
                "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "owner_user_id": actor.id(),
                "$or": [
                    {
                        "work_item_type": {
                            "$in": [
                                WorkItemType::SalesReturnWarehouseInspection.as_str(),
                                WorkItemType::SalesReturnReshipExecution.as_str(),
                                WorkItemType::PurchaseDirectReturn.as_str(),
                                WorkItemType::PurchaseReturnArrange.as_str(),
                                WorkItemType::SalesReturnCustomerRefund.as_str(),
                                WorkItemType::SalesReturnRedInvoice.as_str(),
                            ]
                        }
                    },
                    {
                        "work_item_type": WorkItemType::DocumentApproval.as_str(),
                        "business_object_type": "sales_return_case",
                    }
                ]
            },
            FindOptions::builder()
                .projection(doc! {
                    "_id": 0,
                    "links": 1,
                    "work_item_type": 1,
                    "business_object_type": 1,
                    "business_object_id": 1,
                })
                .build(),
            executor,
        )
        .await?;
        let assigned_case_ids = collect_assigned_case_ids(assigned_rows);

        Ok(repo::ReturnDutyScope { authorized_warehouse_ids, assigned_case_ids })
    }
}

#[derive(Deserialize)]
struct IdOnlyRow {
    id: String,
}

#[derive(Deserialize)]
struct WorkItemLinksRow {
    #[serde(default)]
    links: Vec<WorkItemLinkItem>,
    #[serde(default)]
    work_item_type: String,
    #[serde(default)]
    business_object_type: String,
    #[serde(default)]
    business_object_id: String,
}

#[derive(Deserialize)]
struct WorkItemLinkItem {
    object_type: String,
    object_id: String,
}

fn collect_assigned_case_ids(rows: Vec<WorkItemLinksRow>) -> Vec<String> {
    let mut assigned_case_ids: Vec<String> = Vec::new();
    let mut seen_cases: HashSet<String> = HashSet::new();
    for row in rows {
        if row.work_item_type == WorkItemType::DocumentApproval.as_str()
            && row.business_object_type == "sales_return_case"
            && !row.business_object_id.trim().is_empty()
            && seen_cases.insert(row.business_object_id.clone())
        {
            assigned_case_ids.push(row.business_object_id);
        }
        for link in row.links {
            if link.object_type == "sales_return_case" && seen_cases.insert(link.object_id.clone()) {
                assigned_case_ids.push(link.object_id);
            }
        }
    }
    assigned_case_ids
}

fn assign_batch_siblings(
    views: &mut [SalesReturnCaseView],
    members: Vec<repo::BatchMember>,
    visible_sales: &HashSet<String>,
    authorized_members: &HashSet<String>,
) {
    let mut members_by_group = HashMap::<_, Vec<_>>::new();
    for member in members {
        if visible_sales.contains(&member.sales_order_id) || authorized_members.contains(&member.summary.id) {
            members_by_group
                .entry((member.application_batch_id, member.sales_order_id))
                .or_default()
                .push(member.summary);
        }
    }
    for view in views {
        if let Some(id) = &view.application_batch_id
            && let Some(members) = members_by_group.get(&(id.clone(), view.sales_order_id.clone()))
        {
            view.sibling_cases = members.iter().filter(|member| member.id != view.id).cloned().collect();
        }
    }
}

/// 批量为销售退货/异常处理单视图补齐销售单号、客户名称及逐行商品名称、规格与单位（零 N+1）。
pub async fn enrich_sales_return_case_views(
    db: &Database,
    views: &mut [SalesReturnCaseView],
    executor: &mut dyn Executor,
) -> Result<()> {
    if views.is_empty() {
        return Ok(());
    }
    let so_ids: Vec<SalesOrderId> = views
        .iter()
        .map(|view| view.sales_order_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .map(SalesOrderId::new)
        .collect();
    let orders = db.sales_orders().find_orders_by_ids(&so_ids, executor).await?;
    let mut order_by_id: HashMap<String, (String, String)> = HashMap::with_capacity(orders.len());
    let mut customer_ids: Vec<CustomerAccountId> = Vec::with_capacity(orders.len());
    let mut revision_ids: Vec<SalesOrderRevisionId> = Vec::new();
    for order in orders {
        customer_ids.push(order.customer_id.clone());
        if let Some(rev) = order.stable.current_revision_id.clone() {
            revision_ids.push(SalesOrderRevisionId::new(rev));
        }
        order_by_id.insert(order.base.id, (order.order_no, order.customer_id.to_string()));
    }
    let customer_names = load_customer_names_direct(db, &customer_ids, executor).await?;
    let line_meta = load_revision_line_meta(db, &revision_ids, executor).await?;
    apply_enriched_fields(views, &order_by_id, &customer_names, &line_meta);

    let purchase_ids =
        crate::support::dedup_ordered(views.iter().filter_map(|view| view.source_purchase_order_id.clone()));
    let purchase_orders = db
        .purchase_orders()
        .list_active_by_ids(&purchase_ids, executor)
        .await?
        .into_iter()
        .map(|order| (order.base.id.clone(), order))
        .collect();
    let summaries = load_purchase_source_summaries(db, purchase_orders, executor).await?;
    for view in views {
        if let Some(summary) = view.source_purchase_order_id.as_ref().and_then(|id| summaries.get(id)) {
            view.source_purchase_order_no = Some(summary.purchase_order_no.clone());
            view.source_supplier_name = summary.supplier_name.clone();
            view.source_procurement_owner_user_id = summary.owner_user_id.clone();
            view.source_procurement_owner_name = summary.owner_name.clone();
        }
    }
    Ok(())
}

type LineMeta = (String, Option<String>, Option<String>);

async fn load_revision_line_meta(
    db: &Database,
    revision_ids: &[SalesOrderRevisionId],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, LineMeta>> {
    let mut meta: HashMap<String, LineMeta> = HashMap::new();
    for rev_id in revision_ids {
        let rev_lines = db.sales_order_revision_lines().list_lines_by_revision(rev_id, executor).await?;
        for rev_line in rev_lines {
            meta.insert(
                rev_line.sales_order_line_id.to_string(),
                (rev_line.item_name_snapshot, rev_line.spec_snapshot, rev_line.unit_snapshot),
            );
        }
    }
    Ok(meta)
}

fn apply_enriched_fields(
    views: &mut [SalesReturnCaseView],
    order_by_id: &HashMap<String, (String, String)>,
    customer_names: &HashMap<String, String>,
    line_meta: &HashMap<String, LineMeta>,
) {
    for view in views {
        if let Some((order_no, customer_id)) = order_by_id.get(&view.sales_order_id) {
            view.sales_order_no = Some(order_no.clone());
            view.customer_id = Some(customer_id.clone());
            view.customer_name = customer_names.get(customer_id).cloned();
        }
        for line in &mut view.lines {
            if let Some((name, spec, unit)) = line_meta.get(&line.sales_order_line_id) {
                line.product_name = Some(name.clone());
                line.specification = spec.clone();
                line.unit = unit.clone();
            }
        }
    }
}

/// 解析仓库退货入仓验收 / 补发 / 采购退货出库任务的责任人（`owner_user_id`, `warehouse_id`）。
pub async fn resolve_warehouse_handler(
    db: &Database,
    warehouse_id: Option<&str>,
    inbound: bool,
    executor: &mut dyn Executor,
) -> Result<Option<(String, String)>> {
    let op = if inbound {
        WarehouseFulfillmentOperation::Receipt
    } else {
        WarehouseFulfillmentOperation::WarehouseShip
    };
    if let Some(wh_id) = warehouse_id.map(str::trim).filter(|id| !id.is_empty()) {
        if let Some(wh) = db.warehouses().find_by_id(wh_id, executor).await?
            && let Ok(handler) = wh.fulfillment_handler(op)
        {
            return Ok(Some((handler.to_string(), wh.base.id)));
        }
        return Ok(None);
    }
    for wh in db.warehouses().list_active(executor).await? {
        if let Ok(handler) = wh.fulfillment_handler(op) {
            return Ok(Some((handler.to_string(), wh.base.id)));
        }
    }
    Ok(None)
}

async fn load_customer_names_direct(
    db: &Database,
    customer_ids: &[CustomerAccountId],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, String>> {
    if customer_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let unique: Vec<CustomerAccountId> =
        customer_ids.iter().cloned().collect::<HashSet<_>>().into_iter().collect();
    let customers = db.customer_accounts().find_accounts_by_ids(&unique, executor).await?;
    let party_ids: Vec<erp_core::ids::PartyId> = customers.iter().map(|c| c.party_id.clone()).collect();
    let name_by_party = db.party().current_legal_names_by_party_ids(&party_ids, executor).await?;
    Ok(customers
        .into_iter()
        .filter_map(|c| name_by_party.get(c.party_id.as_ref()).cloned().map(|name| (c.base.id, name)))
        .collect())
}

async fn validate_return_read_scopes(
    sales_ctx: Option<&crate::sales_center::access::SalesReadContext>,
    purchase_scope: Option<&PurchaseReadScope>,
    executor: &mut dyn Executor,
) -> Result<()> {
    if let Some(ctx) = sales_ctx {
        ctx.validate(executor).await?;
    }
    if let Some(scope) = purchase_scope {
        scope.validate(executor).await?;
    }
    Ok(())
}

fn build_sales_return_filter(params: &SalesReturnCaseListParams) -> Result<SalesReturnCaseFilter> {
    let (sort_by, sort_dir) = normalize_sort(&params.sort_by, &params.sort_dir, SALES_RETURN_SORT_FIELDS)?;
    Ok(SalesReturnCaseFilter {
        return_no: normalized_text(params.return_no.as_deref()),
        sales_order_id: params.sales_order_id.clone(),
        customer_id: params.customer_id.clone(),
        case_type: params.case_type,
        resolution_mode: params.resolution_mode,
        return_route: params.return_route,
        status: params.status,
        page: page_or_default(params.page),
        page_size: page_size_or_default(params.page_size),
        sort_by: Some(sort_by.to_string()),
        sort_ascending: matches!(sort_dir, SortDir::Asc),
    })
}

fn map_return_lines(lines: Vec<SalesReturnLine>) -> Vec<SalesReturnLineView> {
    lines
        .into_iter()
        .map(|line| {
            let unqualified_quantity = line.unqualified_quantity();
            let remaining_receive_quantity = line.remaining_receive_quantity();
            let remaining_reship_quantity = line.remaining_reship_quantity();
            SalesReturnLineView {
                id: line.base.id,
                sales_order_line_id: line.sales_order_line_id.to_string(),
                product_name: None,
                specification: None,
                unit: None,
                source_fulfillment_fact_type: line.source_fulfillment_fact_type,
                source_fulfillment_line_id: line.source_fulfillment_line_id,
                source_delivery_id: line.source_delivery_id,
                requested_quantity: line.requested_quantity,
                received_quantity: line.received_quantity,
                quality_result: line.quality_result.map(|r| r.as_str().to_string()),
                restockable_quantity: line.restockable_quantity,
                unqualified_quantity,
                remaining_receive_quantity,
                warehouse_id: line.warehouse_id.map(|id| id.to_string()),
                reshipped_quantity: line.reshipped_quantity,
                remaining_reship_quantity,
                unit_price_gross: None,
                return_gross_amount: None,
                reference_unit_price_gross: line.reference_unit_price_gross,
                line_credit_amount: line.line_credit_amount,
            }
        })
        .collect()
}

fn sales_return_row_view(row: SalesReturnCaseRow, lines: Vec<SalesReturnLine>) -> SalesReturnCaseView {
    SalesReturnCaseView {
        id: row.id,
        return_no: row.return_no,
        sales_order_id: row.sales_order_id,
        sales_order_no: None,
        customer_id: None,
        customer_name: None,
        can_view_sales_order: false,
        source_purchase_order_id: row.source_purchase_order_id,
        source_purchase_order_no: None,
        source_supplier_name: None,
        source_procurement_owner_user_id: None,
        source_procurement_owner_name: None,
        application_batch_id: row.application_batch_id,
        supplier_recovery_waived_at: row.supplier_recovery_waived_at,
        supplier_recovery_waived_by: row.supplier_recovery_waived_by,
        supplier_recovery_waived_note: row.supplier_recovery_waived_note,
        procurement_return_reason: row.procurement_return_reason,
        sibling_cases: Vec::new(),
        acceptance_id: row.acceptance_id,
        case_type: row.case_type,
        resolution_mode: row.resolution_mode,
        reason: row.reason,
        discovered_at: erp_core::common::time::Instant::from_unix_secs(row.discovered_at as i64),
        return_route: row.return_route,
        evidence_attachment_ids: row.evidence_attachment_ids,
        void_reason: row.void_reason,
        inspection_note: row.inspection_note,
        completion_note: row.completion_note,
        status: row.stable.status(),
        approval_subject_version: row.approval_subject_version,
        credit_amount: row.credit_amount,
        credit_posted_amount: row.credit_posted_amount,
        credit_posted_at: row.credit_posted_at,
        credit_posted_adjustment_reason: row.credit_posted_adjustment_reason,
        keep_in_warehouse_confirmed_at: row.keep_in_warehouse_confirmed_at,
        keep_in_warehouse_confirmed_by: row.keep_in_warehouse_confirmed_by,
        keep_in_warehouse_note: row.keep_in_warehouse_note,
        amount_adjustment_reason: row.amount_adjustment_reason,
        version: row.version,
        created_at: row.created_at,
        expected_return_gross: None,
        lines: map_return_lines(lines),
    }
}

fn sales_return_entity_view(case: SalesReturnCase, lines: Vec<SalesReturnLine>) -> SalesReturnCaseView {
    let source_purchase_order_id = case.source_purchase_order_id().map(ToString::to_string);
    SalesReturnCaseView {
        id: case.base.id,
        return_no: case.return_no,
        sales_order_id: case.sales_order_id.to_string(),
        sales_order_no: None,
        customer_id: None,
        customer_name: None,
        can_view_sales_order: false,
        source_purchase_order_id,
        source_purchase_order_no: None,
        source_supplier_name: None,
        source_procurement_owner_user_id: None,
        source_procurement_owner_name: None,
        application_batch_id: case.application_batch_id,
        supplier_recovery_waived_at: case.supplier_recovery_waived_at,
        supplier_recovery_waived_by: case.supplier_recovery_waived_by,
        supplier_recovery_waived_note: case.supplier_recovery_waived_note,
        procurement_return_reason: case.procurement_return_reason,
        sibling_cases: Vec::new(),
        acceptance_id: case.acceptance_id.map(|id| id.to_string()),
        case_type: case.case_type,
        resolution_mode: case.resolution_mode,
        reason: case.reason,
        discovered_at: case.discovered_at,
        return_route: case.return_route,
        evidence_attachment_ids: case.evidence_attachment_ids.into_iter().map(|id| id.to_string()).collect(),
        void_reason: case.void_reason,
        inspection_note: case.inspection_note,
        completion_note: case.completion_note,
        status: case.stable.status(),
        approval_subject_version: case.approval_subject_version,
        credit_amount: case.credit_amount,
        credit_posted_amount: case.credit_posted_amount,
        credit_posted_at: case.credit_posted_at,
        credit_posted_adjustment_reason: case.credit_posted_adjustment_reason,
        keep_in_warehouse_confirmed_at: case.keep_in_warehouse_confirmed_at,
        keep_in_warehouse_confirmed_by: case.keep_in_warehouse_confirmed_by,
        keep_in_warehouse_note: case.keep_in_warehouse_note,
        amount_adjustment_reason: case.amount_adjustment_reason,
        version: case.base.version,
        created_at: case.base.created_at,
        expected_return_gross: None,
        lines: map_return_lines(lines),
    }
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnCaseData};

    use super::*;

    fn sample_view(id: &str, sales_order_id: &str, batch_id: Option<&str>, can_view: bool) -> SalesReturnCaseView {
        let mut case = SalesReturnCase::new(
            SalesReturnCaseId::new(id),
            SalesReturnCaseData {
                return_no: format!("SR-{id}"),
                sales_order_id: SalesOrderId::new(sales_order_id),
                acceptance_id: None,
                case_type: CaseType::Return,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "质量问题".into(),
                discovered_at: Instant::from_unix_secs(1_700_000_000),
                return_route: ReturnRoute::NoPhysicalReturn,
                evidence_attachment_ids: Vec::new(),
            },
            "seller",
        )
        .unwrap();
        case.application_batch_id = batch_id.map(str::to_owned);
        let mut view = sales_return_entity_view(case, Vec::new());
        view.can_view_sales_order = can_view;
        view
    }

    fn batch_member(
        id: &str,
        sales_order_id: &str,
        batch_id: &str,
        po: Option<&str>,
    ) -> repo::BatchMember {
        repo::BatchMember {
            sales_order_id: sales_order_id.into(),
            application_batch_id: batch_id.into(),
            summary: SalesReturnSiblingCaseSummary {
                id: id.into(),
                return_no: format!("SR-{id}"),
                status: erp_returns::entity::returns::SalesReturnCaseStatus::InApproval,
                source_purchase_order_id: po.map(str::to_owned),
            },
        }
    }

    #[test]
    fn assign_batch_siblings_respects_sales_order_visibility_and_authorized_members() {
        let make_members = || {
            vec![
                batch_member("a", "so-1", "SRB-1", Some("po-1")),
                batch_member("b", "so-1", "SRB-1", Some("po-2")),
                batch_member("d", "so-1", "SRB-1", None),
                batch_member("e", "so-1", "SRB-2", Some("po-1")),
                batch_member("c", "so-2", "SRB-1", Some("po-1")),
            ]
        };

        let mut visible_views = vec![sample_view("a", "so-1", Some("SRB-1"), true)];
        let visible_sales = HashSet::from(["so-1".to_string()]);
        assign_batch_siblings(&mut visible_views, make_members(), &visible_sales, &HashSet::new());
        let ids: Vec<_> = visible_views[0].sibling_cases.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["b", "d"]);

        let mut restricted_views = vec![sample_view("a", "so-1", Some("SRB-1"), false)];
        let authorized_members = HashSet::from(["d".to_string()]);
        assign_batch_siblings(&mut restricted_views, make_members(), &HashSet::new(), &authorized_members);
        let restricted_ids: Vec<_> =
            restricted_views[0].sibling_cases.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(restricted_ids, vec!["d"]);
    }

    #[test]
    fn collect_assigned_case_ids_extracts_document_approval_and_dedupes_with_links() {
        let rows = vec![
            WorkItemLinksRow {
                links: Vec::new(),
                work_item_type: WorkItemType::DocumentApproval.as_str().into(),
                business_object_type: "sales_return_case".into(),
                business_object_id: "case-approval-1".into(),
            },
            WorkItemLinksRow {
                links: Vec::new(),
                work_item_type: WorkItemType::DocumentApproval.as_str().into(),
                business_object_type: "purchase_order".into(),
                business_object_id: "po-other".into(),
            },
            WorkItemLinksRow {
                links: vec![
                    WorkItemLinkItem {
                        object_type: "sales_return_case".into(),
                        object_id: "case-approval-1".into(),
                    },
                    WorkItemLinkItem {
                        object_type: "sales_return_case".into(),
                        object_id: "case-link-2".into(),
                    },
                    WorkItemLinkItem {
                        object_type: "sales_order".into(),
                        object_id: "so-ignored".into(),
                    },
                ],
                work_item_type: WorkItemType::PurchaseReturnArrange.as_str().into(),
                business_object_type: "purchase_order".into(),
                business_object_id: "po-1".into(),
            },
        ];

        let ids = collect_assigned_case_ids(rows);
        assert_eq!(ids, vec!["case-approval-1", "case-link-2"]);
    }
}
