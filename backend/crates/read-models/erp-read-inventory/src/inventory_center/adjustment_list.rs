use std::collections::HashMap;

use application_core::AuditActor;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::InventoryLedgerReadService;
use super::people_facts::{AdjustmentPeopleFact, AdjustmentPeopleFactsPort, intersect_object_ids};
use erp_inventory::Result;
use erp_inventory::dto::scope::{ADJUSTMENT_OWNERSHIP_BASIS, ADJUSTMENT_SCOPE_SUMMARY};
use erp_inventory::dto::{
    InventoryListPage, PageView, StockAdjustmentListParams, StockAdjustmentListQuery, StockAdjustmentView,
    ensure_scope_version,
};
use erp_inventory::ports::InventoryAction;
use erp_inventory::repository::prelude::*;
use erp_inventory::repository::{InventoryExt, StockAdjustmentFilter, StockAdjustmentRow};

impl InventoryLedgerReadService {
    /// 查询库存调整台账时，以当前账号的完整对象范围裁剪分页和计数，再按页补齐经办人、申请人和当前审批人，交付前复验。
    /// 仓库、状态及人员筛选只收窄结果。参数非法返回 `ValidationError`，跨页范围变化返回 `ConflictError`，账号未激活返回 `Forbidden`；传播取证和仓储错误。
    #[tracing::instrument(
        name = "inventory.stock_adjustment_list",
        skip_all,
        fields(layer = "service", domain = "inventory", operation = "stock_adjustment_list")
    )]
    pub async fn stock_adjustment_list(
        &self,
        params: &StockAdjustmentListParams,
        actor: &AuditActor,
    ) -> Result<InventoryListPage<StockAdjustmentView>> {
        params.validate()?;
        let query = params.normalized()?;

        let service = self.clone();
        let actor = actor.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move { service.search_stock_adjustments(query, &actor, executor).await })
            })
            .await
    }

    // 在原快照完成过滤、分页、投影及姓名补齐，最后复验读取凭证。
    async fn search_stock_adjustments(
        &self,
        mut query: StockAdjustmentListQuery,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<InventoryListPage<StockAdjustmentView>> {
        let authorization =
            self.authorization.authorize(actor, InventoryAction::AdjustmentList, executor).await?;
        if !authorization.actor_is_active() {
            return Err(crate::errors::search_stock_adjustments_inventory_read_forbidden());
        }

        let id_in = people_object_ids(self.people_facts.as_ref(), &query, executor).await?;
        let search = super::search::sku_filter(
            self.catalog_facts.as_ref(),
            query.q.as_deref(),
            query.sku_id.as_ref(),
            executor,
        )
        .await?;
        let search =
            self.db.inventory().adjustment_search(search, query.adjustment_id.as_deref(), executor).await?;
        let scope_version = query.scope_version.take();
        let filter = adjustment_filter(query, search, id_in);

        let page = self
            .db
            .stock_adjustments()
            .search_authorized_stock_adjustments(
                &filter,
                authorization.query(InventoryAction::AdjustmentList),
                executor,
            )
            .await?;

        let ids = page.items.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let people = self.people_facts.people_by_adjustment_ids(&ids, executor).await?;
        let meta = authorization.meta(InventoryAction::AdjustmentList);
        ensure_scope_version(filter.page, scope_version.as_deref(), meta.scope_version())?;
        let mut items =
            page.items.into_iter().map(|row| adjustment_row_view(row, &people)).collect::<Vec<_>>();
        self.enrich_adjustment_people_names(&mut items, executor).await?;

        let result = InventoryListPage::from_page(
            PageView { items, total: page.total, page: filter.page, page_size: filter.page_size },
            meta,
            authorization.no_scope(InventoryAction::AdjustmentList),
            ADJUSTMENT_SCOPE_SUMMARY,
            ADJUSTMENT_OWNERSHIP_BASIS,
        );
        authorization.validate(executor).await?;
        Ok(result)
    }

    /// 按主键批量读取调整单申请人与当前审批人，详情与列表同一口径。
    /// 返回人员事实映射。
    /// `ids` 为调整单主键；`executor` 为调用方读取快照。
    /// 端口未接线或读取失败。
    pub(super) async fn adjustment_people_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> Result<HashMap<String, AdjustmentPeopleFact>> {
        self.people_facts.people_by_adjustment_ids(ids, executor).await
    }
}

