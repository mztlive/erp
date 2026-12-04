//! 应收子账范围查询。

use application_core::AuditActor;
use erp_core::common::time::{BusinessDate, Instant};
use erp_core::ids::CustomerAccountId;
use erp_core::money::Amount;
use erp_customer::CustomerAccess;
use erp_finance::dto::receivable::ReceivableAccountListParams;
use erp_finance::entity::receivable::ReceivableAccount;
use erp_finance::repository::prelude::*;
use erp_finance::repository::{CustomerCenterReceivableRow, ReceivableExt};
use erp_permissions::{customer as customer_permissions, receivable as receivable_permissions};
use persistence_core::{Executor, Transactional};
use serde::Serialize;
use validator::Validate;

use super::SalesSourceFact;
use super::authorization::*;
use super::rows::*;
use crate::{Error, Result};

mod facts;
mod list;

use list::{receivable_page_rows, receivable_summary};

/// 客户中心应收跨账户汇总。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CustomerCenterReceivableView {
    pub receivable_balance: Amount,
    pub overdue_amount: Amount,
    pub open_invoiceable_total: Amount,
    pub earliest_overdue_date: Option<BusinessDate>,
    pub projected_at: Instant,
}

/// M07 应收子账范围查询：负责销售与登记经办人分别查询，同一事务内解析与取数。
impl FundsAccess {
    /// 展示客户中心应收指标时，先在同一事务确认客户可读，再按财务来源范围汇总余额、逾期、可开票金额和最早逾期日。
    ///
    /// # 参数
    /// * `customer_id` - 客户 ID
    /// * `actor` - 同一读取事务内重验客户及应收来源范围的操作人
    ///
    /// # 返回
    /// 返回跨应收账户的余额、逾期金额、可开票合计和最早逾期日。
    ///
    /// # 错误
    /// 客户不存在或聚合读取失败时返回错误。
    ///
    /// # 关键业务约束
    /// 客户对象 `customer:detail` 与应收 `receivable_account:list` 缺一不可；
    /// 只汇总 FundsAccess 证明属于允许来源的应收子账。
    pub async fn customer_receivable(
        &self,
        customers: CustomerAccess,
        customer_id: &str,
        actor: &AuditActor,
    ) -> Result<CustomerCenterReceivableView> {
        let this = self.clone();
        let actor = actor.clone();
        let customer_id = customer_id.to_string();
        let row = self
            .db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    customers
                        .require_with(actor.clone(), &customer_permissions::DETAIL, &customer_id, executor)
                        .await?;
                    this.customer_receivable_summary(&customer_id, &actor, executor).await
                })
            })
            .await?;

        Ok(CustomerCenterReceivableView {
            receivable_balance: row.receivable_balance,
            overdue_amount: row.overdue_amount,
            open_invoiceable_total: row.open_invoiceable_total,
            earliest_overdue_date: row.earliest_overdue_date,
            projected_at: Instant::now(),
        })
    }

    /// 生成应收子账视图时，在同一事务按正式应收来源范围读取客户汇总。
    ///
    /// # 参数
    /// * `customer_id` - 已证明可读的客户
    /// * `executor` - 客户资料与资金授权共用的执行器
    ///
    /// # 返回
    /// 仅汇总当前资金动作允许读取的子账。
    ///
    /// # 错误
    /// 授权、查询超限或汇总读取失败时返回错误。
    pub async fn customer_receivable_summary(
        &self,
        customer_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<CustomerCenterReceivableRow> {
        let (_, authorization) = self.resolve(actor, &receivable_permissions::ACCOUNT_LIST, executor).await?;

        let params = ReceivableAccountListParams {
            customer_id: Some(CustomerAccountId::new(customer_id)),
            ..Default::default()
        };
        let query = params.normalized()?;
        let condition = self.receivable_condition(&query, executor).await?;
        let snapshot =
            self.receivable_database_snapshot(&query, &authorization, &condition, false, executor).await?;
        let _ = snapshot.version(&authorization)?;

        let ids = snapshot.versions.into_iter().map(|row| row.id).collect::<Vec<_>>();
        let result = self
            .db
            .receivable_accounts()
            .customer_center_receivable(customer_id, &ids, BusinessDate::today(), executor)
            .await?;

        authorization.deliver(executor).await?;
        Ok(result)
    }

    /// 处理应收子账时，分页查询应收往来子账范围行。
    ///
    /// # 参数
    /// * `params` - 列表请求，含筛选、分页与回传的范围版本。
    ///
    /// # 返回
    /// 最终授权子账页及同口径汇总。
    ///
    /// # 错误
    /// 参数校验、范围版本、授权或读取失败时返回对应错误。
    pub async fn receivable_account_list_scoped(
        &self,
        params: &erp_finance::dto::receivable::ReceivableAccountListParams,
        actor: &AuditActor,
    ) -> Result<FundsScopedPage<ScopedReceivableAccountRow>> {
        params.validate()?;
        let query = params.normalized().map_err(Error::from)?;
        ensure_page(query.paging.page, params.scope_version.as_deref())?;

        let snapshot =
            self.checked_receivable_accounts(params, &query, actor, params.scope_version.as_deref()).await?;
        Ok(snapshot)
    }

    /// 调用此入口时，独立详情重新解析应收子账详情动作；不可见与不存在统一为 NotFound。
    ///
    /// # 参数
    /// * `id` - 应收往来子账主键。
    ///
    /// # 返回
    /// 当前详情动作允许的子账行，并补上名称与分录。
    ///
    /// # 错误
    /// 授权或读取失败时返回对应错误；子账或来源销售单不存在，或责任不允许时返回 `NotFound`。
    pub async fn receivable_account_detail_scoped(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<FundsScopedResult<ScopedReceivableAccountRow>> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_string();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.load_receivable_detail(&id, &actor, executor).await })
            })
            .await
    }

    // 读取应收子账时，在调用方事务内读取授权后的应收详情。
    async fn load_receivable_detail(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<FundsScopedResult<ScopedReceivableAccountRow>> {
        let (_access, authorization) =
            self.resolve(actor, &receivable_permissions::ACCOUNT_DETAIL, executor).await?;
        self.require_visible_root(&authorization, id, executor).await?;

        let account = self
            .db
            .receivable_accounts()
            .find_by_id(id, executor)
            .await
            .map_err(Error::from)?
            .ok_or_else(crate::errors::receivable_account_not_found)?;

        let order = authorization
            .sales_scope()?
            .sales_fact(&self.db, account.sales_order_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::receivable_sales_order_not_accessible)?;
        let facts = FundsLinkedFacts {
            owner_user_id: Some(order.owner_user_id.clone()),
            business_org_unit_id: Some(order.business_org_unit_id.clone()),
            operator_user_ids: vec![account.stable.created_by.clone()],
            secondary_operator_user_ids: Vec::new(),
            linked_document_id: order.id.clone(),
            linked_document_version: order.version,
        };

        let mut row = self.receivable_detail_row(&account, &order, executor).await?;
        self.finish_receivable_display(std::slice::from_mut(&mut row), executor).await?;
        let parts = vec![facts.version_part()];
        let version = scope_version(&authorization.context, &parts);

        authorization.deliver(executor).await?;
        Ok(FundsScopedResult {
            data: row,
            scope_version: version,
            as_of: authorization.context.as_of.as_utc().to_rfc3339(),
            empty_reason: None,
            scope_summary: "应收子账继承所属销售来源边界",
            ownership_basis: "current_sales_owner_and_register_operator",
        })
    }

    // 生成应收子账视图时，由已经过来源授权的子账组装完整财务视图。
    async fn receivable_detail_row(
        &self,
        account: &ReceivableAccount,
        order: &SalesSourceFact,
        executor: &mut dyn Executor,
    ) -> Result<ScopedReceivableAccountRow> {
        let whole = true;
        let visible = self.receivable_visible_share(&account.base.id, executor).await?;
        let row = ScopedReceivableAccountRow {
            id: account.base.id.clone(),
            sales_order_id: account.sales_order_id.to_string(),
            sales_order_no: order.document_no.clone(),
            account_seq: account.account_seq,
            status: account.stable.status(),
            created_at: account.base.created_at,
            version: account.base.version,
            customer_id: account.customer_id.to_string(),
            customer_name: None,
            counterparty_party_id: account.counterparty_party_id.to_string(),
            counterparty_party_name: None,
            visible_settled_share: visible,
            gross_total: whole_amount(whole, account.gross_total),
            settled_total: whole_amount(whole, account.settled_total),
            open_total: whole_amount(whole, account.open_total),
            over_settled_total: whole_amount(whole, account.over_settled_total),
            invoiceable_total: whole_amount(whole, account.invoiceable_total),
            invoiced_total: whole_amount(whole, account.invoiced_total),
            open_invoiceable_total: whole_amount(whole, account.open_invoiceable_total),
            over_invoiced_total: whole_amount(whole, account.over_invoiced_total),
            permission_limited: !whole,
            sales_owner_user_id: Some(order.owner_user_id.clone()),
            business_org_unit_id: Some(order.business_org_unit_id.clone()),
            entries: Vec::new(),
        };
        Ok(row)
    }

    // 交付应收子账前重新读取授权及完整候选事实版本；比对发现变化时拒绝原结果。
    //
    // 调用参数：
    // * `expected` - 调用方回传的范围版本；首页可为 `None`。
    //
    // 两次版本一致时返回第一次子账页。
    //
    // 首次版本失配或复核版本变化时返回范围变化冲突错误；授权或读取失败时返回对应错误。
    pub(super) async fn checked_receivable_accounts(
        &self,
        params: &erp_finance::dto::receivable::ReceivableAccountListParams,
        query: &erp_finance::dto::receivable::ReceivableAccountListQuery,
        actor: &AuditActor,
        expected: Option<&str>,
    ) -> Result<FundsScopedPage<ScopedReceivableAccountRow>> {
        checked_revalidated(
            expected,
            || self.snapshot_receivable_accounts(params, query, actor),
            || self.revalidate_receivable_accounts(query, actor),
        )
        .await
    }

    // 读取应收子账事实时，将身份解析与业务查询放在调用方同一事务中，不复用缓存的授权结论。
    //
    // 同一事务内形成的授权子账页。
    //
    // 事务、授权或读取失败时返回对应错误。
    pub(super) async fn snapshot_receivable_accounts(
        &self,
        params: &erp_finance::dto::receivable::ReceivableAccountListParams,
        query: &erp_finance::dto::receivable::ReceivableAccountListQuery,
        actor: &AuditActor,
    ) -> Result<FundsScopedPage<ScopedReceivableAccountRow>> {
        let this = self.clone();
        let params = params.clone();
        let query = query.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(
                    async move { this.load_receivable_accounts(&params, &query, &actor, executor).await },
                )
            })
            .await
    }

    // 读取应收子账时，来源授权和业务条件进入数据库，再按最终匹配结果分页与计数。
    //
    // 调用参数：
    // * `params` - 原始列表请求，用于比对范围版本。
    //
    // 无可见范围时返回空页；否则返回数据库分页、计数与同口径汇总。
    //
    // 授权、组织展开、聚合、版本不一致或核销事实读取失败时返回对应错误。
    pub(super) async fn load_receivable_accounts(
        &self,
        params: &erp_finance::dto::receivable::ReceivableAccountListParams,
        query: &erp_finance::dto::receivable::ReceivableAccountListQuery,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<FundsScopedPage<ScopedReceivableAccountRow>> {
        let (_access, authorization) =
            self.resolve(actor, &receivable_permissions::ACCOUNT_LIST, executor).await?;

        let condition = self.receivable_condition(query, executor).await?;
        let snapshot =
            self.receivable_database_snapshot(query, &authorization, &condition, true, executor).await?;
        let version = snapshot.version(&authorization)?;
        ensure_version(params.scope_version.as_deref(), &version)?;

        let ids = snapshot.summary.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let display_ids = snapshot.items.iter().map(|item| item.row.id.clone()).collect();
        let mut facts = self.receivable_facts(&ids, &display_ids, executor).await?;
        let mut items = receivable_page_rows(&snapshot.items, &mut facts);
        self.finish_receivable_names(&mut items, executor).await?;
        self.attach_receipt_capacity(&mut items, executor).await?;
        let summary = receivable_summary(&snapshot.summary, &facts, &version)?;

        authorization.deliver(executor).await?;
        Ok(FundsScopedPage {
            items,
            total: snapshot.total(),
            summary,
            page: query.paging.page,
            page_size: query.paging.page_size,
            scope_version: version,
            as_of: authorization.context.as_of.as_utc().to_rfc3339(),
            empty_reason: None,
            scope_summary: "应收子账继承所属销售来源边界",
            ownership_basis: "current_sales_owner_and_register_operator",
        })
    }

    // 交付应收子账结果前，独立新事务重读动作、授权和完整匹配版本，不再生成页面或金额汇总。
    async fn revalidate_receivable_accounts(
        &self,
        query: &erp_finance::dto::receivable::ReceivableAccountListQuery,
        actor: &AuditActor,
    ) -> Result<String> {
        let this = self.clone();
        let query = query.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (_, authorization) =
                        this.resolve(&actor, &receivable_permissions::ACCOUNT_LIST, executor).await?;
                    let condition = this.receivable_condition(&query, executor).await?;
                    let version = this
                        .receivable_database_snapshot(&query, &authorization, &condition, false, executor)
                        .await?
                        .version(&authorization)?;
                    authorization.deliver(executor).await?;
                    Ok(version)
                })
            })
            .await
    }

    // 处理应收子账时，计算子账获授权核销份额；未分配与未授权份额不计入，禁止差额推导。
    //
    // 调用参数：
    // * `account_id` - 应收子账主键。
    //
    // 该子账已装载的净核销额；没有分录或分配时为零。
    //
    // 分录或核销分配读取失败时返回对应错误。
    pub(super) async fn receivable_visible_share(
        &self,
        account_id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Amount> {
        let facts = self.receivable_facts(&[account_id.to_string()], &Default::default(), executor).await?;
        Ok(facts.share(account_id))
    }
}
