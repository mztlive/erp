//! 开放异常工作项的处理人与业务对象归属。
use std::collections::HashMap;
use std::num::NonZeroU32;

use mongodb::Database;
use persistence_core::{Executor, Result};

use super::{WorkItemFilter, WorkItemRepositoryExt};
use crate::{WorkItemExt, WorkItemStatus, WorkItemType};

/// 返回每个业务对象按任务创建顺序匹配的首个开放异常处理人。
pub async fn owners(
    db: &Database,
    object_type: &str,
    object_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, String>> {
    let mut handlers = HashMap::new();
    for id in object_ids {
        let tasks = db.work_items().list_active_by_object(object_type, id, executor).await?;
        let owner = tasks
            .into_iter()
            .filter(|task| {
                matches!(
                    task.work_item_type,
                    WorkItemType::IntegrationResultUnknown | WorkItemType::BusinessException
                )
            })
            .find_map(|task| task.owner_user_id.filter(|id| !id.is_empty()));
        if let Some(owner) = owner {
            handlers.entry(id.clone()).or_insert(owner);
        }
    }
    Ok(handlers)
}

/// 返回指定处理人承担的开放异常工作项对应的业务对象。
pub async fn object_ids(
    db: &Database,
    object_type: &str,
    handlers: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<String>> {
    if handlers.is_empty() {
        return Ok(Vec::new());
    }
    let filter = WorkItemFilter {
        work_item_types: vec![WorkItemType::IntegrationResultUnknown, WorkItemType::BusinessException],
        statuses: vec![WorkItemStatus::Open],
        managed_owner_ids: Some(handlers.to_vec()),
        object_access_shapes: Some(vec![
            (WorkItemType::IntegrationResultUnknown, object_type.to_string()),
            (WorkItemType::BusinessException, object_type.to_string()),
        ]),
        page: 1,
        page_size: 100,
        sort_by: Some("created_at".into()),
        sort_ascending: true,
        ..WorkItemFilter::default()
    };
    let batch = NonZeroU32::new(100).expect("异常任务扫描批次");
    let mut offset = 0;
    let mut ids = Vec::new();
    loop {
        let rows = db.work_items().scan_work_item_batch(&filter, offset, batch, executor).await?;
        let count = rows.len() as u64;
        ids.extend(
            rows.into_iter()
                .filter(|row| row.business_object_type == object_type && !row.business_object_id.is_empty())
                .map(|row| row.business_object_id),
        );
        if count < u64::from(batch.get()) {
            break;
        }
        offset = offset.saturating_add(count);
    }
    ids.sort();
    ids.dedup();
    Ok(ids)
}