// 申请人与当前审批人按 AND 求交；任一侧未筛选则不收窄该侧。
async fn people_object_ids(
    people: &dyn AdjustmentPeopleFactsPort,
    query: &StockAdjustmentListQuery,
    executor: &mut dyn persistence_core::Executor,
) -> Result<Option<Vec<String>>> {
    let applicants = match &query.applicant_user_ids {
        Some(ids) => Some(people.adjustment_ids_submitted_by(ids, executor).await?),
        None => None,
    };
    let handlers = match &query.handler_user_ids {
        Some(ids) => Some(people.adjustment_ids_assigned_to(ids, executor).await?),
        None => None,
    };
    Ok(intersect_object_ids(applicants, handlers))
}

// 将已规范化的查询字段移动到库存调整筛选条件。
fn adjustment_filter(
    query: StockAdjustmentListQuery,
    search: erp_inventory::repository::InventorySearch,
    id_in: Option<Vec<String>>,
) -> StockAdjustmentFilter {
    let (sort_by, sort_ascending) = query.paging.sort_selection();
    StockAdjustmentFilter {
        search,
        warehouse_ids: query.warehouse_id.map(|id| vec![id]),
        status: query.status,
        prepared_by_ids: query.operator_user_ids,
        id_in,
        page: query.paging.page,
        page_size: query.paging.page_size,
        sort_by,
        sort_ascending,
    }
}

fn adjustment_row_view(
    row: StockAdjustmentRow,
    people: &HashMap<String, AdjustmentPeopleFact>,
) -> StockAdjustmentView {
    let fact = people.get(&row.id);
    StockAdjustmentView {
        id: row.id,
        adjustment_no: row.adjustment_no,
        warehouse_id: row.warehouse_id.to_string(),
        reason_type: row.reason_type,
        status: row.status,
        prepared_by: row.prepared_by,
        prepared_by_name: None,
        submitted_by: fact.and_then(|fact| fact.submitted_by.clone()),
        submitted_by_name: None,
        current_assignee: fact.and_then(|fact| fact.current_assignee.clone()),
        current_assignee_name: None,
        reviewed_by: row.reviewed_by,
        finance_reviewed_by: row.finance_reviewed_by,
        note: row.note,
        occurred_at: row.occurred_at.map(|instant| instant.unix_secs()),
        version: row.version.to_string(),
        created_at: row.created_at,
    }
}

// 使用审批快照与开放任务事实，保留原经办人字段。
pub(super) fn apply_people(view: &mut StockAdjustmentView, fact: &AdjustmentPeopleFact) {
    view.submitted_by = fact.submitted_by.clone();
    view.current_assignee = fact.current_assignee.clone();
}

#[cfg(test)]
mod tests {
    use super::*;
    use erp_inventory::{AdjustmentReasonType, StockAdjustmentState};

    #[test]
    fn list_projection_uses_snapshot_applicant_not_created_by() {
        let mut view = StockAdjustmentView {
            id: "adj-1".into(),
            adjustment_no: "ADJ-1".into(),
            warehouse_id: "wh-1".into(),
            reason_type: AdjustmentReasonType::StockGain,
            status: StockAdjustmentState::Draft,
            prepared_by: "operator-1".into(),
            prepared_by_name: None,
            submitted_by: None,
            submitted_by_name: None,
            current_assignee: None,
            current_assignee_name: None,
            reviewed_by: None,
            finance_reviewed_by: None,
            note: None,
            occurred_at: None,
            version: "1".into(),
            created_at: 1,
        };
        apply_people(
            &mut view,
            &AdjustmentPeopleFact {
                submitted_by: Some("applicant-1".into()),
                current_assignee: Some("handler-1".into()),
            },
        );
        assert_eq!(view.submitted_by.as_deref(), Some("applicant-1"));
        assert_ne!(view.submitted_by.as_deref(), Some("creator-1"));
        assert_eq!(view.current_assignee.as_deref(), Some("handler-1"));
        assert_eq!(view.prepared_by, "operator-1");
    }
}
