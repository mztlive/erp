//! 供应商付款范围查询与金额裁剪。

use std::collections::{BTreeSet, HashMap};

use application_core::AuditActor;
use erp_core::money::Amount;
use erp_finance::dto::payable::SupplierPaymentListQuery;
use erp_finance::repository::keyword::FinanceSearchTarget;
use erp_finance::repository::prelude::*;
use erp_finance::repository::{PayableExt, SupplierPaymentFilter, SupplierPaymentRow};
use erp_permissions::payable as payable_permissions;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::authorization::*;
use super::linked::{linked_order_tuples, organization_condition};
use super::receipt::matched_orders;
use super::repository::{flow, payment as payment_repository};
use super::rows::*;
use crate::finance::search::keyword_ids;
use crate::{Error, Result};

impl FundsAccess {
    /// 读取供应商付款时，在调用方执行器内验证付款整单读取资格，供整单附件交付前后复核。
    ///
    /// # 参数
    /// * `id` - 供应商付款主键。
    /// * `executor` - 调用方执行器，不另开事务。
    ///
    /// # 返回
    /// 返回付款版本及当前授权、主单和全部实际来源版本指纹。
    ///
    /// # 错误
    /// 不存在、部分可见或损坏来源统一返回 NotFound；资格和读取失败保留错误。
    ///
    /// # 关键业务约束
    /// 财务整账职责及全部实际来源可见共同构成完整资格；不装配金额或分配 DTO。
    pub async fn supplier_payment_full_read_qualification(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<(u64, String)> {
        let (_, authorization) = self
            .resolve_with_purchase(actor, &payable_permissions::SUPPLIER_PAYMENT_DETAIL, executor)
            .await?;
        let result =
            payment_repository::full_read_qualification(&self.db, id, &authorization, executor).await?;
        authorization.deliver(executor).await?;
        Ok(result)
    }

    /// 调用此入口时，分页查询供应商付款范围行：采购负责人与付款经办人分别查询。
    ///
    /// # 参数
    /// * `params` - 供应商付款列表请求。
    ///
    /// # 返回
    /// 最终授权付款页及同口径汇总。
    ///
    /// # 错误
    /// 参数校验、范围版本、授权或读取失败时返回对应错误。
    pub async fn supplier_payment_list_scoped(
        &self,
        params: &erp_finance::dto::payable::SupplierPaymentListParams,
        actor: &AuditActor,
    ) -> Result<FundsScopedPage<ScopedSupplierPaymentRow>> {
        params.validate()?;
        let query = params.normalized().map_err(Error::from)?;
        ensure_page(query.paging.page, params.scope_version.as_deref())?;

        let snapshot =
            self.checked_supplier_payments(params, &query, actor, params.scope_version.as_deref()).await?;
        Ok(snapshot)
    }

    /// 处理供应商付款时，独立详情重新解析付款详情动作；不可见与不存在统一为 NotFound。
    ///
    /// # 参数
    /// * `id` - 供应商付款主键。
    ///
    /// # 返回
    /// 当前详情动作允许的付款行。
    ///
    /// # 错误
    /// 授权或读取失败时返回对应错误；付款不存在、来源缺失或没有任何可见份额时返回 `NotFound`。
    pub async fn supplier_payment_detail_scoped(
        &self,
        id: &str,
        actor: &AuditActor,
    ) -> Result<FundsScopedResult<ScopedSupplierPaymentRow>> {
        let this = self.clone();
        let actor = actor.clone();
        let id = id.to_string();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.load_supplier_payment_detail(&id, &actor, executor, true).await })
            })
            .await
    }

    // 交付供应商付款前重新读取授权及完整候选事实版本；比对发现变化时拒绝原结果。
    //
    // 调用参数：
    // * `expected` - 调用方回传的范围版本；首页可为 `None`。
    //
    // 两次版本一致时返回第一次付款页。
    //
    // 首次版本失配或复核版本变化时返回范围变化冲突错误；授权或读取失败时返回对应错误。
    pub(super) async fn checked_supplier_payments(
        &self,
        params: &erp_finance::dto::payable::SupplierPaymentListParams,
        query: &erp_finance::dto::payable::SupplierPaymentListQuery,
        actor: &AuditActor,
        expected: Option<&str>,
    ) -> Result<FundsScopedPage<ScopedSupplierPaymentRow>> {
        checked_revalidated(
            expected,
            || self.snapshot_supplier_payments(params, query, actor),
            || self.revalidate_supplier_payments(query, actor),
        )
        .await
    }

    // 读取供应商付款事实时，将身份解析与业务查询放在调用方同一事务中，不复用缓存的授权结论。
    //
    // 同一事务内形成的授权付款页。
    //
    // 事务、授权或读取失败时返回对应错误。
    pub(super) async fn snapshot_supplier_payments(
        &self,
        params: &erp_finance::dto::payable::SupplierPaymentListParams,
        query: &erp_finance::dto::payable::SupplierPaymentListQuery,
        actor: &AuditActor,
    ) -> Result<FundsScopedPage<ScopedSupplierPaymentRow>> {
        let this = self.clone();
        let params = params.clone();
        let query = query.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { this.load_supplier_payments(&params, &query, &actor, executor).await })
            })
            .await
    }

    // 读取供应商付款时，最终来源份额授权与业务条件在数据库形成后分页，页外只返回窄摘要和版本。
    //
    // 调用参数：
    // * `params` - 原始列表请求，用于比对范围版本。
    //
    // 无可见范围时返回空页；否则返回数据库分页、计数与同口径汇总。
    //
    // 授权、聚合、计数超限、版本不一致或当前页裁剪不一致时返回对应错误。
    pub(super) async fn load_supplier_payments(
        &self,
        params: &erp_finance::dto::payable::SupplierPaymentListParams,
        query: &SupplierPaymentListQuery,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<FundsScopedPage<ScopedSupplierPaymentRow>> {
        let (_, authorization) =
            self.resolve_with_purchase(actor, &payable_permissions::SUPPLIER_PAYMENT_LIST, executor).await?;

        let condition = self.payment_condition(query, executor).await?;
        let filter = self.payment_filter(query, executor).await?;
        let snapshot =
            payment_repository::page(&self.db, query, &filter, &authorization, &condition, executor).await?;

        let total = snapshot.count()?;
        let version = flow::version(&authorization.context.scope_version, &snapshot.versions);
        ensure_version(params.scope_version.as_deref(), &version)
            .map_err(|_| Error::data_scope_requires_refresh())?;

        let summary = flow::summary(&snapshot.summary, &version)?;
        let whole_ids = snapshot
            .versions
            .iter()
            .zip(&snapshot.summary)
            .filter(|(_, summary)| summary.whole)
            .map(|(version, _)| version.id.clone())
            .collect::<BTreeSet<_>>();
        let items = self.payment_page(snapshot.items, &snapshot.versions, &whole_ids, executor).await?;

        authorization.deliver(executor).await?;
        Ok(FundsScopedPage {
            items,
            total,
            summary,
            page: query.paging.page,
            page_size: query.paging.page_size,
            scope_version: version,
            as_of: authorization.context.as_of.as_utc().to_rfc3339(),
            empty_reason: None,
            scope_summary: "付款按核销关联采购或结算来源授权；整单另需财务整账职责及全部来源可见",
            ownership_basis: "linked_purchase_owner_and_payment_operator",
        })
    }

    // 应用供应商付款筛选时，关键词与主表条件保持既有合同，关联负责人和组织在最终聚合筛选。
    async fn payment_filter(
        &self,
        query: &SupplierPaymentListQuery,
        executor: &mut dyn Executor,
    ) -> Result<SupplierPaymentFilter> {
        Ok(SupplierPaymentFilter {
            keyword_ids: keyword_ids(&self.db, query.q.as_deref(), FinanceSearchTarget::Payment, executor)
                .await?,
            payment_no: query.payment_no.clone(),
            supplier_id: query.supplier_id.clone(),
            status: query.status,
            ..Default::default()
        })
    }

    // 交付供应商付款结果前，新事务只返回完整候选责任版本，不复算第二份金额汇总和页面。
    async fn revalidate_supplier_payments(
        &self,
        query: &SupplierPaymentListQuery,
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
                    let (_, authorization) = this
                        .resolve_with_purchase(&actor, &payable_permissions::SUPPLIER_PAYMENT_LIST, executor)
                        .await?;

                    let condition = this.payment_condition(&query, executor).await?;
                    let filter = this.payment_filter(&query, executor).await?;
                    let versions = payment_repository::versions(
                        &this.db,
                        &query,
                        &filter,
                        &authorization,
                        &condition,
                        executor,
                    )
                    .await?;
                    if u64::try_from(versions.len()).unwrap_or(u64::MAX) >= flow::FLOW_LIMIT {
                        return Err(crate::errors::supplier_payment_query_limit());
                    }

                    authorization.deliver(executor).await?;
                    Ok(flow::version(&authorization.context.scope_version, &versions))
                })
            })
            .await
    }

    // 处理供应商付款时，仅当前页读取完整分配，复用正式金额裁剪规则和同拍匹配来源。
    async fn payment_page(
        &self,
        rows: Vec<SupplierPaymentRow>,
        versions: &[flow::FlowVersion],
        whole_ids: &BTreeSet<String>,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ScopedSupplierPaymentRow>> {
        let ids = rows.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let links = self.payment_matched_links(&ids, executor).await?;
        let source_ids = links.values().flatten().filter_map(|link| link.order.clone()).collect::<Vec<_>>();
        let facts = self.purchase_fact_map(&source_ids, executor).await?;

        let allowed =
            versions.iter().flat_map(|row| row.sources.iter().map(|source| source.id.clone())).collect();
        let expected = rows.len();
        let decided = decide_payment_rows(rows, &links, &facts, &allowed, whole_ids);
        if decided.len() != expected {
            return Err(crate::errors::payment_source_scope_projection_mismatch());
        }
        let mut items = payment_page_items(&decided, &links, whole_ids);
        let supplier_ids = items.iter().map(|item| item.supplier_id.clone()).collect::<Vec<_>>();
        let names = self.supplier_legal_names(&supplier_ids, executor).await?;
        for item in &mut items {
            item.supplier_name = names.get(&item.supplier_id).cloned();
        }
        Ok(items)
    }

    // 应用供应商付款筛选时，付款关联筛选条件：采购负责人、付款经办人与组织分别精确匹配。
    //
    // 调用参数：
    // * `query` - 已规范化的付款列表查询。
    //
    // 采购负责人、付款经办人与展开组织的精确条件。
    //
    // 组织展开失败时返回对应错误。
    pub(super) async fn payment_condition(
        &self,
        query: &erp_finance::dto::payable::SupplierPaymentListQuery,
        executor: &mut dyn Executor,
    ) -> Result<FundsLinkedCondition> {
        let org_unit_ids = organization_condition(
            self.scope.as_ref(),
            query.org_unit_ids.as_ref(),
            query.include_descendants,
            executor,
        )
        .await?;
        Ok(FundsLinkedCondition {
            owner_user_ids: query.procurement_owner_user_ids.as_ref().map(|ids| ids.as_slice().to_vec()),
            operator_user_ids: query.operator_user_ids.as_ref().map(|ids| ids.as_slice().to_vec()),
            secondary_operator_user_ids: None,
            org_unit_ids,
        })
    }

    // 读取供应商付款时，付款详情同一事务内解析、取数与裁剪；版本绑定关联采购单。
    //
    // 调用参数：
    // * `id` - 供应商付款主键。
    // * `include_effective_amount` - 仅详情交付需要；来源资格核验无需额外取数。
    //
    // 返回当前获授权付款份额及来源版本凭据。
    //
    // 不存在、来源缺失或没有任何可见份额时返回 `NotFound`；授权和持久化失败时返回对应错误。
    pub(super) async fn load_supplier_payment_detail(
        &self,
        id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
        include_effective_amount: bool,
    ) -> Result<FundsScopedResult<ScopedSupplierPaymentRow>> {
        let (_access, authorization) = self
            .resolve_with_purchase(actor, &payable_permissions::SUPPLIER_PAYMENT_DETAIL, executor)
            .await?;
        self.require_visible_root(&authorization, id, executor).await?;

        let filter = SupplierPaymentFilter {
            keyword_ids: Some(vec![id.to_string()]),
            page_size: 1,
            ..Default::default()
        };
        let page = self.db.supplier_payments().search_supplier_payments(&filter, executor).await?;
        let row = page.items.into_iter().next().ok_or_else(crate::errors::supplier_payment_not_found)?;

        let links = self.payment_matched_links(std::slice::from_ref(&row.id), executor).await?;
        let order_ids = links.values().flatten().filter_map(|link| link.order.clone()).collect::<Vec<_>>();
        let facts = self.purchase_fact_map(&order_ids, executor).await?;
        let allowed = self.payable_targets(&authorization, &facts, executor).await?;
        let row_links = links.get(&row.id).map(Vec::as_slice).unwrap_or_default();
        if !linked_sources_exist(row_links.iter().map(|link| link.order.as_deref()), &facts) {
            return Err(crate::errors::supplier_payment_not_found());
        }

        let tuples = payment_tuples(&row, row_links, &facts);
        let matched = matched_orders(&tuples, &allowed);
        let whole = self
            .whole_allowed(
                &authorization,
                &row.id,
                &[],
                &row_links.iter().filter_map(|link| link.order.clone()).collect::<Vec<_>>(),
                executor,
            )
            .await?;
        if !whole && matched.is_empty() {
            return Err(crate::errors::supplier_payment_not_found());
        }

        let mut data = cut_payment_row(&row, row_links, &matched, whole);
        data.supplier_name = self.supplier_name_of(&data.supplier_id, executor).await?;
        if whole && include_effective_amount {
            let payment = self
                .db
                .supplier_payments()
                .find_by_id(&row.id, executor)
                .await?
                .ok_or_else(crate::errors::supplier_payment_not_found)?;
            data.effective_amount = Some(payment.effective_amount());
        }

        let mut parts = vec![format!("{}:{}", row.id, row.version)];
        for order in matched.iter().filter_map(|id| facts.get(id)) {
            parts.push(format!("{}:{:?}:{}", id, order.owner_user_id, order.version));
        }

        authorization.deliver(executor).await?;
        Ok(FundsScopedResult {
            data,
            scope_version: scope_version(&authorization.context, &parts),
            as_of: authorization.context.as_of.as_utc().to_rfc3339(),
            empty_reason: None,
            scope_summary: "付款按核销关联采购或结算来源授权；整单另需财务整账职责及全部来源可见",
            ownership_basis: "linked_purchase_owner_and_payment_operator",
        })
    }
}

