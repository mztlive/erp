//! 财务集合的跨域只读投影。调用方组合实际外域来源阶段。
use mongodb::bson::{Bson, Document, doc};
pub mod accounts;
pub mod allocation;
pub mod cash_sources;
pub mod invoice;
pub mod invoice_sources;
pub mod payment;
pub mod receipt;
/// 按引用字段关联有效财务记录并返回指定投影。
fn lookup(
    collection: &str,
    field: &str,
    target: &str,
    output: &str,
    extra: Document,
    projection: Document,
) -> Document {
    doc! { "$lookup": { "from": collection, "let": { "linked": format!("${field}") }, "pipeline": [
        { "$match": { "$and": [{ "deleted_at": 0_i64, "$expr": { "$eq": [format!("${target}"), "$$linked"] } }, extra] } },
        { "$project": projection }
    ], "as": output } }
}

// 缺少关联时返回空值，保留与零分配的区别。
fn first(path: &str) -> Bson {
    doc! { "$ifNull": [{ "$arrayElemAt": [format!("${path}"), 0] }, Bson::Null] }.into()
}
