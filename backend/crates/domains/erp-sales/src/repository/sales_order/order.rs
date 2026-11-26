//! `sales_order` 与 `sales_order_line` 仓储：主单列表查询、稳定明细维护。

use std::collections::HashSet;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use mongodb::bson::{Bson, Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{
    Executor, PageResult, Pagination, QueryFilter, Repository, Result, aggregate,
    insert_literal_regex_filter, mongo_ops,
};
use serde::{Deserialize, Serialize};

use super::{SALES_ORDERS, SalesOrderDomainRepository, sort_doc};
use crate::entity::sales_order::{
    BusinessType, CommercialStatus, ReviewStatus, SalesOrder, SalesOrderId, SalesOrderLine,
};
use crate::repository::filter::undeleted_condition;

/// 销售单列表投影行（列表接口只取必要字段，禁止返回整文档）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesOrderRow {
    /// 实体主键。
    pub id: String,
    /// 销售单号。
    pub order_no: String,
    /// 业务性质。
    pub business_type: BusinessType,
    /// 最初创建入口。
    pub origin_system: crate::entity::sales_order::OriginSystem,
    /// 客户稳定身份。
    pub customer_id: String,
    /// 合同稳定身份。
    pub contract_id: Option<String>,
    /// 商业主状态。
    pub commercial_status: CommercialStatus,
    /// 审核轨状态。
    pub review_status: ReviewStatus,
    /// 履约进度。
    pub fulfillment_progress: crate::entity::sales_order::FulfillmentProgress,
    /// 回款进度。
    pub collection_progress: crate::entity::sales_order::CollectionProgress,
    /// 开票进度。
    pub invoice_progress: crate::entity::sales_order::InvoiceProgress,
    /// 关闭状态。
    pub close_status: crate::entity::sales_order::CloseStatus,
    /// 生效时间。
    pub effective_at: Option<u64>,
    /// ERP 关闭时间。
    pub closed_at: Option<u64>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
    /// 更新时间（秒级时间戳）。
    pub updated_at: u64,
    /// 负责销售账号；ERP 建单负责人固定为建单人。
    pub created_by: String,
    /// 显式单据负责销售。
    pub sales_owner_user_id: String,
    /// 当前正式版本身份；未生效单据为空。
    #[serde(default)]
    pub current_revision_id: Option<String>,
}

/// 销售单列表视图（`my_todo`/`exception_only` 互斥，非法组合不可表示）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SalesOrderListView {
    /// 全量视图。
    #[default]
    All,
    /// "待我处理"视图：仅草稿或被驳回/低毛利待处理回销售的单
    /// （`commercial_status=DRAFT` 或 `review_status IN [REJECTED, PENDING_LOW_MARGIN_SUPERIOR]`）。
    /// 与 `commercial_status`/`review_status` 互斥，调用方不应同时传两者。
    MyTodo,
    /// "异常"视图：审核轨被驳回（与 `review_status` 互斥）。
    ExceptionOnly,
}

impl SalesOrderListView {
    /// 由线协议互斥 bool 折叠为单一视图枚举。
    ///
    /// DTO 的 `my_todo`/`exception_only` 是 HTTP 线协议字段（保持 bool 形态兼容），
    /// 进入仓储前必须经本函数收敛；两者同传为非法组合，直接拒绝而非叠加过滤。
    /// 返回与输入对应的单一视图。
    /// 两者同时为 `true` 时返回参数验证失败。
    ///
    /// 输入约定：
    /// - `my_todo`：是否为"待我处理"视图
    /// - `exception_only`：是否为"异常"视图
    pub fn from_flags(my_todo: bool, exception_only: bool) -> crate::Result<Self> {
        match (my_todo, exception_only) {
            (false, false) => Ok(Self::All),
            (true, false) => Ok(Self::MyTodo),
            (false, true) => Ok(Self::ExceptionOnly),
            (true, true) => Err(crate::Error::ValidationError("待我处理与异常视图互斥，不可同时启用".into())),
        }
    }
}

