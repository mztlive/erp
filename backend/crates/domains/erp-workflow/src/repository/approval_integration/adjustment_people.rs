//! 库存调整审批快照与开放任务查询。超过调用方指定上限时返回 None。
use std::cmp::Reverse;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Pagination, QueryFilter, Result};

use crate::repository::WorkItemRepositoryApprovalExt;
use crate::{
    ApprovalIntegrationExt, ApprovalSubjectSnapshot, DocumentType, WorkItem, WorkItemExt, WorkItemFilter,
    WorkItemStatus, WorkItemType,
};

/// 库存调整审批参与人的筛选条件。
#[derive(Clone, Copy)]
pub enum PeopleSelection<'a> {
    Adjustments(&'a [String]),
    People(&'a [String]),
}

/// 申请人筛选先找候选单据，再返回所有版本以供库存按最新快照复核。
pub async fn submitters(
    db: &Database,
    selection: PeopleSelection<'_>,
    limit: usize,
    executor: &mut dyn Executor,
) -> Result<Option<Vec<(String, u32, String)>>> {
    let object_ids = match selection {
        PeopleSelection::Adjustments(ids) => ids.to_vec(),
        PeopleSelection::People(ids) => {
            let filter =
                AdjustmentSnapshotReadFilter { submitted_by_ids: Some(ids.to_vec()), ..Default::default() };
            let Some(matched) = snapshots(db, filter, limit, executor).await? else {
                return Ok(None);
            };
            matched.into_iter().map(|row| row.business_object_id).collect()
        },
    };
    if object_ids.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let filter = AdjustmentSnapshotReadFilter { business_object_ids: Some(object_ids), ..Default::default() };
    Ok(snapshots(db, filter, limit, executor).await?.map(snapshot_rows))
}

async fn snapshots(
    db: &Database,
    mut filter: AdjustmentSnapshotReadFilter,
    limit: usize,
    executor: &mut dyn Executor,
) -> Result<Option<Vec<ApprovalSubjectSnapshot>>> {
    let mut items = Vec::new();
    loop {
        let page = db.approval_subject_snapshots().search(&filter, executor).await?;
        items.extend(page.items);
        if items.len() > limit {
            return Ok(None);
        }
        if items.len() as i64 >= page.total || page.total == 0 {
            return Ok(Some(items));
        }
        filter.page += 1;
    }
}

/// 按调整单或当前处理人取得开放审批指派。
pub async fn assignees(
    db: &Database,
    selection: PeopleSelection<'_>,
    limit: usize,
    executor: &mut dyn Executor,
) -> Result<Option<Vec<(String, String)>>> {
    let tasks = match selection {
        PeopleSelection::Adjustments(ids) => {
            let objects = ids
                .iter()
                .map(|id| (DocumentType::StockAdjustment.as_str().to_string(), id.clone()))
                .collect::<Vec<_>>();
            let mut tasks = db.work_items().list_active_approval_by_objects(&objects, executor).await?;
            if tasks.len() > limit {
                return Ok(None);
            }
            tasks.sort_by_key(|item| Reverse(item.base.created_at));
            tasks
        },
        PeopleSelection::People(handlers) => {
            let mut filter = open_adjustment_task_filter(handlers);
            let mut items = Vec::new();
            loop {
                let page = db.work_items().search(&filter, executor).await?;
                items.extend(page.items);
                if items.len() > limit {
                    return Ok(None);
                }
                if items.len() as i64 >= page.total || page.total == 0 {
                    break;
                }
                filter.page += 1;
            }
            items
        },
    };
    Ok(Some(open_assignees(&tasks)))
}

fn open_adjustment_task_filter(handler_ids: &[String]) -> WorkItemFilter {
    WorkItemFilter {
        work_item_types: vec![WorkItemType::DocumentApproval],
        statuses: vec![WorkItemStatus::Open],
        object_access_shapes: Some(vec![(
            WorkItemType::DocumentApproval,
            DocumentType::StockAdjustment.as_str().to_string(),
        )]),
        managed_owner_ids: Some(handler_ids.to_vec()),
        page: 1,
        page_size: 100,
        ..WorkItemFilter::default()
    }
}

fn snapshot_rows(snapshots: Vec<ApprovalSubjectSnapshot>) -> Vec<(String, u32, String)> {
    snapshots
        .into_iter()
        .map(|row| (row.business_object_id, row.subject_version, row.payload.submitted_by))
        .collect()
}

fn open_assignees(tasks: &[WorkItem]) -> Vec<(String, String)> {
    tasks
        .iter()
        .filter(|item| item.status == WorkItemStatus::Open)
        .filter_map(|item| Some((item.business_object_id.clone(), item.owner_user_id.clone()?)))
        .collect()
}

/// 审批快照上的库存调整申请人条件；不解释仓库授权。
#[derive(Debug, Clone, PartialEq, Eq)]
struct AdjustmentSnapshotReadFilter {
    /// 调整单主键；`None` 不按对象收窄，空集合表示无命中。
    business_object_ids: Option<Vec<String>>,
    /// 快照 `submitted_by`；`None` 不按申请人收窄，空集合表示无命中。
    submitted_by_ids: Option<Vec<String>>,
    /// 页码（1 起）。
    page: u64,
    /// 单页条数。
    page_size: u32,
}

impl Default for AdjustmentSnapshotReadFilter {
    fn default() -> Self {
        Self { business_object_ids: None, submitted_by_ids: None, page: 1, page_size: 100 }
    }
}

impl QueryFilter for AdjustmentSnapshotReadFilter {
    fn to_doc(&self) -> Document {
        let mut filter = doc! {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "document_type": "stock_adjustment",
        };
        insert_ids(&mut filter, "business_object_id", self.business_object_ids.as_ref());
        insert_ids(&mut filter, "payload.submitted_by", self.submitted_by_ids.as_ref());
        filter
    }
}

impl Pagination for AdjustmentSnapshotReadFilter {
    fn page_and_size(&self) -> (u64, u64) {
        (self.page, u64::from(self.page_size))
    }
}

// 将可选身份列表直接写入 BSON 条件，空列表保持无命中语义。
fn insert_ids(filter: &mut Document, field: &str, ids: Option<&Vec<String>>) {
    if let Some(ids) = ids {
        filter.insert(field, doc! { "$in": ids.as_slice() });
    }
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{Bson, doc};
    use persistence_core::QueryFilter;

    use super::AdjustmentSnapshotReadFilter;

    #[test]
    fn snapshot_filter_keeps_stock_adjustment_and_applicant_ids() {
        let filter = AdjustmentSnapshotReadFilter {
            business_object_ids: Some(vec!["adj-1".into()]),
            submitted_by_ids: Some(vec!["applicant-1".into()]),
            ..Default::default()
        };
        let document = filter.to_doc();
        assert_eq!(document.get_str("document_type").unwrap(), "stock_adjustment");
        assert_eq!(document.get_document("business_object_id").unwrap(), &doc! { "$in": ["adj-1"] });
        assert_eq!(document.get_document("payload.submitted_by").unwrap(), &doc! { "$in": ["applicant-1"] });

        let empty = AdjustmentSnapshotReadFilter { submitted_by_ids: Some(Vec::new()), ..Default::default() };
        assert_eq!(
            empty.to_doc().get_document("payload.submitted_by").unwrap().get_array("$in").unwrap(),
            &Vec::<Bson>::new()
        );
    }
}
