use std::collections::HashMap;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::common::time::BusinessDate;
use erp_core::ids::{SkuId, SkuRevisionId};
use erp_core::money::{Amount, Quantity};
use mongodb::bson::{Document, doc};
use mongodb::options::FindOptions;
use persistence_core::{Executor, PageResult, Pagination, QueryFilter, Result, insert_literal_regex_filter};
use serde::{Deserialize, Serialize};

use super::shared::{
    batch_ids_filter, default_paging, in_filter, select_current_revision, sort_doc, whitelisted_sort,
};
use crate::dto::catalog::SKU_REVISION_SORT_FIELDS;
use crate::entity::catalog::{EnableStatus, Sku, SkuRevision};
use crate::repository::CatalogExt;

/// 按 SKU 与修订的双重身份交付目录参考价。
pub async fn sku_reference_prices(
    db: &mongodb::Database,
    ids: &[SkuRevisionId],
    executor: &mut dyn Executor,
) -> Result<HashMap<(SkuId, SkuRevisionId), erp_core::money::SkuReferencePrices>> {
    let revisions = db.sku_revisions().find_by_ids(ids, executor).await?;
    Ok(sku_price_map(revisions))
}

fn sku_price_map(
    revisions: Vec<SkuRevision>,
) -> HashMap<(SkuId, SkuRevisionId), erp_core::money::SkuReferencePrices> {
    revisions
        .into_iter()
        .map(|r| {
            (
                (r.sku_id, SkuRevisionId::new(r.base.id)),
                erp_core::money::SkuReferencePrices {
                    sales_visible_price_gross: r.sales_visible_price_gross,
                    bulk_price_gross: r.bulk_price_gross,
                    bulk_min_quantity: r.bulk_min_quantity,
                    market_price: r.market_price,
                },
            )
        })
        .collect()
}

/// `sku_revision_attribute_value` 集合名（单一来源：`CatalogExt` 关联常量）。
pub(super) const SKU_REVISION_ATTRIBUTE_VALUES: &str =
    <mongodb::Database as CatalogExt>::SKU_REVISION_ATTRIBUTE_VALUES;

/// SKU 修订列表投影行。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SkuRevisionRow {
    /// 实体主键。
    pub id: String,
    /// 所属稳定 SKU。
    pub sku_id: String,
    /// 修订序号。
    pub revision_no: u32,
    /// 公司审核后的 SKU 名称。
    pub name: String,
    /// 公司审核后的 SKU 描述。
    pub description: Option<String>,
    /// 公司审核后的规格或服务内容。
    pub specification: Option<String>,
    /// 条码原值（规范化精确查询字段）。
    pub barcode: Option<String>,
    /// 来源 SKU 主图（已归档受控文件，D05）。
    pub source_main_image_asset_id: Option<String>,
    /// 重量（千克）。
    pub weight_kg: Option<Quantity>,
    /// 体积（立方米）。
    pub volume_m3: Option<Quantity>,
    /// 修订启停状态。
    pub status: EnableStatus,
    /// 公司一件代发含税销售参考价（Decimal128 定点金额）。
    pub sales_visible_price_gross: Option<Amount>,
    /// 公司集采含税销售参考价（独立维护，非负）。
    #[serde(default)]
    pub bulk_price_gross: Option<Amount>,
    /// 公司集采价起订数量；未维护时按一件代发价取价，有值必须大于零。
    #[serde(default)]
    pub bulk_min_quantity: Option<Quantity>,
    /// 含税市场参考价。
    pub market_price: Option<Amount>,
    /// 生效开始日。
    pub effective_from: BusinessDate,
    /// 生效结束日；空表示长期。
    pub effective_to: Option<BusinessDate>,
    /// 乐观锁版本。
    pub version: u64,
    /// 创建时间（秒级时间戳）。
    pub created_at: u64,
}

/// SKU 修订列表筛选条件（修订表追加写入；查询仍排除已软删除修订）。
#[derive(Debug, Clone)]
pub struct SkuRevisionFilter {
    /// 主键批量筛选；`None` 表示不筛选。
    pub ids: Option<Vec<String>>,
    /// 所属稳定 SKU；`None` 表示不筛选。
    pub sku_id: Option<String>,
    /// 名称字面量正则（忽略大小写）；`None` 表示不筛选。
    pub name: Option<String>,
    /// 条码精确匹配（按实体构造时 trim 规范化后的持久化值）；`None` 表示不筛选。
    pub barcode: Option<String>,
    /// 修订启停状态；`None` 表示不筛选。
    pub status: Option<EnableStatus>,
    /// 页码（1 起）。
    pub page: u64,
    /// 单页条数。
    pub page_size: u32,
    /// 排序字段（白名单：`created_at`/`revision_no`）。
    pub sort_by: Option<String>,
    /// 是否升序；`false` 表示降序（默认）。
    pub sort_ascending: bool,
}

