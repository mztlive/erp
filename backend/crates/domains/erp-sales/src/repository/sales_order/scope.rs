//! identity 编译凭证在销售仓储的执行载体；不解释权限规则。
use std::sync::Arc;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_identity::entity::authorization::QueryOutput;
use erp_identity::{AuthorizationService, CompiledAccess};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, Repository, aggregate};

use crate::Result;
use crate::repository::SalesOrderExt;

/// 必须持有完整授权凭证的仓储读取载体。
#[derive(Clone)]
pub struct SalesReadScope {
    access: Arc<CompiledAccess>,
    authorization: Arc<AuthorizationService>,
}
impl std::fmt::Debug for SalesReadScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SalesReadScope").field("access", &self.access).finish()
    }
}
impl SalesReadScope {
    /// 绑定本次 identity 编译结果和同一服务。
    /// 结果：仅用于当前事务读取的执行载体。
    /// 失败条件：执行前后须复验。
    ///
    /// 输入约定：access 为完整销售模型凭证，authorization 为生成它的服务。
    pub fn from_compiled(access: Arc<CompiledAccess>, authorization: Arc<AuthorizationService>) -> Self {
        Self { access, authorization }
    }
    /// 提供 identity 编译的完整授权阶段；仓储在分页或计数前应用，不能替换成业务筛选。
    /// 结果：identity 生成的完整阶段。
    pub fn stages(&self) -> Vec<Document> {
        self.access.stages().to_vec()
    }
    /// 组装分页查询的前置阶段，先应用业务条件和完整授权，再排序或分页。
    /// 结果：查询前缀。
    ///
    /// 输入约定：filter 仅包含业务筛选。
    pub fn lookup_after(&self, filter: Document) -> Vec<Document> {
        let mut stages = vec![doc! {"$match": filter}];
        stages.extend(self.stages());
        stages
    }
    /// 按关联行的实际单个销售来源执行完整授权，不预载来源集合。
    /// 结果：来源存在且完整授权命中时保留关联行，不增加根记录数量。
    /// 失败条件：执行前后由调用仓储复验凭证。
    ///
    /// 输入约定：source_field 为关联行中保存单个销售单身份的固定业务字段。
    pub fn related_stages(&self, source_field: &str) -> Vec<Document> {
        related_sales_stages(source_field, self.stages())
    }
    /// 查询前后用原执行器校验读取模型、执行边界和凭证有效期；此项检查不访问数据库。
    /// 结果：模型、边界和期限均符合当前读取时成功。
    /// 模型不匹配、跨阶段或到期时拒绝。
    ///
    /// 输入约定：executor 为生成凭证时的原执行器。
    pub fn ensure_current(&self, executor: &mut dyn Executor) -> crate::Result<()> {
        if self.access.model().collection != Database::SALES_ORDERS
            || self.access.model().output != QueryOutput::Object
        {
            return Err(crate::error::messages::sales_order::query_mismatch());
        }

        self.access.ensure_current(executor)?;
        Ok(())
    }

    /// 交付读取结果前，在原执行器复查此次授权实际依赖的身份、范围及动态事实。
    /// 结果：当前边界、期限及依赖仍有效时成功。
    /// 失败条件：身份、范围或动态依赖失效时拒绝交付。
    ///
    /// 输入约定：executor 为查询时的原执行器。
    pub async fn validate(&self, executor: &mut dyn Executor) -> crate::Result<()> {
        self.ensure_current(executor)?;
        self.authorization.validate(&self.access, executor).await.map_err(Into::into)
    }
}

fn related_sales_stages(source_field: &str, authorization: Vec<Document>) -> Vec<Document> {
    let mut source = vec![doc! {"$match": {"$expr": {"$eq": ["$id", "$$sales_source_id"]}}}];
    source.extend(authorization);
    source.extend([doc! {"$project": {"_id": 0, "id": 1}}, doc! {"$limit": 1}]);

    vec![
        doc! {"$lookup": {
            "from": Database::SALES_ORDERS,
            "let": {"sales_source_id": format!("${source_field}")},
            "pipeline": source,
            "as": "__authorized_sales_source",
        }},
        doc! {"$match": {"__authorized_sales_source.0": {"$exists": true}}},
        doc! {"$unset": "__authorized_sales_source"},
    ]
}
/// 销售单责任范围查询。
#[allow(async_fn_in_trait)]
pub trait SalesOrderRepositoryScopeExt {
    /// 只读取关联销售范围内的身份与版本，避免授权重验装载完整订单。
    /// 返回完整授权范围内的身份和版本，按身份稳定排序。
    /// 传播数据库查询或反序列化失败。
    ///
    /// 输入约定：
    /// - `ids`：关联销售身份，调用方按批次限制大小。
    /// - `scope`：已包含消费入口资格与销售来源范围的完整凭证。
    /// - `executor`：调用方事务执行器。
    async fn scope_order_versions(
        &self,
        ids: &[String],
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesVersion>>;

    /// 按独立授权条件读取销售单，ID 条件不能替换范围交集。
    /// 结果：不存在或不在范围内均返回 None。
    /// 传播数据库读取失败。
    /// 业务边界：仓储不得按登录用户自行推断权限。
    ///
    /// 输入约定：
    /// - `id`：销售单主键
    /// - `scope`：已证明的对象范围
    async fn find_authorized(
        &self,
        id: &str,
        scope: &SalesReadScope,
        executor: &mut dyn persistence_core::Executor,
    ) -> crate::Result<Option<crate::entity::sales_order::SalesOrder>>;
}

impl SalesOrderRepositoryScopeExt for Repository<'_, crate::entity::sales_order::SalesOrder> {
    async fn scope_order_versions(
        &self,
        ids: &[String],
        scope: &SalesReadScope,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesVersion>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        scope.ensure_current(executor)?;

        let result = aggregate::find(
            &self.collection().clone_with_type::<SalesVersion>(),
            doc! { "deleted_at": NOT_DELETED_TIMESTAMP_BSON, "$and": [
                { "id": { "$in": ids } }
            ] },
            FindOptions::builder().projection(doc! { "id": 1, "version": 1 }).sort(doc! { "id": 1 }).build(),
            scope.lookup_after(doc! { "deleted_at": 0, "id": { "$in": ids } }),
            executor,
        )
        .await?;

        scope.ensure_current(executor)?;
        Ok(result)
    }

