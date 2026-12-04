//! 完整范围的轻量版本读取；身份、来源和顺序与首次金额快照一致。
use erp_finance::repository::cost::read_scope::{CostAllocationScopeVersion, CostEntryScopeVersion};
use erp_read_models::finance::funds_scope::CostVisibility;

use super::*;

pub(super) struct VersionFacts {
    pub entries: Vec<CostEntryScopeVersion>,
    pub(super) allocations: Vec<CostAllocationScopeVersion>,
}

impl VersionFacts {
    /// 生成成本列表范围重验视图时，首次成本快照直接复用已读事实，不追加一轮版本数据库读取。
    ///
    /// # 参数
    /// 完整候选成本和分配，保持仓储返回次序。
    ///
    /// # 返回
    /// 返回不含金额和展示字段的范围版本事实。
    ///
    /// # 错误
    /// 无；转换不执行 I/O。
    pub fn from_rows(entries: &[CostEntryRow], allocations: &[CostAllocation]) -> Self {
        Self {
            entries: entries
                .iter()
                .map(|row| CostEntryScopeVersion { id: row.id.clone(), version: row.version })
                .collect(),
            allocations: allocations
                .iter()
                .map(|row| CostAllocationScopeVersion {
                    id: row.base.id.clone(),
                    version: row.base.version,
                    cost_entry_id: row.cost_entry_id.to_string(),
                    sales_order_id: row.sales_order_id.as_ref().map(ToString::to_string),
                })
                .collect(),
        }
    }

    // 跨页版本需兼容已有游标。各字段逐个哈希，整账身份保留集合的哈希格式。
    pub(super) fn scope_version(&self, visible: &CostVisibility) -> String {
        let mut fingerprint = DefaultHasher::new();
        visible.root_version.hash(&mut fingerprint);
        visible.whole_version.hash(&mut fingerprint);
        for (id, version) in &visible.sales_versions {
            id.hash(&mut fingerprint);
            version.hash(&mut fingerprint);
        }
        visible.whole_costs.hash(&mut fingerprint);
        for line in &self.allocations {
            line.id.hash(&mut fingerprint);
            line.version.hash(&mut fingerprint);
        }
        for row in &self.entries {
            row.id.hash(&mut fingerprint);
            row.version.hash(&mut fingerprint);
        }
        format!("{:x}", fingerprint.finish())
    }
}