/// 销售单列表筛选条件。
#[derive(Debug, Clone)]
pub struct SalesOrderFilter {
    /// 跨域解析的关键词条件，与全部结构化条件取交集。
    pub search: SalesOrderSearch,
    /// 销售单号（字面量正则，忽略大小写）；`None` 表示不筛选。
    pub order_no: Option<String>,
    /// 客户；`None` 表示不筛选。
    pub customer_id: Option<String>,
    /// 合同；`None` 表示不筛选。
    pub contract_id: Option<String>,
    /// 是否已绑定合同；None 不筛选。
    pub has_contract: Option<bool>,
    /// 最初创建入口；`None` 表示不筛选。
    pub origin_system: Option<crate::entity::sales_order::OriginSystem>,
    /// 商业主状态；`None` 表示不筛选。
    pub commercial_status: Option<CommercialStatus>,
    /// 审核轨状态；`None` 表示不筛选。
    pub review_status: Option<ReviewStatus>,
    /// 业务性质；`None` 表示不筛选。
    pub business_type: Option<BusinessType>,
    /// 履约进度；`None` 表示不筛选。
    pub fulfillment_progress: Option<crate::entity::sales_order::FulfillmentProgress>,
    /// 回款进度；`None` 表示不筛选。
    pub collection_progress: Option<crate::entity::sales_order::CollectionProgress>,
    /// 开票进度；`None` 表示不筛选。
    pub invoice_progress: Option<crate::entity::sales_order::InvoiceProgress>,
    /// 关闭状态；`None` 表示不筛选。
    pub close_status: Option<crate::entity::sales_order::CloseStatus>,
    /// 创建时间下界（含）；`None` 表示不设下界。
    pub created_from: Option<u64>,
    /// 创建时间上界（含）；`None` 表示不设上界。
    pub created_to: Option<u64>,
    /// 创建人账号；`None` 表示不筛选（"我创建的"/"待我处理"视图用）。
    pub created_by: Option<String>,
    /// 已规范化负责人条件，与其它条件求交。
    pub owner_user_ids: Option<application_core::QueryIds>,
    /// 已展开的单据业务组织；`None` 表示不额外收窄，空集合保持空结果。
    pub business_org_unit_ids: Option<Vec<String>>,
    /// 列表视图（互斥，构造期只允许一种）。
    pub view: SalesOrderListView,
    /// 当 `view == ExceptionOnly` 时，除审批驳回外一并纳入的「存在进行中履约异常/售后退货单」销售单 ID 集合。
    pub exception_sales_order_ids: Option<Vec<String>>,
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 排序字段（Service 层白名单校验后传入，默认 `created_at`）。
    pub sort_by: Option<String>,
    /// 是否升序；`false` 表示降序（默认）。
    pub sort_ascending: bool,
}
impl Default for SalesOrderFilter {
    fn default() -> Self {
        Self {
            search: SalesOrderSearch::default(),
            order_no: None,
            customer_id: None,
            contract_id: None,
            has_contract: None,
            origin_system: None,
            commercial_status: None,
            review_status: None,
            business_type: None,
            fulfillment_progress: None,
            collection_progress: None,
            invoice_progress: None,
            close_status: None,
            created_from: None,
            created_to: None,
            created_by: None,
            owner_user_ids: None,
            business_org_unit_ids: None,
            view: SalesOrderListView::All,
            exception_sales_order_ids: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        }
    }
}

impl SalesOrderFilter {
    // 按有没有合同限制销售列表时与其他条件求交；「无合同」还匹配历史缺字段及空字符串。
    fn append_contract_presence(&self, filter: &mut Document) {
        if let Some(has_contract) = self.has_contract {
            let condition = if has_contract {
                doc! { "contract_id": { "$exists": true, "$nin": [Bson::Null, ""] } }
            } else {
                doc! { "$or": [{ "contract_id": Bson::Null }, { "contract_id": "" }] }
            };
            Self::intersect(filter, condition);
        }
    }

    // 把各受支持销售标识的关键词分支合并，同时保留显式合同等结构化筛选。
    fn append_keyword(&self, filter: &mut Document) {
        if let Some(q) = &self.search.q {
            let mut number = Document::new();
            insert_literal_regex_filter(&mut number, "order_no", Some(q));
            let condition = doc! { "$or": [
                number,
                doc! { "customer_id": { "$in": &self.search.customer_ids } },
                doc! { "contract_id": { "$in": &self.search.contract_ids } },
            ] };
            Self::intersect(filter, condition);
        }
    }

    // 叠加销售列表的业务筛选时将新条件追加到交集，避免覆盖先前的关键词或合同存在性条件。
    //
    // # Panics
    // `$and` 只能由本方法写成数组；若该字段已是其他 BSON 类型则 panic。
    fn intersect(filter: &mut Document, condition: Document) {
        filter
            .entry("$and".to_string())
            .or_insert_with(|| Bson::Array(Vec::new()))
            .as_array_mut()
            .expect("筛选交集始终是数组")
            .push(condition.into());
    }
}

