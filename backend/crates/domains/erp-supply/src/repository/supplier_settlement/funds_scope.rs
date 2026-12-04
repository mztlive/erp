//! 财务读取凭证的固定结算单来源投影。
use erp_identity::CompiledAccess;
use erp_identity::entity::authorization::RelationKey;
use erp_query_error::Result;
use mongodb::Database;
use mongodb::bson::{Bson, Document, doc};
use persistence_core::Executor;

use crate::repository::SupplierSettlementExt;

/// 读取结算来源在财务授权中使用的制单人、组织和版本。
pub async fn source_facts(
    db: &Database,
    ids: &erp_identity::ResourceTargets,
    executor: &mut dyn Executor,
) -> erp_identity::Result<Vec<erp_identity::entity::authorization::ObjectFacts>> {
    use erp_identity::entity::authorization::{FactValue, ObjectFacts};

    use crate::repository::prelude::*;
    let rows = db
        .supplier_settlement_statements()
        .find_statements_by_ids(&ids.ids().iter().cloned().collect::<Vec<_>>(), executor)
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| ObjectFacts {
            resource: "supplier_settlement_statement".into(),
            id: row.base.id,
            version: row.base.version.to_string(),
            owner_id: FactValue::Known(Some(row.prepared_by)),
            org_unit_id: FactValue::Known(Some(row.business_org_unit_id)),
            ..Default::default()
        })
        .collect())
}

/// 读取实际来源中可见对象的身份与版本，详情资料需要独立授权。
pub async fn versions(
    db: &Database,
    root: &CompiledAccess,
    ids: &[String],
    executor: &mut dyn Executor,
) -> Result<Vec<persistence_core::aggregate::IdVersion>> {
    root.ensure_current(executor)?;
    let relation = RelationKey::parse("settlement_source")?;
    let scope = root.source_id_stages(
        &relation,
        "supplier_settlement_statement",
        Database::SUPPLIER_SETTLEMENT_STATEMENTS,
    )?;
    let rows = persistence_core::aggregate::id_versions(
        &db.supplier_settlement_statements().collection(),
        ids,
        scope,
        executor,
    )
    .await?;
    root.ensure_current(executor)?;
    Ok(rows)
}

/// 关联有效的来源记录，只交付责任元数据及独立的筛选结果。
pub fn lookup(reference: Bson, output: &str, allowed_stages: Vec<Document>) -> Vec<Document> {
    persistence_core::aggregate::linked_projection(
        <Database as SupplierSettlementExt>::SUPPLIER_SETTLEMENT_STATEMENTS,
        reference,
        output,
        doc! { "$project": { "_id": 0, "id": 1, "owner_user_id": "$prepared_by",
        "business_org_unit_id": 1, "version": 1, "document_no": "$statement_no" } },
        allowed_stages,
    )
}

/// 将可选负责人和组织身份限制在本域实际的责任字段。
pub fn responsibility_filter(owners: Option<&[String]>, organizations: Option<&[String]>) -> Document {
    persistence_core::aggregate::optional_id_filter([
        ("prepared_by", owners),
        ("business_org_unit_id", organizations),
    ])
}
