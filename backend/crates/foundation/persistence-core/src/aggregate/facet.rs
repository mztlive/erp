//! 在同一聚合中分别取当前页和完整匹配数。
use mongodb::Collection;
use mongodb::bson::{Document, doc};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::{Executor, PageResult, Result};

#[derive(Deserialize)]
struct Facet<T> {
    items: Vec<T>,
    count: Vec<Total>,
}

#[derive(Deserialize)]
struct Total {
    total: i64,
}

/// 在仓储提供的资格与筛选之后执行稳定排序、分页及总数统计；查询始终使用原执行器。
pub async fn facet_page<T: DeserializeOwned + Send + Sync>(
    collection: &Collection<T>,
    mut stages: Vec<Document>,
    sort: Document,
    skip: i64,
    limit: u32,
    executor: &mut dyn Executor,
) -> Result<PageResult<T>> {
    stages.push(doc! {"$sort":sort});
    stages.push(
        doc! {"$facet":{"items":[{"$skip":skip},{"$limit":i64::from(limit)}],"count":[{"$count":"total"}]}},
    );
    let pages = super::rows(&collection.clone_with_type::<Facet<T>>(), stages, executor).await?;
    Ok(match pages.into_iter().next() {
        Some(page) => PageResult { items: page.items, total: page.count.first().map_or(0, |row| row.total) },
        None => PageResult { items: Vec::new(), total: 0 },
    })
}
