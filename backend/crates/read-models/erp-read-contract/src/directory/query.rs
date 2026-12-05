//! 合同列表查询编排，所有筛选与排序先于分页。

use std::collections::HashMap;

use application_core::AuditActor;
use erp_core::ids::CustomerAccountId;
use mongodb::Database;
use persistence_core::{Executor, Transactional};
use validator::Validate;

use super::ContractListReadService;
use super::scope::{ensure_page, ensure_scope_version, ensure_stable_snapshot, to_list_view};
use crate::{Error, Result, errors};
use erp_contract::dto::contract::{
    ContractListParams, ContractListQuery, ContractListView, ContractRevisionView, ContractView,
};
use erp_contract::repository::list_search::ContractCustomer;
use erp_contract::repository::prelude::*;
use erp_contract::repository::{ContractExt, ContractRow};
use erp_customer::CustomerExt;
use erp_customer::repository::prelude::*;

impl ContractListReadService {
    /// 分页查询合同并返回授权及基础条件内的范围指标。
    /// 返回分页视图及 `scope_summary`、`as_of` 与权限／组织／范围版本。
    /// `params` 为关键词、结构化筛选、组织与范围版本。
    /// 参数非法、跨页缺版本、范围变化、无 list 动作或仓储失败。
    /// 角色无有效范围返回空集并标记 `no_scope`；不得用公司范围兜底。
    pub async fn contract_list(
        &self,
        params: &ContractListParams,
        actor: &AuditActor,
    ) -> Result<ContractListView> {
        params.validate()?;
        let query = params.normalized()?;
        ensure_page(query.paging.page, params.scope_version.as_deref())?;

        let service = self.clone();
        let actor = actor.clone();
        let expected_version = params.scope_version.clone();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    service.list_stage(&query, &actor, expected_version.as_deref(), executor).await
                })
            })
            .await
    }

    // 列表、版本复核和交付检查使用同一快照执行器。
    async fn list_stage(
        &self,
        query: &ContractListQuery,
        actor: &AuditActor,
        expected_version: Option<&str>,
        executor: &mut dyn Executor,
    ) -> Result<ContractListView> {
        if !executor.boundary().is_some_and(|boundary| boundary.is_snapshot()) {
            return Err(Error::ValidationError(errors::CONTRACT_TRANSACTION_REQUIRED.into()));
        }

        let snapshot = self.list_snapshot(query, actor, executor).await?;
        ensure_scope_version(expected_version, &snapshot.context.scope_version)?;

        let current = self.list_scope_version(query, actor, executor).await?;
        ensure_stable_snapshot(&snapshot.context.scope_version, &current)?;
        Ok(to_list_view(snapshot))
    }
}