// 处理供应商付款时，当前页复用完整来源存在及整单覆盖，来源集合由数据库最终条件提供。
fn decide_payment_rows(
    rows: Vec<SupplierPaymentRow>,
    links: &HashMap<String, Vec<PaymentLink>>,
    facts: &HashMap<String, LinkedPurchaseFact>,
    allowed: &BTreeSet<String>,
    whole_ids: &BTreeSet<String>,
) -> Vec<(SupplierPaymentRow, Vec<String>)> {
    rows.into_iter()
        .filter_map(|row| {
            let lines = links.get(&row.id).map(Vec::as_slice).unwrap_or_default();
            if !linked_sources_exist(lines.iter().map(|link| link.order.as_deref()), facts) {
                return None;
            }
            let matched = matched_orders(&payment_tuples(&row, lines, facts), allowed);
            let whole = whole_ids.contains(&row.id);
            (whole || !matched.is_empty()).then_some((row, matched))
        })
        .collect()
}

// 处理供应商付款时，付款行关联元组；结算单来源与缺失订单的分配保留未分配归属，不丢份额。
//
// 调用参数：
// * `row` - 供应商付款行，用于元组中的单据身份与版本。
// * `links` - 该付款的核销关联。
// * `facts` - 采购或结算来源责任。
//
// 按来源去重后的责任元组；来源事实缺失时来源、负责人和组织为空。
pub(super) fn payment_tuples(
    row: &SupplierPaymentRow,
    links: &[PaymentLink],
    facts: &HashMap<String, LinkedPurchaseFact>,
) -> Vec<OrderTuple> {
    linked_order_tuples(&row.id, row.version, links.iter().map(|link| &link.order), facts, |fact| {
        (fact.owner_user_id.clone(), fact.business_org_unit_id.clone())
    })
}

