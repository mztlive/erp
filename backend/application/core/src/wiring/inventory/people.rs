//! 库存调整申请人、当前开放审批人与当前姓名的批量事实 adapter。

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::{AccessControlExt, AccountCoreRepositoryExt};
use erp_inventory::{
    AdjustmentPeopleFact, AdjustmentPeopleFactsPort, applicant_object_ids, latest_snapshot_submitters,
    merge_adjustment_people,
};
use erp_workflow::repository::approval_integration::adjustment_people::{self, PeopleSelection};
use mongodb::Database;
use persistence_core::Executor;

/// 库存调整申请人与当前开放审批人 Mongo 适配器。
#[derive(Clone)]
pub struct MongoInventoryPeopleFacts {
    db: Database,
}

impl MongoInventoryPeopleFacts {
    /// 绑定库存调整与审批集合所在数据库，构造时不读取。
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// 包装为库存域可注入的调整人员事实 Port。
    /// 返回共享的调整人员事实 Port。
    pub fn shared(db: Database) -> Arc<dyn AdjustmentPeopleFactsPort> {
        Arc::new(Self::new(db))
    }
}

#[async_trait]
impl AdjustmentPeopleFactsPort for MongoInventoryPeopleFacts {
    async fn names_by_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, String>> {
        AdjustmentPeopleFact::check_count(ids.len())?;
        Ok(self.db.accounts().names_by_ids(ids, executor).await?)
    }

    async fn people_by_adjustment_ids(
        &self,
        ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<HashMap<String, AdjustmentPeopleFact>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        AdjustmentPeopleFact::check_count(ids.len())?;
        let selection = PeopleSelection::Adjustments(ids);
        let snapshots = adjustment_people::submitters(
            &self.db,
            selection,
            AdjustmentPeopleFact::MAX_CANDIDATES,
            executor,
        )
        .await?
        .ok_or_else(erp_inventory::Error::adjustment_people_limit_exceeded)?;
        let assignees =
            adjustment_people::assignees(&self.db, selection, AdjustmentPeopleFact::MAX_CANDIDATES, executor)
                .await?
                .ok_or_else(erp_inventory::Error::adjustment_people_limit_exceeded)?;
        Ok(merge_adjustment_people(latest_snapshot_submitters(snapshots), assignees))
    }

    async fn adjustment_ids_submitted_by(
        &self,
        applicant_ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<Vec<String>> {
        if applicant_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = adjustment_people::submitters(
            &self.db,
            PeopleSelection::People(applicant_ids),
            AdjustmentPeopleFact::MAX_CANDIDATES,
            executor,
        )
        .await?
        .ok_or_else(erp_inventory::Error::adjustment_people_limit_exceeded)?;
        Ok(applicant_object_ids(&latest_snapshot_submitters(rows), applicant_ids))
    }

    async fn adjustment_ids_assigned_to(
        &self,
        handler_ids: &[String],
        executor: &mut dyn Executor,
    ) -> erp_inventory::Result<Vec<String>> {
        if handler_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows = adjustment_people::assignees(
            &self.db,
            PeopleSelection::People(handler_ids),
            AdjustmentPeopleFact::MAX_CANDIDATES,
            executor,
        )
        .await?
        .ok_or_else(erp_inventory::Error::adjustment_people_limit_exceeded)?;
        let mut ids = rows.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        ids.sort();
        ids.dedup();
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::{applicant_object_ids, latest_snapshot_submitters, merge_adjustment_people};

    #[test]
    fn applicant_filter_uses_latest_snapshot_not_created_by() {
        let latest = latest_snapshot_submitters([
            ("adj-1".into(), 1, "creator-1".into()),
            ("adj-1".into(), 3, "applicant-1".into()),
            ("adj-1".into(), 2, "creator-1".into()),
        ]);
        assert_eq!(latest.get("adj-1").map(String::as_str), Some("applicant-1"));
        assert!(applicant_object_ids(&latest, &["creator-1".into()]).is_empty());
        assert_eq!(
            merge_adjustment_people(latest, Vec::<(String, String)>::new())
                .get("adj-1")
                .and_then(|fact| fact.submitted_by.clone())
                .as_deref(),
            Some("applicant-1")
        );
    }
}
