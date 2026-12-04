//! 财务读取凭证的固定采购单来源投影。
use erp_identity::CompiledAccess;
use erp_identity::entity::authorization::RelationKey;
use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::Executor;

use crate::repository::PurchaseOrderExt;

/// 读取实际来源中可见对象的身份与版本，详情资料需要独立授权。
pub async fn versions(
    db: &Database,
    root: &CompiledAccess,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<persistence_core::aggregate::IdVersion>> {
    root.ensure_current(executor)?;
    let relation = RelationKey::parse("purchase_source")?;
    let scope = root.source_id_stages(&relation, "purchase_order", Database::PURCHASE_ORDERS)?;
    let rows =
        persistence_core::aggregate::id_versions(&db.purchase_orders().collection(), ids, scope, executor)
            .await?;
    root.ensure_current(executor)?;
    Ok(rows)
}

/// 关联有效的来源记录，只交付责任元数据及独立的筛选结果。
pub fn lookup(reference: Bson, output: &str, allowed_stages: Vec<Document>) -> Vec<Document> {
    persistence_core::aggregate::linked_projection(
        <Database as PurchaseOrderExt>::PURCHASE_ORDERS,
        reference,
        output,
        doc! { "$project": { "_id": 0, "id": 1, "owner_user_id": normalized_owner(),
        "business_org_unit_id": 1, "version": 1, "document_no": "$purchase_no" } },
        allowed_stages,
    )
}

/// 将可选负责人和组织身份限制在本域实际的责任字段。
pub fn responsibility_filter(owners: Option<&[String]>, organizations: Option<&[String]>) -> Document {
    persistence_core::aggregate::optional_id_filter([
        ("owner_user_id", owners),
        ("business_org_unit_id", organizations),
    ])
}

// 采购单存量空白负责人沿用领域的空值口径。
fn normalized_owner() -> Bson {
    let whitespace = " \t\n\r\u{000b}\u{000c}\u{0085}\u{00a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}";
    doc! { "$cond": [ { "$eq": [ { "$trim": { "input": { "$ifNull": ["$owner_user_id", ""] },
    "chars": whitespace } }, ""] }, Bson::Null, "$owner_user_id" ] }
    .into()
}