// 计算供应商付款金额时，付款整单口径求和；仅整单读取资格持有者可见的结果使用，不得用于部分授权。
//
// 调用参数：
// * `links` - 付款核销关联，金额已带正反方向。
//
// 全部关联方向金额之和。
pub(super) fn payment_sum_all(links: &[PaymentLink]) -> Amount {
    let mut total = zero_amount();
    for link in links {
        total = total.checked_add(link.signed);
    }
    total
}

// 计算供应商付款金额时，付款匹配份额求和；方向已在装载时记入金额符号，不做差额推导。
//
// 调用参数：
// * `links` - 付款核销关联。
// * `matched` - 获授权来源主键。
//
// 来源命中 `matched` 的方向金额之和；没有来源的关联不计入。
pub(super) fn payment_sum_signed(links: &[PaymentLink], matched: &[String]) -> Amount {
    let mut total = zero_amount();
    for link in links {
        if link.order.as_ref().is_some_and(|order| matched.iter().any(|id| id == order)) {
            total = total.checked_add(link.signed);
        }
    }
    total
}

// 生成供应商付款视图时，付款单行裁剪；整单金额与完整分配仅整单资格返回，否则为 null。
//
// 调用参数：
// * `row` - 供应商付款行。
// * `links` - 该付款的核销关联。
// * `matched` - 获授权来源主键。
// * `whole` - 是否返回整单金额与全部分配。
//
// 部分授权只保留命中来源的分配，整单金额为 `None`。
pub(super) fn cut_payment_row(
    row: &SupplierPaymentRow,
    links: &[PaymentLink],
    matched: &[String],
    whole: bool,
) -> ScopedSupplierPaymentRow {
    let mut views: Vec<_> = if whole {
        links.iter().map(|link| link.view.clone()).collect()
    } else {
        links
            .iter()
            .filter(|link| link.order.as_ref().is_some_and(|order| matched.iter().any(|id| id == order)))
            .map(|link| link.view.clone())
            .collect()
    };
    views.sort_by_key(|view| view.allocation_seq);
    let net = payment_sum_all(links);
    ScopedSupplierPaymentRow {
        id: row.id.clone(),
        payment_no: row.payment_no.clone(),
        status: row.status,
        supplier_id: row.supplier_id.clone(),
        supplier_name: None,
        paid_at: row.paid_at,
        created_at: row.created_at,
        visible_allocated_share: payment_sum_signed(links, matched),
        amount: whole_amount(whole, row.amount),
        effective_amount: None,
        allocated_total: whole_amount(whole, net),
        unallocated_amount: whole_amount(whole, row.amount.checked_sub(net)),
        allocations: Some(views),
        permission_limited: !whole,
    }
}

