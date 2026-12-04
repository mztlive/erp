//! 已授权销售查询共用的客户名称补齐与关键词解析。

use std::collections::{HashMap, HashSet};

use erp_contract::ContractExt;
use erp_contract::repository::prelude::*;
use erp_core::ids::CustomerAccountId;
use erp_customer::CustomerExt;
use erp_customer::repository::prelude::*;
use erp_party::PartyExt;
use erp_sales::repository::sales_order::SalesOrderSearch;
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;

// 补齐销售列表客户名称的展示名称时，只按已授权销售当前页引用的客户读取名称，不产生客户目录候选。
//
// 调用参数：
// * `customer_ids` - 当前页销售客户身份
// * `executor` - 当前读取用例的执行器。
//
// 返回现行主体名称映射；缺失客户或主体资料保持缺失。
//
// 客户或主体仓储查询失败时返回错误。
pub(super) async fn customer_names_batch(
    db: &Database,
    customer_ids: &[String],
    executor: &mut dyn Executor,
) -> Result<HashMap<String, String>> {
    let ids = customer_ids
        .iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .map(CustomerAccountId::new)
        .collect::<Vec<_>>();
    let customers = db.customer_accounts().find_accounts_by_ids(&ids, executor).await?;
    let (_, revisions) = db
        .party()
        .list_with_current_revisions(
            &customers.iter().map(|customer| customer.party_id.clone()).collect::<Vec<_>>(),
            executor,
        )
        .await?;

    let names = revisions
        .into_iter()
        .map(|revision| (revision.party_id.to_string(), revision.legal_name))
        .collect::<HashMap<_, _>>();
    Ok(customers
        .into_iter()
        .filter_map(|customer| {
            names.get(customer.party_id.as_ref()).cloned().map(|name| (customer.base.id, name))
        })
        .collect())
}

// 读取销售单时，在分页前经拥有领域解析客户名称、合同号；空关键词不读取关联表。
//
// 调用参数：
// q 为可选关键词，executor 为当前读取用例的执行器。
//
// 返回销售域中性的搜索条件；空关键词得到默认条件。
//
// 失败边界：
// 客户、主体或合同关联读取失败时整次查询失败。
pub(super) async fn keyword_search(
    db: &Database,
    q: Option<&str>,
    executor: &mut dyn Executor,
) -> Result<SalesOrderSearch> {
    let Some(q) = application_core::normalized_text(q) else {
        return Ok(Default::default());
    };
    let party_ids = db
        .party()
        .matching_current_party_ids_by_name(&q, executor)
        .await?
        .into_iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>();
    let customer_ids = db.customer_accounts().matching_ids_by_parties(&party_ids, executor).await?;

    let contract_ids = db.contracts().matching_ids_by_number(&q, executor).await?;
    Ok(SalesOrderSearch { q: Some(q), customer_ids, contract_ids })
}
