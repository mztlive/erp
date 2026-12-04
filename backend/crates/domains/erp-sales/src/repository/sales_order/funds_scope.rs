//! 财务读取凭证的固定销售单来源投影。
use erp_identity::CompiledAccess;
use erp_identity::entity::authorization::RelationKey;
use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::Executor;
use serde::Deserialize;

use crate::repository::SalesOrderExt;

/// 读取实际来源中可见对象的身份与版本，详情资料需要独立授权。
pub async fn versions(
    db: &Database,
    root: &CompiledAccess,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<persistence_core::aggregate::IdVersion>> {
    root.ensure_current(executor)?;
    let relation = RelationKey::parse("sales_source")?;
    let scope = root.source_id_stages(&relation, "sales_order", Database::SALES_ORDERS)?;
    let rows =
        persistence_core::aggregate::id_versions(&db.sales_orders().collection(), ids, scope, executor)
            .await?;
    root.ensure_current(executor)?;
    Ok(rows)
}

/// 资金来源所需的销售责任投影；不包含销售商品明细或金额。
#[derive(Debug, Deserialize)]
pub struct SalesSourceFact {
    pub id: String,
    pub version: u64,
    pub owner_user_id: String,
    pub business_org_unit_id: String,
    pub document_no: String,
}

/// 在原财务凭证上返回精确销售来源的责任人和业务版本。
pub async fn sales_fact(
    db: &Database,
    root: &CompiledAccess,
    id: &str,
    executor: &mut dyn Executor,
) -> Result<Option<SalesSourceFact>> {
    root.ensure_current(executor)?;
    let scope =
        root.source_id_stages(&RelationKey::parse("sales_source")?, "sales_order", Database::SALES_ORDERS)?;
    let mut pipeline = vec![doc! {"$match":{"id":id}}];
    pipeline.extend_from_slice(scope);
    pipeline.extend([sales_fact_projection(), doc! {"$limit":1}]);
    let rows = persistence_core::aggregate::rows(
        &db.sales_orders().collection().clone_with_type::<SalesSourceFact>(),
        pipeline,
        executor,
    )
    .await?;
    root.ensure_current(executor)?;
    Ok(rows.into_iter().next())
}
// 组装财务来源范围的聚合管道时，固定投影只开放资金关联需要的责任元数据。
fn sales_fact_projection() -> Document {
    doc! {"$project": {"_id":0, "id":1, "version":1, "owner_user_id":"$sales_owner_user_id", "business_org_unit_id":1, "document_no":"$order_no"}}
}

/// 关联有效的来源记录，只交付责任元数据及独立的筛选结果。
pub fn lookup(reference: Bson, output: &str, allowed_stages: Vec<Document>) -> Vec<Document> {
    persistence_core::aggregate::linked_projection(
        <Database as SalesOrderExt>::SALES_ORDERS,
        reference,
        output,
        sales_fact_projection(),
        allowed_stages,
    )
}

/// 将可选负责人和组织身份限制在本域实际的责任字段。
pub fn responsibility_filter(owners: Option<&[String]>, organizations: Option<&[String]>) -> Document {
    persistence_core::aggregate::optional_id_filter([
        ("sales_owner_user_id", owners),
        ("business_org_unit_id", organizations),
    ])
}

#[cfg(test)]
mod tests {
    use mongodb::bson::deserialize_from_document;

    use super::*;

    #[test]
    fn sales_fact_decodes_only_metadata_and_requires_its_business_version() {
        let row = doc! {"id":"sale", "version":2_i64,"owner_user_id":"sales", "business_org_unit_id":"org", "document_no":"SO1"};
        let fact = deserialize_from_document::<SalesSourceFact>(row.clone()).unwrap();
        assert_eq!((fact.id.as_str(), fact.version, fact.document_no.as_str()), ("sale", 2, "SO1"));

        let mut missing = row;
        missing.remove("version");
        assert!(deserialize_from_document::<SalesSourceFact>(missing).is_err());
    }
}