impl QueryFilter for SalesOrderFilter {
    // 转换为 MongoDB 查询条件（自动追加未删除过滤）。
    //
    // 单号走字面量正则；客户、合同、来源、商业状态、审核轨、业务性质、履约/回款/开票进度、关闭状态、创建人有值时按等值追加，负责人按 `$in` 追加。合同是否存在与关键词再与上述条件求交。创建时间上下界写入 `created_at`，无法装入 `i64` 的时间戳记为 `i64::MAX`。`business_org_unit_ids` 为空集合时条件恒假。`MyTodo` 追加草稿或驳回/低毛利待审的 `$or`；`ExceptionOnly` 把审核轨限定为 `Rejected`。
    // 返回查询条件文档。
    fn to_doc(&self) -> Document {
        let mut filter = undeleted_condition();
        insert_literal_regex_filter(&mut filter, "order_no", self.order_no.as_deref());
        if let Some(customer_id) = &self.customer_id {
            filter.insert("customer_id", customer_id);
        }
        if let Some(contract_id) = &self.contract_id {
            filter.insert("contract_id", contract_id);
        }
        self.append_contract_presence(&mut filter);

        if let Some(origin_system) = self.origin_system {
            filter.insert("origin_system", origin_system.as_str());
        }
        if let Some(status) = self.commercial_status {
            filter.insert("commercial_status", status.as_str());
        }
        if let Some(status) = self.review_status {
            filter.insert("review_status", status.as_str());
        }
        if let Some(business_type) = self.business_type {
            filter.insert("business_type", business_type.as_str());
        }
        if let Some(progress) = self.fulfillment_progress {
            filter.insert("fulfillment_progress", progress.as_str());
        }
        if let Some(progress) = self.collection_progress {
            filter.insert("collection_progress", progress.as_str());
        }
        if let Some(progress) = self.invoice_progress {
            filter.insert("invoice_progress", progress.as_str());
        }
        if let Some(status) = self.close_status {
            filter.insert("close_status", status.as_str());
        }

        if self.created_from.is_some() || self.created_to.is_some() {
            let mut created_at = Document::new();
            if let Some(from) = self.created_from {
                created_at.insert("$gte", i64::try_from(from).unwrap_or(i64::MAX));
            }
            if let Some(to) = self.created_to {
                created_at.insert("$lte", i64::try_from(to).unwrap_or(i64::MAX));
            }
            filter.insert("created_at", created_at);
        }

        if let Some(ids) = &self.owner_user_ids {
            filter.insert("sales_owner_user_id", doc! { "$in": ids.as_slice() });
        }
        if let Some(ids) = &self.business_org_unit_ids {
            if ids.is_empty() {
                filter.insert("$expr", false);
            } else {
                filter.insert("business_org_unit_id", doc! { "$in": ids });
            }
        }
        if let Some(created_by) = &self.created_by {
            filter.insert("created_by", created_by);
        }

        match self.view {
            SalesOrderListView::All => {},
            SalesOrderListView::MyTodo => {
                filter.insert(
                    "$or",
                    vec![
                        doc! { "commercial_status": CommercialStatus::Draft.as_str() },
                        doc! {
                            "review_status": {
                                "$in": [
                                    ReviewStatus::Rejected.as_str(),
                                    ReviewStatus::PendingLowMarginSuperior.as_str(),
                                ]
                            }
                        },
                    ],
                );
            },
            SalesOrderListView::ExceptionOnly => {
                if let Some(ids) = &self.exception_sales_order_ids
                    && !ids.is_empty()
                {
                    Self::intersect(
                        &mut filter,
                        doc! {
                            "$or": [
                                { "review_status": ReviewStatus::Rejected.as_str() },
                                { "id": { "$in": ids } },
                            ]
                        },
                    );
                } else {
                    filter.insert("review_status", ReviewStatus::Rejected.as_str());
                }
            },
        }

        self.append_keyword(&mut filter);
        filter
    }
}

impl Pagination for SalesOrderFilter {
    // 向仓储分页器交付筛选中的页码与每页条数。
    fn page_and_size(&self) -> (u64, u64) {
        (self.page, u64::from(self.page_size))
    }
}