impl Default for SkuRevisionFilter {
    // SKU 修订列表未传筛选时默认第 1 页、每页 20 条，不另加筛选条件。
    fn default() -> Self {
        let (page, page_size, sort_by, sort_ascending) = default_paging();
        Self {
            ids: None,
            sku_id: None,
            name: None,
            barcode: None,
            status: None,
            page,
            page_size,
            sort_by,
            sort_ascending,
        }
    }
}

impl QueryFilter for SkuRevisionFilter {
    // 将SKU 修订筛选条件编译为 MongoDB 查询，排除软删除记录。
    //
    // `sku_id` 有值时精确匹配；`name` 有值时按字面量正则匹配；`barcode` 有值时先去掉首尾空白，再按规范化结果精确匹配；`status`
    // 有值时按稳定代码精确匹配。分页与排序字段不进入条件。
    fn to_doc(&self) -> Document {
        let mut filter = doc! { "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
        if let Some(ids) = &self.ids {
            filter.extend(in_filter("id", ids.iter().cloned()));
        }
        if let Some(sku_id) = &self.sku_id {
            filter.insert("sku_id", sku_id);
        }
        insert_literal_regex_filter(&mut filter, "name", self.name.as_deref());
        if let Some(barcode) = &self.barcode {
            filter.insert("barcode", normalized_barcode(barcode));
        }
        if let Some(status) = self.status {
            filter.insert("status", status.as_str());
        }
        filter
    }
}

impl Pagination for SkuRevisionFilter {
    // 读取 SKU 修订列表的页码与单页条数，不做页码归一或条数限制。
    fn page_and_size(&self) -> (u64, u64) {
        (self.page, u64::from(self.page_size))
    }
}

/// SKU 修订集合上的域查询。
#[allow(async_fn_in_trait)]
pub trait SkuRevisionRepositoryExt {
    /// 分页检索 SKU 修订列表（投影查询）。
    ///
    /// 只返回 [`SkuRevisionRow`] 所需的列表字段（含 Decimal128 一件代发价，不做舍入或换算）；
    /// 排序字段白名单化（`created_at`/`revision_no`）。
    ///
    /// 返回当前页投影行与满足筛选条件的总数。当 MongoDB 查询、游标读取或计数失败时返回错误。
    ///
    /// 沿用调用方传入的执行器。
    async fn search_sku_revisions(
        &self,
        filter: &SkuRevisionFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SkuRevisionRow>>;

    /// 按稳定 ID 读取发布修订引用的 SKU 修订。
    ///
    /// 发布修订通过 SKU 修订稳定 ID 引用不可变商品版本，本方法提供该跨域只读事实的数据访问能力，不承载业务规则判断。
    ///
    /// 只查询本域 `sku_revisions` 集合，不触碰其他集合。
    ///
    /// 返回未删除 SKU 修订；不存在时返回 `None`。MongoDB 查询或反序列化失败时返回错误。
    ///
    /// 沿用调用方传入的执行器。
    async fn find_publication_sku_revision(
        &self,
        id: &SkuRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<Option<SkuRevision>>;

    /// 按规范化条码精确查询全部「在用」SKU 修订。
    ///
    /// 条码走 `idx_sku_revisions_barcode` 精确查询索引；同一条码允许命中多个在用 SKU 修订（数据模型 §6.3：同一条码出现多个在用
    /// SKU 时由 Service阻断正式启用并转人工，条码不是稳定身份）。
    ///
    /// 返回启用状态且条码精确匹配的 SKU 修订集合。当 MongoDB 查询或游标读取失败时返回错误。
    ///
    /// 沿用调用方传入的执行器。
    ///
    /// `barcode` 为条码原值（内部按 trim 规范化后精确匹配）。
    async fn find_active_by_barcode(
        &self,
        barcode: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>>;

    /// 批量查询一组 SKU 的修订（`$in`，一次取回）。
    ///
    /// 用于按 SKU 聚合修订明细，避免逐 SKU N+1。
    ///
    /// 返回匹配的修订实体集合。当 MongoDB 查询或游标读取失败时返回错误。
    ///
    /// 沿用调用方传入的执行器。
    async fn find_by_sku_ids(
        &self,
        sku_ids: &[SkuId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>>;

    /// 按稳定主键批量查询 SKU 修订。
    ///
    /// 返回匹配的未删除 SKU 修订实体；输入为空时返回空集合。MongoDB 查询或反序列化失败时返回错误。
    ///
    /// 沿用调用方传入的执行器。
    ///
    /// `ids` 为 SKU 修订稳定 ID 集合。
    async fn find_by_ids(
        &self,
        ids: &[SkuRevisionId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>>;

    /// 批量读取采购责任规则展示需要的 SKU 当前修订。
    ///
    /// 采购责任展示入口的历史名称，语义与 [`Self::find_by_ids`] 完全一致；保留本方法以避免展示层调用方改名，仅委托属主批量查询，不重复实现查询。
    ///
    /// 返回全部匹配且未删除的 SKU 修订；输入为空时返回空集合。MongoDB 查询或反序列化失败时返回错误。
    ///
    /// 沿用调用方传入的执行器。
    async fn list_procurement_responsibility_sku_revisions(
        &self,
        revision_ids: &[SkuRevisionId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>>;
}

impl SkuRevisionRepositoryExt for persistence_core::Repository<'_, SkuRevision> {
    async fn search_sku_revisions(
        &self,
        filter: &SkuRevisionFilter,
        executor: &mut dyn Executor,
    ) -> Result<PageResult<SkuRevisionRow>> {
        let options = FindOptions::builder()
            .sort(sku_revision_sort_doc(filter.sort_by.as_deref(), filter.sort_ascending))
            .skip(filter.skip())
            .limit(filter.limit())
            .projection(sku_revision_projection())
            .build();
        let collection = self.collection().clone_with_type::<SkuRevisionRow>();
        super::shared::search_projected(&collection, &self.collection(), filter, options, executor).await
    }

    async fn find_publication_sku_revision(
        &self,
        id: &SkuRevisionId,
        executor: &mut dyn Executor,
    ) -> Result<Option<SkuRevision>> {
        self.find_by_id(id.as_ref(), executor).await
    }

    async fn find_active_by_barcode(
        &self,
        barcode: &str,
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>> {
        self.find_many(
            doc! {
                "barcode": normalized_barcode(barcode),
                "status": EnableStatus::Active.as_str(),
            },
            executor,
        )
        .await
    }

    async fn find_by_sku_ids(
        &self,
        sku_ids: &[SkuId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>> {
        let Some(filter) = batch_ids_filter("sku_id", sku_ids) else {
            return Ok(Vec::new());
        };
        self.find_many(filter, executor).await
    }

    async fn find_by_ids(
        &self,
        ids: &[SkuRevisionId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>> {
        let Some(filter) = batch_ids_filter("id", ids) else {
            return Ok(Vec::new());
        };
        self.find_many(filter, executor).await
    }

    async fn list_procurement_responsibility_sku_revisions(
        &self,
        revision_ids: &[SkuRevisionId],
        executor: &mut dyn Executor,
    ) -> Result<Vec<SkuRevision>> {
        self.find_by_ids(revision_ids, executor).await
    }
}

// 构建 SKU 修订排序文档（白名单：`created_at`/`revision_no`）。返回排序文档；同一方向同时作用于排序字段与 `id`。
//
// - `sort_by`：请求的排序字段；不在白名单时回退 `created_at`。
// - `sort_ascending`：升序为 `true`，降序为 `false`。
pub(super) fn sku_revision_sort_doc(sort_by: Option<&str>, sort_ascending: bool) -> Document {
    sort_doc(whitelisted_sort(sort_by, SKU_REVISION_SORT_FIELDS), sort_ascending)
}

// SKU 修订列表投影字段。返回身份、文案、规格、条码、物流、价格、生效区间、版本与创建时间的投影文档。
pub(super) fn sku_revision_projection() -> Document {
    doc! {
        "id": 1,
        "sku_id": 1,
        "revision_no": 1,
        "name": 1,
        "description": 1,
        "specification": 1,
        "barcode": 1,
        "source_main_image_asset_id": 1,
        "weight_kg": 1,
        "volume_m3": 1,
        "status": 1,
        "sales_visible_price_gross": 1,
        "bulk_price_gross": 1,
        "bulk_min_quantity": 1,
        "market_price": 1,
        "effective_from": 1,
        "effective_to": 1,
        "version": 1,
        "created_at": 1,
    }
}

// 构造未删除 SKU 修订的名称字面量匹配条件。
//
// `include_specification` 为真时名称与规格满足其一即可；为假时只匹配名称。本函数不限定当前修订，调用方再按
// `current_revision_id` 收窄。
//
// 返回带 `deleted_at` 过滤的查询文档。
pub(super) fn sku_revision_keyword_filter(keyword: &str, include_specification: bool) -> Document {
    let mut filter = doc! { "deleted_at": NOT_DELETED_TIMESTAMP_BSON };
    let mut name = Document::new();
    insert_literal_regex_filter(&mut name, "name", Some(keyword));
    if !include_specification {
        filter.extend(name);
        return filter;
    }

    let mut specification = Document::new();
    insert_literal_regex_filter(&mut specification, "specification", Some(keyword));
    filter.insert("$or", vec![name, specification]);
    filter
}

// 从同一 SKU 的修订集合解析当前修订（erp-catalog-006）。
//
// 优先当前修订指针，缺失回退最大修订号；判定内核见共享[`select_current_revision`](super::shared::select_current_revision)。
//
// 指针命中时返回该修订；否则返回修订号最大的一条；没有修订时返回 `None`。
//
// `sku` 为稳定 SKU，读取其当前修订指针。
pub(super) fn select_current_sku_revision<'a>(
    sku: &Sku,
    revisions: &'a [SkuRevision],
) -> Option<&'a SkuRevision> {
    select_current_revision(
        sku.stable.current_revision_id.as_deref(),
        revisions,
        |revision| revision.base.id.as_str(),
        |revision| revision.revision.revision_no,
    )
}

// 批量解析 SKU 当前修订映射。返回 `sku_id -> 当前修订` 映射，没有修订的 SKU 被忽略。
//
// `skus` 为 SKU 稳定实体集合。
pub(super) fn select_current_sku_revisions(
    skus: &[Sku],
    revisions: Vec<SkuRevision>,
) -> HashMap<String, SkuRevision> {
    let mut grouped: HashMap<String, Vec<SkuRevision>> = HashMap::new();
    for revision in revisions {
        grouped.entry(revision.sku_id.to_string()).or_default().push(revision);
    }
    skus.iter()
        .filter_map(|sku| {
            let revisions = grouped.get(&sku.base.id)?;
            select_current_sku_revision(sku, revisions)
                .cloned()
                .map(|revision| (sku.base.id.clone(), revision))
        })
        .collect()
}

// 按实体构造时的 trim 规则规范化条码（与 `SkuRevision::new` 一致）。返回去除首尾空白后的规范化值。
//
// `barcode` 为条码原值。
pub(super) fn normalized_barcode(barcode: &str) -> &str {
    barcode.trim()
}

#[cfg(test)]
mod reference_prices_tests {
    use std::str::FromStr;

    use super::*;
    use crate::entity::sku_revision::SkuRevisionData;
    #[test]
    fn draft_reference_prices_use_exact_locked_revision_and_verify_sku_identity() {
        let sku = SkuId::new("sku-1");
        let locked = SkuRevisionId::new("locked");
        let mut data = SkuRevisionData {
            sku_id: sku.clone(),
            revision_no: 1,
            name: "礼盒".into(),
            description: None,
            specification: None,
            barcode: None,
            source_main_image_asset_id: None,
            weight_kg: None,
            volume_m3: None,
            sales_visible_price_gross: Some(Amount::from_str("10.00").unwrap()),
            bulk_price_gross: Some(Amount::from_str("8.00").unwrap()),
            bulk_min_quantity: Some(Quantity::from_str("10.000001").unwrap()),
            market_price: Some(Amount::from_str("12.00").unwrap()),
            status: EnableStatus::Active,
            effective_from: BusinessDate::from_ymd(2026, 1, 1).unwrap(),
            effective_to: None,
        };
        let old = SkuRevision::new(locked.clone(), data.clone()).unwrap();
        data.revision_no = 2;
        data.sales_visible_price_gross = Some(Amount::from_str("99.00").unwrap());
        let current = SkuRevision::new(SkuRevisionId::new("current"), data).unwrap();
        let revisions = sku_price_map(vec![old, current]);
        let prices = revisions.get(&(sku.clone(), locked.clone())).unwrap();
        assert_eq!(prices.sales_visible_price_gross.unwrap().to_string(), "10.00");
        assert_eq!(prices.bulk_price_gross.unwrap().to_string(), "8.00");
        assert_eq!(prices.bulk_min_quantity.unwrap().to_string(), "10.000001");
        assert!(!revisions.contains_key(&(SkuId::new("another"), locked)));
        assert!(!revisions.contains_key(&(sku, SkuRevisionId::new("missing"))));
    }
}
