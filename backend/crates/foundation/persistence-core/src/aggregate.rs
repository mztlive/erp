//! 带调用方执行器的聚合读取；阶段顺序由拥有集合的仓储确定。
mod cursor;
mod facet;
mod linked;
pub use cursor::RowCursor;
pub use facet::facet_page;
pub use linked::{active_reference_match, linked_projection, optional_id_filter};
use mongodb::action::Aggregate;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use mongodb::{ClientSession, Collection};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::executor::session;
use crate::raw_cursor::{self, RawRowCursor};
use crate::{Executor, Result};

/// 用调用方的执行器运行仓储组装的完整聚合管道，收集并解码所有结果。事务游标继续借原会话，不结束当前读取阶段；
/// 查询、取数或解码失败向上返回。
pub async fn rows<T: DeserializeOwned + Send + Sync>(
    collection: &Collection<T>,
    pipeline: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Vec<T>> {
    let mut session = session(executor);
    let mut cursor = open_raw_aggregate(collection.aggregate(pipeline), session.as_deref_mut()).await?;
    let mut rows = Vec::new();
    while let Some(row) = cursor.next(session.as_deref_mut()).await? {
        rows.push(raw_cursor::decode(row)?);
    }
    Ok(rows)
}

async fn open_raw_aggregate(
    operation: Aggregate<'_>,
    session: Option<&mut ClientSession>,
) -> Result<RawRowCursor> {
    let operation = operation.with_type();
    Ok(match session {
        Some(session) => RawRowCursor::Transactional(operation.session(session).await?),
        None => RawRowCursor::Independent(operation.await?),
    })
}

/// 在仓储提供的关联阶段之后依次追加筛选、排序、分页和投影，让过滤看到关联后的数据且只分页最终匹配项。
/// 沿用本次读取执行器；偏移超出 `i64` 或查询、解码失败时返回错误。
pub async fn find<T: DeserializeOwned + Send + Sync>(
    collection: &Collection<T>,
    filter: Document,
    options: FindOptions,
    mut prefix: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<Vec<T>> {
    prefix.push(doc! { "$match": filter });
    if let Some(sort) = options.sort {
        prefix.push(doc! { "$sort": sort });
    }
    if let Some(skip) = options.skip.filter(|v| *v > 0) {
        let skip = i64::try_from(skip).map_err(|_| crate::Error::pagination_offset_overflow())?;
        prefix.push(doc! { "$skip": skip });
    }
    if let Some(limit) = options.limit.filter(|v| *v > 0) {
        prefix.push(doc! { "$limit": limit });
    }
    if let Some(projection) = options.projection {
        prefix.push(doc! { "$project": projection });
    }

    rows(collection, prefix, executor).await
}

#[derive(Deserialize)]
struct Count {
    count: u64,
}

/// 为关联查询的分页统计复用同一前置管道和最终筛选，不应用分页；用原执行器计数，没有结果时返回零。
pub async fn count<T: Send + Sync>(
    collection: &Collection<T>,
    filter: Document,
    mut prefix: Vec<Document>,
    executor: &mut dyn Executor,
) -> Result<u64> {
    prefix.extend([doc! { "$match": filter }, doc! { "$count": "count" }]);
    Ok(rows(&collection.clone_with_type::<Count>(), prefix, executor).await?.first().map_or(0, |r| r.count))
}

/// 在相同前置筛选和授权阶段上，分别读取最近记录和满足指定状态条件的全量计数。
pub async fn recent_and_count<T: DeserializeOwned + Send + Sync>(
    collection: &Collection<T>,
    mut stages: Vec<Document>,
    limit: u32,
    projection: Document,
    count_match: Document,
    executor: &mut dyn Executor,
) -> Result<crate::PageResult<T>> {
    if limit == 0 {
        return Err(crate::Error::EntityMetadataOutOfRange("recent_limit"));
    }
    stages.push(recent_facet(limit, projection, count_match));
    #[derive(Deserialize)]
    struct Facet<T> {
        items: Vec<T>,
        matched: Vec<Count>,
    }
    let result = rows(&collection.clone_with_type::<Facet<T>>(), stages, executor).await?;
    Ok(match result.into_iter().next() {
        Some(facet) => crate::PageResult {
            items: facet.items,
            total: i64::try_from(facet.matched.first().map_or(0, |v| v.count))
                .map_err(|_| crate::Error::EntityMetadataOutOfRange("recent_count"))?,
        },
        None => crate::PageResult { items: Vec::new(), total: 0 },
    })
}

fn recent_facet(limit: u32, projection: Document, count_match: Document) -> Document {
    doc! {"$facet": {
        "items": [{"$sort":{"created_at":-1,"id":-1}},{"$limit":i64::from(limit)},{"$project":projection}],
        "matched": [{"$match":count_match},{"$count":"count"}]
    }}
}

/// 领域对象的持久身份及其并发版本。
#[derive(Debug, Deserialize)]
pub struct IdVersion {
    pub id: String,
    pub version: u64,
}

/// 在固定集合内按身份筛选，用授权阶段过滤后读取身份及版本。
pub async fn id_versions<T: Send + Sync>(
    collection: &Collection<T>,
    ids: &[String],
    scope: &[Document],
    executor: &mut dyn Executor,
) -> Result<Vec<IdVersion>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut pipeline = vec![doc! {"$match":{"id":{"$in":ids}}}];
    pipeline.extend_from_slice(scope);
    pipeline.extend([doc! {"$project":{"_id":0,"id":1,"version":1}}, doc! {"$sort":{"id":1}}]);
    rows(&collection.clone_with_type::<IdVersion>(), pipeline, executor).await
}

#[cfg(test)]
mod tests {
    use mongodb::bson::{doc, serialize_to_raw_document_buf};
    use mongodb::error::ErrorKind;

    use super::Count;
    use crate::Error;
    use crate::raw_cursor::decode;

    #[test]
    fn recent_limit_applies_only_to_rows() {
        let facet = super::recent_facet(5, doc! {"id":1}, doc! {"active":true});
        let parts = facet.get_document("$facet").unwrap();
        assert_eq!(
            parts.get_array("matched").unwrap()[0].as_document(),
            Some(&doc! {"$match":{"active":true}})
        );
        assert_eq!(parts.get_array("items").unwrap()[1].as_document(), Some(&doc! {"$limit":5_i64}));
    }

    #[test]
    fn aggregate_count_decodes_both_bson_integer_widths() {
        let cases = [(doc! { "count": 1_i32 }, 1), (doc! { "count": 2_147_483_648_i64 }, 2_147_483_648)];
        for (row, expected) in cases {
            let count = decode::<Count>(&serialize_to_raw_document_buf(&row).unwrap()).unwrap();
            assert_eq!(count.count, expected);
        }
    }

    #[test]
    fn aggregate_count_rejects_invalid_values() {
        for row in [doc! {}, doc! { "count": -1_i32 }, doc! { "count": "1" }] {
            let raw = serialize_to_raw_document_buf(&row).unwrap();
            assert!(
                matches!(decode::<Count>(&raw), Err(Error::DatabaseError(error)) if matches!(error.kind.as_ref(), ErrorKind::Bson(_)))
            );
        }
    }
}
