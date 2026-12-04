//! 门户账号绑定与安全账号字段的联合分页查询。
use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, PageResult, Result, aggregate};

use super::PortalIdentityExt;
use crate::PortalAccountView;
use crate::repository::AccessControlExt;

/// 仅列出指定供应商的未删除绑定；账号启停状态与文字筛选在分页和计数之前生效。
pub async fn accounts_page(
    db: &Database,
    supplier_id: &str,
    search: Option<&str>,
    active: Option<bool>,
    skip: i64,
    limit: u32,
    executor: &mut dyn Executor,
) -> Result<PageResult<PortalAccountView>> {
    let mut stages = account_pipeline(supplier_id, db.accounts().collection().name());
    if let Some(active) = active {
        stages.push(doc! {"$match":{"active":active}});
    }
    if let Some(q) = search {
        let pattern = regex::escape(q);
        stages.push(doc! {"$match":{"$or":[{"account":{"$regex":&pattern,"$options":"i"}},{"name":{"$regex":pattern,"$options":"i"}}]}});
    }
    aggregate::facet_page(
        &db.portal_bindings().collection().clone_with_type(),
        stages,
        doc! {"account":1,"account_id":1},
        skip,
        limit,
        executor,
    )
    .await
}
// 组装门户账号与定向开放管理的聚合管道时，只从供应商绑定联查外部账号，停用仍可被管理。
fn account_pipeline(supplier_id: &str, accounts: &str) -> Vec<Document> {
    vec![
        doc! {"$match":{"supplier_id":supplier_id,"deleted_at":NOT_DELETED_TIMESTAMP_BSON}},
        doc! {"$lookup":{"from":accounts,"localField":"account_id","foreignField":"id","as":"account"}},
        doc! {"$unwind":"$account"},
        doc! {"$match":{"account.kind":"supplier","account.deleted_at":NOT_DELETED_TIMESTAMP_BSON}},
        doc! {"$project":{"_id":0,"account_id":1,"account":"$account.account","name":"$account.name","supplier_id":1,"role":1,"active":{"$and":["$active",{"$eq":["$account.status","active"]}]},"account_version":"$account.version","binding_version":"$version"}},
    ]
}
