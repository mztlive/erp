//! 客户业务归属筛选与 identity 授权查询执行。
#![allow(async_fn_in_trait)]
use erp_identity::entity::authorization::{QueryModel, QueryOutput};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, QueryFilter, aggregate};
use serde::Deserialize;

use super::CustomerExt;
use super::customer::{CustomerAccountFilter, CustomerAccountRow};
#[cfg(test)]
use crate::Error;
use crate::entity::customer::CustomerAccount;
use crate::{CustomerAccess, CustomerResolvedScope, Result};

/// 在完整授权条件内读取指定客户，缺失与不可读使用相同错误。
///
/// # 参数
/// db、id 为实际客户集合与主键；context、executor 属于当前读取阶段。
///
/// 本次完整数据规则允许读取的客户实体。
///
/// 模型、阶段或有效期不符时拒绝；无可见记录返回 NotFound。
pub async fn authorized_customer(
    db: &Database,
    id: &str,
    context: &CustomerResolvedScope,
    executor: &mut dyn Executor,
) -> Result<CustomerAccount> {
    let access = &context.compiled;
    ensure_model(access.model(), "customer", Database::CUSTOMER_ACCOUNTS)?;
    access.ensure_current(executor)?;

    let collection = db.customer_accounts().collection();
    let options = FindOptions::builder().limit(1).build();
    let rows =
        aggregate::find(&collection, doc! {"id":id}, options, access.stages().to_vec(), executor).await?;

    access.ensure_current(executor)?;
    rows.into_iter().next().ok_or_else(crate::error::messages::shared::customer_not_found)
}

// 客户仓储只消费本集合、主键和完整对象粒度的固定查询模型。
fn ensure_model(model: &QueryModel, resource: &str, collection: &str) -> Result<()> {
    if model.resource != resource
        || model.collection != collection
        || model.id_field != "id"
        || model.output != QueryOutput::Object
    {
        return Err(crate::error::messages::scope::customer_query_mismatch());
    }
    Ok(())
}

/// 当前主责客户业务筛选；授权条件由 identity 凭证提供。
#[derive(Debug, Clone, Default)]
pub struct CustomerReadScope {
    pub owned_customer_ids: Vec<String>,
}
/// 跨页校验使用的客户身份和版本，不包含展示字段。
#[derive(Debug, Deserialize)]
pub struct CustomerVersion {
    /// 客户稳定主键。
    pub id: String,
    /// 客户乐观锁版本。
    pub version: u64,
}

/// 在相同完整授权管道内执行客户分页与计数。
///
/// # 参数
/// db、filter 为客户仓储及业务筛选，context、port 为本阶段授权，executor 为原事务。
///
/// 完整授权范围内的客户页。
///
/// 凭证失效、数据库失败或数值越界时拒绝。
pub async fn authorized_page(
    db: &Database,
    filter: &CustomerAccountFilter,
    context: &CustomerResolvedScope,
    _port: &CustomerAccess,
    executor: &mut dyn Executor,
) -> Result<PageResult<CustomerAccountRow>> {
    let compiled = &context.compiled;
    ensure_model(compiled.model(), "customer", Database::CUSTOMER_ACCOUNTS)?;
    compiled.ensure_current(executor)?;

    let collection = db.customer_accounts().collection().clone_with_type::<CustomerAccountRow>();
    let options = filter.page_options();
    let items =
        aggregate::find(&collection, filter.to_doc(), options, compiled.stages().to_vec(), executor).await?;
    let total = aggregate::count(&collection, filter.to_doc(), compiled.stages().to_vec(), executor).await?;

    compiled.ensure_current(executor)?;
    let total = i64::try_from(total).map_err(|_| crate::error::messages::scope::customer_invalid())?;
    Ok(PageResult { items, total })
}

/// 在业务条件收窄后读取完整授权客户身份版本。
///
/// # 参数
/// db、filter 为客户仓储及筛选，context、port 为本阶段授权，executor 为原事务。
///
/// 有界、稳定排序的授权客户版本。
///
/// 数据库或凭证复验失败时拒绝；超限由调用方整体拒绝。
pub async fn authorized_versions(
    db: &Database,
    filter: &CustomerAccountFilter,
    context: &CustomerResolvedScope,
    _port: &CustomerAccess,
    executor: &mut dyn Executor,
) -> Result<Vec<CustomerVersion>> {
    let compiled = &context.compiled;
    ensure_model(compiled.model(), "customer", Database::CUSTOMER_ACCOUNTS)?;
    compiled.ensure_current(executor)?;

    let mut stages = vec![doc! {"$match": filter.to_doc()}];
    stages.extend_from_slice(compiled.stages());
    stages.extend([
        doc! {"$sort": {"id": 1}},
        doc! {"$project": {"id": 1, "version": 1}},
        doc! {"$limit": 10001},
    ]);
    let collection = db.customer_accounts().collection().clone_with_type::<CustomerVersion>();
    let rows = aggregate::rows(&collection, stages, executor).await?;

    compiled.ensure_current(executor)?;
    Ok(rows)
}

/// 生成退款记录到其客户账户的完整授权关联阶段。
pub fn refund_customer_lookup(customer_stages: &[Document]) -> Document {
    let mut source = vec![doc! {
        "$match": {
            "deleted_at": entity_core::NOT_DELETED_TIMESTAMP_BSON,
            "$expr": { "$eq": ["$id", "$$refund_customer_id"] },
        }
    }];
    source.extend_from_slice(customer_stages);
    source.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);
    doc! {
        "$lookup": {
            "from": <Database as CustomerExt>::CUSTOMER_ACCOUNTS,
            "let": { "refund_customer_id": "$customer_id" },
            "pipeline": source,
            "as": "__auth_customer",
        }
    }
}

#[cfg(test)]
mod tests {
    use erp_identity::entity::authorization::QueryModelKey;

    use super::*;

    #[test]
    fn authorized_page_uses_bounded_paging_and_stable_sort_fallback() {
        let filter = CustomerAccountFilter {
            page: 3,
            page_size: 20,
            sort_by: Some("untrusted_field".into()),
            sort_ascending: false,
            ..Default::default()
        };
        let options = filter.page_options();
        assert_eq!(options.skip, Some(40));
        assert_eq!(options.limit, Some(20));
        assert_eq!(options.sort, Some(doc! {"created_at": -1, "id": -1}));
        assert!(options.projection.unwrap().contains_key("id"));
    }

    #[test]
    fn customer_repository_rejects_foreign_collection_and_partial_output() {
        let model = QueryModel {
            key: QueryModelKey::parse("customer_accounts").unwrap(),
            resource: "customer".into(),
            collection: Database::CUSTOMER_ACCOUNTS.into(),
            id_field: "id".into(),
            output: QueryOutput::Object,
            facts: Default::default(),
        };
        assert!(ensure_model(&model, "customer", Database::CUSTOMER_ACCOUNTS).is_ok());
        for wrong in [
            QueryModel { resource: "supplier".into(), ..model.clone() },
            QueryModel { collection: Database::CUSTOMER_ASSIGNMENTS.into(), ..model.clone() },
            QueryModel { id_field: "customer_id".into(), ..model.clone() },
            QueryModel { output: QueryOutput::Existence { fields: ["id".into()].into() }, ..model },
        ] {
            assert!(matches!(
                ensure_model(&wrong, "customer", Database::CUSTOMER_ACCOUNTS),
                Err(Error::ValidationError(_))
            ));
        }
    }
}