    async fn find_authorized(
        &self,
        id: &str,
        scope: &SalesReadScope,
        executor: &mut dyn persistence_core::Executor,
    ) -> crate::Result<Option<crate::entity::sales_order::SalesOrder>> {
        scope.ensure_current(executor)?;

        let rows = aggregate::find(
            &self.collection(),
            doc! { "deleted_at": 0, "id": id },
            FindOptions::builder().limit(1).build(),
            scope.lookup_after(doc! { "deleted_at": 0, "id": id }),
            executor,
        )
        .await?;

        scope.ensure_current(executor)?;
        Ok(rows.into_iter().next())
    }
}

/// 跨页校验使用的业务身份和版本，不包含金额及其他展示字段。
#[derive(Debug, serde::Deserialize, Hash)]
pub struct SalesVersion {
    pub id: String,
    pub version: u64,
}

/// 生成关联销售单属于指定客户的查询阶段。
pub fn customer_order_lookup(customer_id: &str) -> Document {
    doc! {
            "$lookup": {
                "from": Database::SALES_ORDERS,
                "let": { "sales_source_id": "$sales_order_id" },
                "pipeline": [
                    {
                        "$match": {
                            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                            "customer_id": customer_id,
                            "$expr": { "$eq": ["$id", "$$sales_source_id"] },
                        }
                    },
                    { "$project": { "_id": 0, "id": 1 } },
                    { "$limit": 1 }
                ],
                "as": "__filter_customer_so",
            }
    }
}

impl SalesReadScope {
    /// 通过退货单上的销售来源匹配有权查看的订单。
    pub fn return_source_lookup(&self) -> Document {
        let mut source = vec![doc! { "$match": { "$expr": { "$eq": ["$id", "$$sales_source_id"] } } }];
        source.extend(self.stages());
        source.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);
        doc! {
            "$lookup": {
                "from": Database::SALES_ORDERS,
                "let": { "sales_source_id": "$sales_order_id" },
                "pipeline": source,
                "as": "__auth_sales_source",
            }
        }
    }
}

/// 生成售后处理单到其来源销售单的完整授权关联阶段。
pub fn refund_order_lookup(sales_stages: &[Document]) -> Document {
    let mut so_pipeline = vec![doc! {
        "$match": {
            "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
            "$expr": { "$eq": ["$id", "$$case_sales_order_id"] },
        }
    }];
    so_pipeline.extend_from_slice(sales_stages);
    so_pipeline.extend([doc! { "$project": { "_id": 0, "id": 1 } }, doc! { "$limit": 1 }]);

    doc! {
        "$lookup": {
            "from": Database::SALES_ORDERS,
            "let": { "case_sales_order_id": "$sales_order_id" },
            "pipeline": so_pipeline,
            "as": "__auth_case_so",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_query_correlates_one_source_then_preserves_every_authorization_stage() {
        let authorization = vec![
            doc! {"$lookup": {"from": "record_grants", "pipeline": [], "as": "_grants"}},
            doc! {"$match": {"$or": [{"owner_user_id": "u1"}, {"_grants.0": {"$exists": true}}]}},
            doc! {"$unset": "_grants"},
        ];
        let stages = related_sales_stages("sales_order_id", authorization.clone());
        let lookup = stages[0].get_document("$lookup").unwrap();
        assert_eq!(lookup.get_str("from").unwrap(), Database::SALES_ORDERS);
        assert_eq!(lookup.get_document("let").unwrap(), &doc! {"sales_source_id": "$sales_order_id"});

        let source = lookup.get_array("pipeline").unwrap();
        assert_eq!(
            source[0].as_document().unwrap(),
            &doc! {"$match": {"$expr": {"$eq": ["$id", "$$sales_source_id"]}}}
        );
        for (actual, expected) in source[1..=authorization.len()].iter().zip(authorization) {
            assert_eq!(actual.as_document().unwrap(), &expected);
        }
        assert_eq!(source.last().unwrap().as_document().unwrap(), &doc! {"$limit": 1});

        assert_eq!(stages[1], doc! {"$match": {"__authorized_sales_source.0": {"$exists": true}}});
        assert_eq!(stages[2], doc! {"$unset": "__authorized_sales_source"});
    }
}