// 在指定执行器上读取列表所需的客户编号。
// 返回列表搜索所需客户事实。
// `ids` 为客户 ID，沿用调用方执行器 `executor`。
// 外域读取失败。
// 客户事实不提供合同负责人；合同独立责任字段负责展示。
pub(super) async fn list_customer_facts(
    db: &Database,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<ContractCustomer>> {
    let customer_ids = ids.iter().cloned().map(CustomerAccountId::new).collect::<Vec<_>>();
    let accounts = db.customer_accounts().find_accounts_by_ids(&customer_ids, executor).await?;
    Ok(order_customer_facts(
        ids,
        accounts.into_iter().map(|account| (account.base.id, account.customer_no)).collect(),
    ))
}

fn order_customer_facts(ids: &[String], numbers: HashMap<String, String>) -> Vec<ContractCustomer> {
    ids.iter()
        .filter_map(|id| {
            numbers.get(id).map(|number| ContractCustomer {
                id: id.clone(),
                number: number.clone(),
                owner_id: None,
                owner: "—".into(),
            })
        })
        .collect()
}

// 按结果页批量读取不可变当前修订，避免重复读取客户与负责人。
// 返回装配后的列表视图。
// `db` 为合同数据库；`rows` 为当前页合同行。
// `customers` 为同一批客户事实；沿用调用方执行器 `executor`。
// 修订读取失败。
// 当前负责人来自合同独立责任字段，客户事实只补齐编号。
pub(super) async fn contract_rows(
    db: &Database,
    rows: Vec<ContractRow>,
    customers: &[ContractCustomer],
    owners: &HashMap<String, String>,
    executor: &mut dyn Executor,
) -> Result<Vec<ContractView>> {
    let revision_ids = rows.iter().filter_map(|row| row.current_revision_id.clone()).collect::<Vec<_>>();
    let revisions = db.contract_revisions().find_by_ids(&revision_ids, executor).await?;
    let mut revisions = revisions
        .into_iter()
        .map(|r| (r.base.id.clone(), ContractRevisionView::from(r)))
        .collect::<HashMap<_, _>>();

    let customers = customers.iter().map(|c| (c.id.as_str(), c)).collect::<HashMap<_, _>>();
    Ok(rows
        .into_iter()
        .map(|row| {
            let customer = customers.get(row.customer_id.as_str()).copied();
            let revision = row.current_revision_id.as_ref().and_then(|id| revisions.remove(id));
            row.into_view(revision, customer, owners)
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::super::scope::{ensure_page, ensure_scope_version, ensure_stable_snapshot};
    use super::*;

    #[test]
    fn customer_facts_keep_request_order_missing_ids_and_unassigned_owner() {
        let ids = ["customer-2", "missing", "customer-1", "customer-2"].map(str::to_owned);
        let numbers = [("customer-1".into(), "C-1".into()), ("customer-2".into(), "C-2".into())].into();
        let rows = order_customer_facts(&ids, numbers);
        assert_eq!(
            rows.iter().map(|row| (row.id.as_str(), row.number.as_str())).collect::<Vec<_>>(),
            [("customer-2", "C-2"), ("customer-1", "C-1"), ("customer-2", "C-2")],
        );
        assert!(rows.iter().all(|row| row.owner_id.is_none() && row.owner == "—"));
        assert!(order_customer_facts(&[], HashMap::new()).is_empty());
    }

    #[test]
    fn later_page_and_version_drift_are_data_scope_changed() {
        match ensure_page(3, None) {
            Err(Error::ConflictError(message)) => {
                assert!(message.starts_with("DATA_SCOPE_CHANGED："));
            },
            other => panic!("expected DATA_SCOPE_CHANGED, got {other:?}"),
        }

        match ensure_scope_version(Some("scope-a"), "scope-b") {
            Err(Error::ConflictError(message)) => {
                assert!(message.starts_with("DATA_SCOPE_CHANGED："));
            },
            other => panic!("expected DATA_SCOPE_CHANGED, got {other:?}"),
        }

        match ensure_stable_snapshot("scope-a", "scope-b") {
            Err(Error::ConflictError(message)) => {
                assert!(message.starts_with("DATA_SCOPE_CHANGED："));
            },
            other => panic!("expected DATA_SCOPE_CHANGED, got {other:?}"),
        }

        assert!(ensure_scope_version(Some("scope-a"), "scope-a").is_ok());
        assert!(ensure_stable_snapshot("scope-a", "scope-a").is_ok());
    }
}

#[cfg(test)]
mod list_snapshot_tests {
    use std::sync::Arc;

    use async_trait::async_trait;
    use erp_core::AccountKind;
    use erp_identity::entity::authorization::ObjectFacts;
    use erp_identity::testing::unbound_authorization;
    use mongodb::Client;
    use persistence_core::ReadExecutor;
    use persistence_core::testing::SnapshotExecutor;

    use super::*;
    use crate::Error;
    use erp_contract::authorization::ContractAccess;
    use erp_contract::ports::ContractCreationPort;

    struct UnreadFacts;

    #[async_trait]
    impl ContractCreationPort for UnreadFacts {
        async fn candidate(
            &self,
            _: &AuditActor,
            _: &str,
            _: &mut dyn Executor,
        ) -> erp_contract::Result<ObjectFacts> {
            panic!("列表授权拒绝后不得读取创建事实")
        }
    }

    #[tokio::test]
    async fn list_rejects_non_snapshot_and_missing_binding_before_business_reads() {
        let db = Client::with_uri_str("mongodb://127.0.0.1:1/?serverSelectionTimeoutMS=1")
            .await
            .unwrap()
            .database("contract_list_snapshot");
        let access = ContractAccess::new(db.clone(), unbound_authorization(), Arc::new(UnreadFacts));
        let service = ContractListReadService::with_access(db, access);
        let actor = AuditActor::new("actor".into(), "actor".into(), AccountKind::Admin);
        let query = serde_json::from_value::<ContractListParams>(serde_json::json!({}))
            .unwrap()
            .normalized()
            .unwrap();

        let result = service.list_stage(&query, &actor, None, &mut ReadExecutor::default()).await;
        assert!(matches!(
            result,
            Err(Error::ValidationError(message)) if message == "合同列表必须使用快照事务"
        ));

        let result = service.list_stage(&query, &actor, None, &mut SnapshotExecutor::default()).await;
        assert!(matches!(
            result,
            Err(Error::ValidationError(message)) if message == "缺少查询 Mapping 绑定"
        ));
    }
}