// 处理供应商付款时，只对当前分页已授权行投影金额，沿用逐单据整账覆盖判定。
fn payment_page_items(
    rows: &[(SupplierPaymentRow, Vec<String>)],
    links: &HashMap<String, Vec<PaymentLink>>,
    whole_ids: &BTreeSet<String>,
) -> Vec<ScopedSupplierPaymentRow> {
    rows.iter()
        .map(|(row, matched)| {
            let row_links = links.get(&row.id).map(Vec::as_slice).unwrap_or_default();
            let whole = whole_ids.contains(&row.id);
            cut_payment_row(row, row_links, matched, whole)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use erp_core::common::time::Instant;
    use erp_core::ids::SupplierPaymentId;
    use erp_finance::dto::payable::PaymentAllocationView;
    use erp_finance::entity::payable::{AllocationAction, SupplierPaymentStatus};

    use super::*;

    fn row(id: &str, amount: &str) -> SupplierPaymentRow {
        SupplierPaymentRow {
            id: id.into(),
            payment_no: "P".into(),
            status: SupplierPaymentStatus::Draft,
            supplier_id: "supplier".into(),
            paid_at: 1,
            amount: amount.parse().unwrap(),
            bank_reference: None,
            version: 1,
            created_at: 1,
        }
    }

    fn link(id: &str, order: Option<&str>, amount: &str) -> PaymentLink {
        let amount = amount.parse().unwrap();
        PaymentLink {
            order: order.map(str::to_string),
            signed: amount,
            view: PaymentAllocationView {
                id: id.into(),
                funding_source: SupplierPaymentId::new("payment").into(),
                allocation_seq: 1,
                allocation_action: AllocationAction::Apply,
                payable_entry_id: id.into(),
                payable_account_id: None,
                source_type: None,
                source_document_id: None,
                source_document_no: None,
                allocated_amount: amount,
                allocated_at: Instant::from_unix_secs(1),
                reverses_allocation_id: None,
            },
        }
    }

    #[test]
    fn partial_payment_hides_other_and_unknown_allocations_and_all_whole_amounts() {
        let row = row("p", "120");
        let links =
            vec![link("a", Some("po-a"), "60"), link("b", Some("po-b"), "40"), link("unknown", None, "10")];
        let matched = vec!["po-a".into()];
        let partial = cut_payment_row(&row, &links, &matched, false);
        assert_eq!(partial.visible_allocated_share, "60".parse().unwrap());
        assert!(partial.amount.is_none());
        assert!(partial.allocated_total.is_none());
        assert!(partial.unallocated_amount.is_none());
        assert!(serde_json::to_value(&partial).unwrap().get("effective_amount").is_none());
        assert_eq!(
            partial.allocations.unwrap().iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
            vec!["a"]
        );

        let whole = cut_payment_row(&row, &links, &matched, true);
        assert_eq!(whole.visible_allocated_share, "60".parse().unwrap());
        assert_eq!(whole.amount, Some("120".parse().unwrap()));
        assert!(serde_json::to_value(&whole).unwrap().get("effective_amount").is_none());
        assert_eq!(whole.allocations.unwrap().len(), 3);
        assert_eq!(whole.unallocated_amount, Some("10".parse().unwrap()));
    }

    #[test]
    fn page_decision_distinguishes_dangling_sources_from_true_zero_allocations() {
        let allowed = BTreeSet::new();
        assert!(
            decide_payment_rows(
                vec![row("empty", "10")],
                &HashMap::new(),
                &HashMap::new(),
                &allowed,
                &BTreeSet::new()
            )
            .is_empty()
        );

        let readable = decide_payment_rows(
            vec![row("empty", "10")],
            &HashMap::new(),
            &HashMap::new(),
            &allowed,
            &BTreeSet::from(["empty".into()]),
        );
        assert_eq!(readable.len(), 1);

        let dangling = HashMap::from([("p".into(), vec![link("a", Some("missing"), "10")])]);
        assert!(
            decide_payment_rows(
                vec![row("p", "10")],
                &dangling,
                &HashMap::new(),
                &allowed,
                &BTreeSet::from(["empty".into()])
            )
            .is_empty()
        );

        let missing_reference = HashMap::from([("p".into(), vec![link("a", None, "10")])]);
        assert!(
            decide_payment_rows(
                vec![row("p", "10")],
                &missing_reference,
                &HashMap::new(),
                &allowed,
                &BTreeSet::from(["empty".into()])
            )
            .is_empty()
        );
    }

    #[test]
    fn database_matched_sources_keep_partial_page_amount_and_original_reverse_sequence() {
        let mut reverse = link("reverse", Some("po-a"), "1");
        reverse.view.allocation_action = AllocationAction::Reverse;
        reverse.signed = zero_amount().checked_sub(reverse.signed);
        let max = "79228162514264337593543950335";
        let links = HashMap::from([(
            "p".into(),
            vec![
                link("max", Some("po-a"), max),
                reverse,
                link("one", Some("po-a"), "1"),
                link("hidden", Some("po-b"), "0"),
            ],
        )]);
        let facts = ["po-a", "po-b"]
            .into_iter()
            .map(|id| {
                (
                    id.into(),
                    LinkedPurchaseFact {
                        owner_user_id: Some(id.into()),
                        business_org_unit_id: "org".into(),
                        version: 1,
                        document_no: id.into(),
                    },
                )
            })
            .collect();

        let allowed = BTreeSet::from(["po-a".into()]);
        let decided = decide_payment_rows(vec![row("p", max)], &links, &facts, &allowed, &BTreeSet::new());
        assert_eq!(decided[0].1, ["po-a"]);

        let items = payment_page_items(&decided, &links, &BTreeSet::new());
        assert_eq!(items[0].visible_allocated_share, max.parse().unwrap());
        assert!(items[0].amount.is_none());
        assert!(items[0].permission_limited);
        assert_eq!(items[0].allocations.as_ref().unwrap().len(), 3);
    }
}
