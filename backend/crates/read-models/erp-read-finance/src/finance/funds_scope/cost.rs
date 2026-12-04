//! 成本台账的销售分配来源与整账读取范围。

use std::collections::BTreeSet;
use std::sync::Arc;

use application_core::AuditActor;
use erp_finance::repository::CostExt;
use erp_finance::repository::cost::CostEntryFilter;
use erp_finance::repository::cost::read_scope::{
    CostAllocationScopeVersion, CostEntryReadScopeExt, CostEntryScopeVersion,
};
use erp_identity::{AuthorizationService, CompiledAccess};
use erp_permissions::cost;
use mongodb::Database;
use persistence_core::Executor;

use super::{SourceQuery, WholeAccess};
use crate::Result;

#[derive(Clone, Copy)]
pub enum CostReadAction {
    EntryList,
    EntryDetail,
    AllocationList,
}

/// 固定成本动作在当前执行阶段签发的根凭证与来源计划。
pub struct CostReadScope {
    root: Arc<CompiledAccess>,
    sales: SourceQuery,
    whole: WholeAccess,
}

/// 成本金额投影只接受本阶段已证明的销售份额与整账身份。
pub struct CostVisibility {
    pub root_version: String,
    pub whole_version: String,
    /// 按候选身份分批，每批保留原来源查询的排序。
    pub sales_versions: Vec<(String, u64)>,
    pub whole_costs: BTreeSet<String>,
}

impl CostReadScope {
    /// 在调用方快照解析成本动作，使用同一根凭证核对整笔来源筛选资格。
    pub async fn resolve(
        authorization: &AuthorizationService,
        actor: &AuditActor,
        action: CostReadAction,
        filter: &CostEntryFilter,
        executor: &mut dyn Executor,
    ) -> Result<Self> {
        let permission = match action {
            CostReadAction::EntryList => &cost::ENTRY_LIST,
            CostReadAction::EntryDetail => &cost::ENTRY_DETAIL,
            CostReadAction::AllocationList => &cost::ALLOCATION_LIST,
        };
        let root = Arc::new(authorization.query(actor, permission, executor).await?);
        let sales = SourceQuery::new(root.clone(), "sales_source")?
            .ok_or_else(crate::errors::cost_sales_source_missing)?;
        let whole = WholeAccess::new(root.clone());
        root.ensure_current(executor)?;
        whole.ensure_current(executor)?;
        if whole.is_empty() && filter.source_document_id.is_some() {
            return Err(crate::errors::cost_source_document_filter_unsupported());
        }
        Ok(Self { root, sales, whole })
    }

    /// 沿原执行器读取候选或交付复验时使用同一成本动作的凭证。
    pub fn root(&self) -> &CompiledAccess {
        &self.root
    }

    /// 在候选成本及其真实分配上读取可见销售版本和整账身份。
    pub async fn visibility(
        &self,
        db: &Database,
        entries: &[CostEntryScopeVersion],
        allocations: &[CostAllocationScopeVersion],
        executor: &mut dyn Executor,
    ) -> Result<CostVisibility> {
        let ids = allocations
            .iter()
            .filter_map(|line| line.sales_order_id.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let mut sales_versions = Vec::new();
        for chunk in ids.chunks(500) {
            sales_versions.extend(
                self.sales
                    .versions_in(db, chunk, executor)
                    .await?
                    .into_iter()
                    .map(|order| (order.id, order.version)),
            );
        }

        self.whole.ensure_current(executor)?;
        let stages = self.whole.stages();
        let ids = entries.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let mut whole_costs = BTreeSet::new();
        for batch in ids.chunks(500) {
            whole_costs.extend(
                db.cost_entries()
                    .scope_whole_ids(batch, &stages, executor)
                    .await?
                    .into_iter()
                    .map(|row| row.id),
            );
        }
        self.whole.ensure_current(executor)?;
        Ok(CostVisibility {
            root_version: self.root.version(),
            whole_version: self.whole.version(),
            sales_versions,
            whole_costs,
        })
    }
}