/// 销售单集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesOrderRepositoryExt {
    /// 按销售单 ID 集合批量读取活跃销售单。
    /// 返回全部匹配且未删除的销售单；返回顺序不承诺与输入一致。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `sales_order_ids`：销售单稳定身份集合；空集合直接返回空结果
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_orders_by_ids(
        &self,
        sales_order_ids: &[SalesOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrder>>;

    /// 按销售单 ID 集合批量读取已生效且可作为采购来源的销售单。
    /// 返回全部匹配、未删除且商业状态为生效的销售单；返回顺序不承诺与输入一致。
    /// 传播数据库查询或游标读取失败。
    /// 调用边界：未删除过滤与 [`Self::find_orders_by_ids`] 一致，由基类 `find_many` 统一追加。
    ///
    /// 输入约定：
    /// - `sales_order_ids`：销售单稳定身份集合；空集合直接返回空结果
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_effective_orders_by_ids(
        &self,
        sales_order_ids: &[SalesOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrder>>;

    /// 按稳定 ID 读取工作项当前销售单事实。
    ///
    /// 工作项入口的历史名称；纯主键读取，直接委托基类单条查询。
    /// 返回未删除销售单；不存在时返回 `None`。
    /// 传播数据库查询或反序列化失败。
    /// 调用边界：仅查询本仓储拥有的销售单集合，不访问应收或版本集合。
    ///
    /// 输入约定：
    /// - `id`：销售单 ID
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn find_work_item_sales_order(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesOrder>>;

    /// 分页检索销售单列表（投影查询）。
    ///
    /// 只返回 [`SalesOrderRow`] 所需的列表字段，不加载整文档；排序字段由
    /// Service 层白名单校验后传入（api-contract §4）。
    /// 返回当前页投影行与满足筛选条件的总数。
    /// 传播数据库查询、游标读取或计数失败。
    ///
    /// 输入约定：
    /// - `filter`：筛选与分页条件
    /// - `scope`：已证明的销售读取范围，与筛选求交
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn search_sales_orders(
        &self,
        filter: &SalesOrderFilter,
        scope: &super::scope::SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<SalesOrderRow>>;

    /// 装载查询的有界身份与版本集合，用于跨页及导出的一致性校验。
    /// 结果：最多 10001 行；调用方必须整体拒绝超限，不得截断版本集合。
    /// 传播数据库读取失败。
    ///
    /// 输入约定：
    /// - `filter`：与列表相同的筛选条件
    /// - `scope`：已证明的销售读取范围，与筛选求交
    async fn query_versions(
        &self,
        filter: &SalesOrderFilter,
        scope: &super::scope::SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<Vec<super::scope::SalesVersion>>;

    /// 按销售单号字面量匹配未删除单据身份。
    /// 返回全部命中身份，供消费方在分页前组合筛选。
    /// 查询或反序列化失败时返回仓储错误。
    ///
    /// 输入约定：
    /// - `keyword`：忽略大小写的单号关键词
    async fn matching_ids_by_number(
        &self,
        keyword: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrderId>>;

    /// 判断组织是否仍有未作废且未关闭的销售单。
    /// 结果：`commercial_status` 不是 `VOIDED` 且 `close_status` 不是 `CLOSED` 时返回 `true`。
    /// 失败条件：查询失败返回仓储错误；失败不得解释为没有业务。
    ///
    /// 输入约定：
    /// - `org`：业务组织 ID。
    async fn has_unsettled_business_org(
        &self,
        org: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<bool>;
}

impl SalesOrderRepositoryExt for Repository<'_, SalesOrder> {
    async fn find_orders_by_ids(
        &self,
        sales_order_ids: &[SalesOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrder>> {
        if sales_order_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = sales_order_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        self.find_many(doc! { "id": { "$in": ids } }, executor).await
    }

    async fn find_effective_orders_by_ids(
        &self,
        sales_order_ids: &[SalesOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrder>> {
        if sales_order_ids.is_empty() {
            return Ok(Vec::new());
        }
        let ids = sales_order_ids.iter().map(ToString::to_string).collect::<Vec<_>>();
        self.find_many(
            doc! {
                "id": { "$in": ids },
                "commercial_status": CommercialStatus::Effective.as_str(),
            },
            executor,
        )
        .await
    }

    async fn find_work_item_sales_order(
        &self,
        id: &str,
        executor: &mut dyn Executor,
    ) -> Result<Option<SalesOrder>> {
        self.find_by_id(id, executor).await
    }

    #[tracing::instrument(
        name = "repository.sales_order.search",
        skip_all,
        fields(
            layer = "repository",
            domain = "sales_order",
            db.system.name = "mongodb",
            db.collection.name = "sales_orders",
            db.operation.name = "search"
        )
    )]
    async fn search_sales_orders(
        &self,
        filter: &SalesOrderFilter,
        scope: &super::scope::SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<PageResult<SalesOrderRow>> {
        scope.ensure_current(executor)?;

        let options = FindOptions::builder()
            .sort(sort_doc(filter.sort_by.as_deref(), filter.sort_ascending))
            .skip(filter.skip())
            .limit(filter.limit())
            .projection(sales_order_projection())
            .build();
        let collection = self.collection().clone_with_type::<SalesOrderRow>();
        let items = aggregate::find(
            &collection,
            filter.to_doc(),
            options,
            scope.lookup_after(filter.to_doc()),
            executor,
        )
        .await?;
        let total = aggregate::count(
            &self.collection(),
            filter.to_doc(),
            scope.lookup_after(filter.to_doc()),
            executor,
        )
        .await?;

        scope.ensure_current(executor)?;
        Ok(PageResult { items, total: total as i64 })
    }

    async fn query_versions(
        &self,
        filter: &SalesOrderFilter,
        scope: &super::scope::SalesReadScope,
        executor: &mut dyn Executor,
    ) -> crate::Result<Vec<super::scope::SalesVersion>> {
        scope.ensure_current(executor)?;

        let rows = aggregate::find(
            &self.collection().clone_with_type::<super::scope::SalesVersion>(),
            filter.to_doc(),
            FindOptions::builder()
                .projection(doc! { "id": 1, "version": 1 })
                .sort(doc! { "id": 1 })
                .limit(10001)
                .build(),
            scope.lookup_after(filter.to_doc()),
            executor,
        )
        .await?;

        scope.ensure_current(executor)?;
        Ok(rows)
    }

    async fn matching_ids_by_number(
        &self,
        keyword: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrderId>> {
        if keyword.trim().is_empty() {
            return Ok(Vec::new());
        }

        let mut filter = undeleted_condition();
        insert_literal_regex_filter(&mut filter, "order_no", Some(keyword));
        let rows = mongo_ops::find_many(
            &self.collection().clone_with_type::<SalesSearchId>(),
            filter,
            FindOptions::builder().projection(doc! { "id": 1, "_id": 0 }).build(),
            executor,
        )
        .await?;
        Ok(rows.into_iter().map(|row| SalesOrderId::new(row.id)).collect())
    }

    async fn has_unsettled_business_org(
        &self,
        org: &str,
        executor: &mut dyn persistence_core::Executor,
    ) -> persistence_core::Result<bool> {
        self.exists(mongodb::bson::doc! { "business_org_unit_id": org, "commercial_status": { "$ne": "VOIDED" }, "close_status": { "$ne": "CLOSED" } }, executor).await
    }
}

/// 销售单明细集合的域查询扩展。
#[allow(async_fn_in_trait)]
pub trait SalesOrderLineRepositoryExt {
    /// 列出销售单的全部稳定明细行（按行号升序）。
    /// 返回按行号升序的明细行列表。
    /// 传播数据库查询或游标读取失败。
    ///
    /// 输入约定：
    /// - `sales_order_id`：所属销售单
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    async fn list_lines_by_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrderLine>>;
}

impl SalesOrderLineRepositoryExt for Repository<'_, SalesOrderLine> {
    #[tracing::instrument(
        name = "repository.sales_order.list_lines",
        skip_all,
        fields(
            layer = "repository",
            domain = "sales_order",
            db.system.name = "mongodb",
            db.collection.name = "sales_order_lines",
            db.operation.name = "find"
        )
    )]
    async fn list_lines_by_order(
        &self,
        sales_order_id: &SalesOrderId,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrderLine>> {
        self.find_many_sorted(
            doc! { "sales_order_id": sales_order_id.to_string() },
            doc! { "line_no": 1 },
            executor,
        )
        .await
    }
}

impl<'a> SalesOrderDomainRepository<'a> {
    /// 按 ID 集合批量返回存在的未删除销售单 ID（最小存在性事实）。
    ///
    /// 一次 `$in` 查询完成全部存在性装载，查询次数与输入数量无关；空输入
    /// 或全部为重复 ID 时直接返回空集合，不发起数据库往返。软删除语义与
    /// [`Repository::find_by_id`] 一致（仅统计 `deleted_at` 为未删除标记的
    /// 销售单）。返回集合只保证是输入的子集，不承诺顺序；跨聚合报错决策
    /// （如“哪些订单缺失”）由调用方 Service 解释。
    /// 返回输入中真实存在且未删除的销售单 ID 集合。
    /// 传播数据库查询或投影反序列化失败。
    ///
    /// 输入约定：
    /// - `ids`：待校验的销售单 ID；重复 ID 自动去重，结果中每个 ID 至多出现一次
    /// - `executor`：数据访问执行器，由 Service 决定是否位于事务中
    pub async fn find_existing_ids(
        &self,
        ids: &[SalesOrderId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SalesOrderId>> {
        let unique = dedupe_sales_order_ids(ids);
        if unique.is_empty() {
            return Ok(Vec::new());
        }

        let id_strings = unique.iter().map(ToString::to_string).collect::<Vec<_>>();
        let rows = mongo_ops::find_many(
            &self.db.collection::<SalesOrderIdRow>(SALES_ORDERS),
            doc! { "id": { "$in": id_strings }, "deleted_at": NOT_DELETED_TIMESTAMP_BSON },
            FindOptions::builder().projection(doc! { "_id": 0, "id": 1 }).build(),
            executor,
        )
        .await?;
        Ok(rows.into_iter().map(|row| SalesOrderId::new(row.id)).collect())
    }
}

/// 销售单存在性投影行（只取 `id` 字段的最小事实）。
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
struct SalesOrderIdRow {
    /// 实体主键。
    id: String,
}

// 去重销售单 ID（保持首次出现顺序）。
// 返回去重后的 ID 列表，顺序与首次出现一致。
//
// 输入约定：
// - `ids`：输入 ID 列表，可能包含重复
fn dedupe_sales_order_ids(ids: &[SalesOrderId]) -> Vec<SalesOrderId> {
    let mut seen = HashSet::with_capacity(ids.len());
    ids.iter().filter(|&id| seen.insert(id)).cloned().collect()
}

// 限定销售单列表查询返回的字段，避免读出列表不需要的完整实体。
// 返回投影条件文档。
fn sales_order_projection() -> Document {
    doc! {
        "id": 1,
        "order_no": 1,
        "business_type": 1,
        "origin_system": 1,
        "customer_id": 1,
        "contract_id": 1,
        "commercial_status": 1,
        "review_status": 1,
        "fulfillment_progress": 1,
        "collection_progress": 1,
        "invoice_progress": 1,
        "close_status": 1,
        "effective_at": 1,
        "closed_at": 1,
        "version": 1,
        "created_at": 1,
        "updated_at": 1,
        "created_by": 1,
        "sales_owner_user_id": 1,
        "current_revision_id": 1,
    }
}

/// 仅投影销售单身份，供跨域列表关键词匹配使用。
#[derive(Deserialize)]
struct SalesSearchId {
    id: String,
}

/// 由读取模型解析的销售单关键词，不承载结构化筛选或权限。
#[derive(Debug, Clone, Default)]
pub struct SalesOrderSearch {
    /// 已去空白的关键词。
    pub q: Option<String>,
    /// 当前客户名称命中的客户 ID。
    pub customer_ids: Vec<String>,
    /// 合同号命中的合同 ID。
    pub contract_ids: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sales_order_filter_default_uses_first_page() {
        let filter = SalesOrderFilter::default();
        assert_eq!(filter.page, 1);
        assert_eq!(filter.page_size, 20);
        assert!(filter.search.q.is_none());
        assert_eq!(filter.view, SalesOrderListView::All);
    }

    #[test]
    fn list_view_flags_fold_to_single_view_and_reject_both() {
        assert_eq!(SalesOrderListView::from_flags(false, false).unwrap(), SalesOrderListView::All);
        assert_eq!(SalesOrderListView::from_flags(true, false).unwrap(), SalesOrderListView::MyTodo);
        assert_eq!(SalesOrderListView::from_flags(false, true).unwrap(), SalesOrderListView::ExceptionOnly);
        assert!(SalesOrderListView::from_flags(true, true).is_err());

        let mut filter = SalesOrderFilter { view: SalesOrderListView::MyTodo, ..Default::default() };
        assert!(filter.to_doc().contains_key("$or"), "待我处理 OR 必须保留");
        filter.view = SalesOrderListView::ExceptionOnly;
        assert_eq!(filter.to_doc().get_str("review_status").unwrap(), "REJECTED");
    }

    #[test]
    fn sales_order_filter_applies_optional_fields_and_deleted_filter() {
        let filter = SalesOrderFilter {
            owner_user_ids: Some(serde_json::from_str("\"sales-2,sales-3\"").unwrap()),
            business_org_unit_ids: Some(vec!["org-1".into()]),
            search: Default::default(),
            order_no: Some("SO-2026".to_string()),
            customer_id: Some("cust-1".to_string()),
            contract_id: Some("contract-1".to_string()),
            has_contract: None,
            origin_system: Some(crate::entity::sales_order::OriginSystem::Erp),
            commercial_status: Some(CommercialStatus::PendingReview),
            review_status: Some(ReviewStatus::PendingOperations),
            business_type: Some(BusinessType::Voucher),
            fulfillment_progress: Some(crate::entity::sales_order::FulfillmentProgress::NotStarted),
            collection_progress: Some(crate::entity::sales_order::CollectionProgress::NotCollected),
            invoice_progress: Some(crate::entity::sales_order::InvoiceProgress::NotInvoiced),
            close_status: Some(crate::entity::sales_order::CloseStatus::NotSatisfied),
            created_from: Some(1_700_000_000),
            created_to: Some(1_800_000_000),
            created_by: Some("user-1".to_string()),
            view: SalesOrderListView::All,
            exception_sales_order_ids: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        };

        let document = filter.to_doc();
        assert_eq!(
            document.get_document("sales_owner_user_id").unwrap(),
            &doc! { "$in": ["sales-2", "sales-3"] }
        );
        assert_eq!(document.get_document("business_org_unit_id").unwrap(), &doc! { "$in": ["org-1"] });
        assert_eq!(document.get_i64("deleted_at").unwrap(), 0);
        assert_eq!(document.get_document("order_no").unwrap().get_str("$regex").unwrap(), r"SO\-2026");
        assert_eq!(document.get_str("customer_id").unwrap(), "cust-1");
        assert_eq!(document.get_str("contract_id").unwrap(), "contract-1");
        assert_eq!(document.get_str("origin_system").unwrap(), "ERP");
        assert_eq!(document.get_str("commercial_status").unwrap(), "PENDING_REVIEW");
        assert_eq!(document.get_str("review_status").unwrap(), "PENDING_OPERATIONS");
        assert_eq!(document.get_str("business_type").unwrap(), "VOUCHER");
        assert_eq!(document.get_str("fulfillment_progress").unwrap(), "NOT_STARTED");
        assert_eq!(document.get_str("collection_progress").unwrap(), "NOT_COLLECTED");
        assert_eq!(document.get_str("invoice_progress").unwrap(), "NOT_INVOICED");
        assert_eq!(document.get_str("close_status").unwrap(), "NOT_SATISFIED");
        assert_eq!(document.get_document("created_at").unwrap().get_i64("$gte").unwrap(), 1_700_000_000);
        assert_eq!(document.get_str("created_by").unwrap(), "user-1");
    }

    #[test]
    fn empty_business_org_unit_filter_stays_empty() {
        let filter = SalesOrderFilter {
            owner_user_ids: None,
            business_org_unit_ids: Some(Vec::new()),
            search: Default::default(),
            order_no: None,
            customer_id: None,
            contract_id: None,
            has_contract: None,
            origin_system: None,
            commercial_status: None,
            review_status: None,
            business_type: None,
            fulfillment_progress: None,
            collection_progress: None,
            invoice_progress: None,
            close_status: None,
            created_from: None,
            created_to: None,
            created_by: None,
            view: SalesOrderListView::All,
            exception_sales_order_ids: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        };
        assert!(!filter.to_doc().get_bool("$expr").unwrap());
    }

    #[test]
    fn sales_order_projection_includes_responsible_sales_account() {
        assert_eq!(sales_order_projection().get_i32("sales_owner_user_id").unwrap(), 1);
    }

    #[test]
    fn sales_order_filter_escapes_regex_metacharacters() {
        let filter = SalesOrderFilter {
            owner_user_ids: None,
            business_org_unit_ids: None,
            search: Default::default(),
            order_no: Some("SO-2026.[x]".to_string()),
            customer_id: None,
            contract_id: None,
            has_contract: None,
            origin_system: None,
            commercial_status: None,
            review_status: None,
            business_type: None,
            fulfillment_progress: None,
            collection_progress: None,
            invoice_progress: None,
            close_status: None,
            created_from: None,
            created_to: None,
            created_by: None,
            view: SalesOrderListView::All,
            exception_sales_order_ids: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        };

        let document = filter.to_doc();
        assert_eq!(document.get_document("order_no").unwrap().get_str("$regex").unwrap(), r"SO\-2026\.\[x\]");
    }

    #[test]
    fn dedupe_sales_order_ids_keeps_first_occurrence_order() {
        let ids = vec![
            SalesOrderId::new("so-1"),
            SalesOrderId::new("so-2"),
            SalesOrderId::new("so-1"),
            SalesOrderId::new("so-3"),
            SalesOrderId::new("so-2"),
        ];
        let unique = dedupe_sales_order_ids(&ids);
        let strings = unique.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(strings, vec!["so-1", "so-2", "so-3"]);
    }

    #[test]
    fn dedupe_sales_order_ids_empty_input_returns_empty() {
        assert!(dedupe_sales_order_ids(&[]).is_empty());
    }
}

#[cfg(test)]
mod keyword_regression_tests {
    use super::*;
    #[test]
    fn keyword_preserves_structural_scope() {
        let mut filter = SalesOrderFilter {
            owner_user_ids: None,
            business_org_unit_ids: None,
            search: Default::default(),
            order_no: None,
            customer_id: None,
            contract_id: None,
            has_contract: None,
            origin_system: None,
            commercial_status: None,
            review_status: None,
            business_type: None,
            fulfillment_progress: None,
            collection_progress: None,
            invoice_progress: None,
            close_status: None,
            created_from: None,
            created_to: None,
            created_by: None,
            view: SalesOrderListView::All,
            exception_sales_order_ids: None,
            page: 1,
            page_size: 20,
            sort_by: None,
            sort_ascending: false,
        };

        filter.search = SalesOrderSearch {
            q: Some("Acme.[1]".into()),
            customer_ids: vec!["customer-hit".into()],
            contract_ids: vec!["contract-hit".into()],
        };
        filter.customer_id = Some("selected-customer".into());
        filter.view = SalesOrderListView::MyTodo;

        let query = filter.to_doc();
        assert_eq!(query.get_str("customer_id").unwrap(), "selected-customer");
        assert!(query.contains_key("$or"), "待我处理 OR 必须保留");
        let text = &query.get_array("$and").unwrap()[0].as_document().unwrap().get_array("$or").unwrap()[0];
        assert_eq!(
            text.as_document().unwrap().get_document("order_no").unwrap().get_str("$regex").unwrap(),
            r"Acme\.\[1\]"
        );
        assert!(format!("{query:?}").contains("contract-hit"));
    }
    #[test]
    fn contract_presence_intersects_keyword_customer_and_todo_filters() {
        let filter = SalesOrderFilter {
            has_contract: Some(false),
            customer_id: Some("customer-1".into()),
            search: SalesOrderSearch { q: Some("凭证".into()), ..Default::default() },
            view: SalesOrderListView::MyTodo,
            ..Default::default()
        };
        let query = filter.to_doc();
        assert_eq!(query.get_str("customer_id").unwrap(), "customer-1");
        assert!(query.contains_key("$or"));
        let intersection = query.get_array("$and").unwrap();
        assert_eq!(intersection.len(), 2);
        let absent = intersection[0].as_document().unwrap().get_array("$or").unwrap();
        assert_eq!(absent[0].as_document().unwrap().get("contract_id"), Some(&Bson::Null));

        let present = SalesOrderFilter { has_contract: Some(true), ..Default::default() }.to_doc();
        assert!(
            present.get_array("$and").unwrap()[0]
                .as_document()
                .unwrap()
                .get_document("contract_id")
                .unwrap()
                .get_bool("$exists")
                .unwrap()
        );
    }

    #[test]
    fn exception_only_view_includes_open_return_case_sales_order_ids() {
        let with_returns = SalesOrderFilter {
            view: SalesOrderListView::ExceptionOnly,
            exception_sales_order_ids: Some(vec!["so-ret-1".into(), "so-ret-2".into()]),
            ..Default::default()
        }
        .to_doc();
        let and_clauses = with_returns
            .get_array("$and")
            .expect("ExceptionOnly 含未完结售后单时必须通过 $and 交集挂载 $or");
        let or_clauses = and_clauses[0]
            .as_document()
            .unwrap()
            .get_array("$or")
            .expect("ExceptionOnly $and 子句必须包含 $or");
        assert_eq!(or_clauses.len(), 2);
        assert_eq!(
            or_clauses[0].as_document().unwrap().get_str("review_status").unwrap(),
            ReviewStatus::Rejected.as_str()
        );
        let id_in = or_clauses[1].as_document().unwrap().get_document("id").unwrap().get_array("$in").unwrap();
        assert_eq!(id_in.len(), 2);

        let without_returns = SalesOrderFilter {
            view: SalesOrderListView::ExceptionOnly,
            exception_sales_order_ids: Some(Vec::new()),
            ..Default::default()
        }
        .to_doc();
        assert_eq!(without_returns.get_str("review_status").unwrap(), ReviewStatus::Rejected.as_str());
        assert!(!without_returns.contains_key("$or"));
    }
}