impl CostReadModel {
    // 处理成本列表范围重验的版本事实时，给出前新事务只读取身份、版本和授权来源，不计算第二份金额与页面。
    //
    // 调用参数：
    // 原业务筛选、读取选择、资源动作及操作人。
    //
    // 返回当前完整范围的指纹。
    //
    // 无权限、非法来源筛选、候选超限或持久化失败时拒绝。
    pub(super) async fn current_version(
        &self,
        params: &CostEntryListParams,
        selection: &CostSelection,
        action: CostReadAction,
        actor: &AuditActor,
    ) -> Result<String> {
        let filter = cost_entry_filter(params)?;
        let this = self.clone();
        let actor = actor.clone();
        let id = selection.id.clone();
        self.db
            .client()
            .clone()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let access =
                        CostReadScope::resolve(&this.rbac, &actor, action, &filter, executor).await?;
                    let facts = this.candidate_versions(&filter, id.as_deref(), &access, executor).await?;
                    let visible =
                        access.visibility(&this.db, &facts.entries, &facts.allocations, executor).await?;
                    let version = facts.scope_version(&visible);

                    // 同一根凭证只在全部读取结束后交付一次。
                    this.rbac.validate(access.root(), executor).await?;
                    Ok(version)
                })
            })
            .await
    }

    // 处理成本列表范围重验的版本事实时，保留完整业务筛选集合，轻投影的上限与原金额快照相同。
    //
    // 调用参数：
    // 原成本业务筛选、可选成本身份和调用方事务执行器。
    //
    // 返回完整成本身份版本及分配来源版本，保持原批次次序。
    //
    // 候选超过原成本或分配上限、持久化失败时拒绝。
    pub(super) async fn candidate_versions(
        &self,
        filter: &CostEntryFilter,
        id: Option<&str>,
        access: &CostReadScope,
        executor: &mut dyn Executor,
    ) -> Result<VersionFacts> {
        let entries =
            self.db.cost_entries().scope_candidate_versions(filter, id, access.root(), executor).await?;
        if entries.len() > ENTRY_LIMIT {
            return Err(cost::cost_query_limit());
        }

        let ids = entries.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let mut allocations = Vec::new();
        for chunk in ids.chunks(500) {
            allocations.extend(self.db.cost_allocations().scope_allocation_versions(chunk, executor).await?);
            if allocations.len() > ALLOCATION_LIMIT {
                return Err(cost::cost_allocation_query_limit());
            }
        }
        Ok(VersionFacts { entries, allocations })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts() -> VersionFacts {
        VersionFacts {
            entries: vec![
                CostEntryScopeVersion { id: "cost-a".into(), version: 1 },
                CostEntryScopeVersion { id: "cost-b".into(), version: 3 },
            ],
            allocations: vec![
                CostAllocationScopeVersion {
                    id: "allocation-a".into(),
                    version: 2,
                    cost_entry_id: "cost-a".into(),
                    sales_order_id: Some("sales-a".into()),
                },
                CostAllocationScopeVersion {
                    id: "allocation-b".into(),
                    version: 4,
                    cost_entry_id: "cost-b".into(),
                    sales_order_id: Some("sales-b".into()),
                },
            ],
        }
    }

    fn visibility() -> CostVisibility {
        CostVisibility {
            root_version: "root-v".into(),
            whole_version: "ledger-v".into(),
            sales_versions: vec![("sales-a".into(), 4), ("sales-b".into(), 7)],
            whole_costs: BTreeSet::from(["cost-b".into()]),
        }
    }

    fn version(facts: &VersionFacts) -> String {
        facts.scope_version(&visibility())
    }

    #[test]
    fn scope_version_accepts_previous_cost_page_tokens() {
        let mut previous = DefaultHasher::new();
        "root-v".hash(&mut previous);
        "ledger-v".hash(&mut previous);
        "sales-a".hash(&mut previous);
        4_u64.hash(&mut previous);
        "sales-b".hash(&mut previous);
        7_u64.hash(&mut previous);
        BTreeSet::from(["cost-b".to_owned()]).hash(&mut previous);
        for (id, revision) in [("allocation-a", 2_u64), ("allocation-b", 4), ("cost-a", 1), ("cost-b", 3)] {
            id.hash(&mut previous);
            revision.hash(&mut previous);
        }
        assert_eq!(version(&facts()), format!("{:x}", previous.finish()));
    }

    #[test]
    fn complete_scope_fingerprint_detects_unreturned_cost_and_allocation_changes() {
        let original = version(&facts());

        let mut changed = facts();
        changed.entries[1].version += 1;
        assert_ne!(original, version(&changed));

        let mut changed = facts();
        changed.allocations[1].version += 1;
        assert_ne!(original, version(&changed));

        let mut changed = facts();
        changed.entries.pop();
        assert_ne!(original, version(&changed));

        let mut changed = facts();
        changed.allocations.pop();
        assert_ne!(original, version(&changed));

        let mut changed = facts();
        changed.entries.push(CostEntryScopeVersion { id: "new-cost".into(), version: 1 });
        assert_ne!(original, version(&changed));
    }

    #[test]
    fn initial_amount_facts_and_minimal_versions_produce_identical_scope_fingerprint() {
        use super::super::tests::{allocation, entry};
        let mut entries = vec![entry("cost-a"), entry("unreturned-cost")];
        entries[1].version = 3;
        let mut allocations = vec![allocation("a", "sales-a", "60"), allocation("b", "sales-b", "40")];
        allocations[0].base.version = 2;
        allocations[1].base.version = 4;

        let original = VersionFacts::from_rows(&entries, &allocations);
        let minimal = VersionFacts {
            entries: serde_json::from_value(serde_json::json!([
                { "id": "cost-a", "version": 1 }, { "id": "unreturned-cost", "version": 3 }
            ]))
            .unwrap(),
            allocations: serde_json::from_value(serde_json::json!([
                { "id": "a", "version": 2, "cost_entry_id": "cost-a", "sales_order_id": "sales-a" },
                { "id": "b", "version": 4, "cost_entry_id": "cost-a", "sales_order_id": "sales-b" }
            ]))
            .unwrap(),
        };
        assert_eq!(version(&original), version(&minimal));

        let mut changed = allocations;
        changed[1].base.version += 1;
        assert_ne!(version(&original), version(&VersionFacts::from_rows(&entries, &changed)));
    }
}
