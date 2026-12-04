//! 按有效记录身份关联一份固定投影，并单独保留该记录是否满足筛选。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::bson::{Bson, Document, doc};

/// 精确匹配有效记录的单值外键。普通 Mongo 字段等值查询也会匹配数组成员。
pub fn active_reference_match(field: &str, id: &str) -> Document {
    doc! {"$match": {
        "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
        "$expr": {"$eq": [format!("${field}"), {"$literal": id}]},
    }}
}

/// 从有效关联记录提取指定投影，在独立分支执行过滤。缺失记录的投影为空，匹配标记为假。
pub fn linked_projection(
    collection: &str,
    local_expression: Bson,
    as_field: &str,
    projection: Document,
    mut allowed_stages: Vec<Document>,
) -> Vec<Document> {
    let reference = format!("${as_field}");
    let allowed = format!("{as_field}_allowed");

    allowed_stages.push(doc! { "$project": { "_id": 0, "id": 1 } });
    vec![
        doc! { "$lookup": { "from": collection, "let": { "source_id": local_expression },
        "pipeline": [
            { "$match": { "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                "$expr": { "$eq": ["$id", "$$source_id"] } } },
            { "$facet": {
                "facts": [projection],
                "allowed": allowed_stages,
            } },
        ], "as": as_field } },
        doc! { "$set": { as_field: { "$arrayElemAt": [&reference, 0] } } },
        doc! { "$set": { allowed: { "$gt": [{ "$size": format!("{reference}.allowed") }, 0] },
        as_field: { "$arrayElemAt": [format!("{reference}.facts"), 0] } } },
    ]
}

/// 合并可选的身份集合筛选，显式传入的空集合不匹配任何记录。
pub fn optional_id_filter<const N: usize>(fields: [(&str, Option<&[String]>); N]) -> Document {
    let mut filter = Document::new();
    for (field, ids) in fields {
        if let Some(ids) = ids {
            filter.insert(field, doc! { "$in": ids });
        }
    }
    filter
}
