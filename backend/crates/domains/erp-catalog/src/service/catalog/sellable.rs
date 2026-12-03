//! 公司商品池只读查询。
//!
//! 公司商品池不是独立聚合根；本模块只把公司稳定 SKU、当前 SKU 修订与当前
//! 有效供给组合为销售只读投影。资格判定由 catalog Repository 的同一条聚合
//! 管道执行，销售单提交也复用该仓储判定。

use std::collections::HashSet;

use application_core::normalized_text;
use erp_core::common::time::BusinessDate;
use erp_core::delivery_coverage::{DeliveryCoverageQuery, DeliveryExtent};
use erp_core::money::{Amount, Quantity};
use erp_core::region::RegionCode;
use serde::{Deserialize, Serialize};
use validator::Validate;

use super::PageView;
use crate::dto::validate_sales_price_range;
use crate::entity::catalog::{ProductKind, SellablePriceKind};
use crate::error::{Error, Result};
use crate::repository::SellableSkuFilter;
use crate::repository::catalog::{SellableSort, SellableSortField};

/// 公司商品池列表查询参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize, Validate)]
pub struct SellableSkuListParams {
    /// SKU 编码、SKU 名称、商品编码/名称、规格或条码的字面量搜索。
    pub q: Option<String>,
    /// 商品业务类型筛选。
    pub product_kind: Option<ProductKind>,
    /// 当前商品分类筛选。
    pub category_id: Option<String>,
    /// 当前商品品牌筛选。
    pub brand_id: Option<String>,
    /// 当前有效供给中的供应商筛选；响应仅返回供应商业务编号。
    pub supplier_id: Option<String>,
    /// 当前有效供给去重供应商数量上限（含）；用于「单一供应商」快捷视图。
    #[validate(range(min = 1, message = "供应商数量上限必须大于0"))]
    pub max_supplier_count: Option<u32>,
    /// 价格筛选口径；单个区间只匹配一种价格。
    #[serde(default)]
    pub price_kind: SellablePriceKind,
    /// 所选含税参考价下限（含）。
    pub sales_price_min: Option<Amount>,
    /// 所选含税参考价上限（含）。
    pub sales_price_max: Option<Amount>,
    /// 配送地区代码，省、市或区县；空表示不按地区筛选。
    pub delivery_region_code: Option<String>,
    /// 地区筛选范围；默认整片可送。
    pub delivery_extent: Option<DeliveryExtent>,
    /// 是否把集采运费另计算作可送；默认否。
    pub include_freight_extra: Option<bool>,
    /// 只查这些 SKU，逗号分隔。普通查询最多 500 个，商品池 Excel 导出最多 2,000 个。
    pub sku_ids: Option<String>,
    /// 排序字段；默认 SKU 编号。
    pub sort_by: Option<SellableSortField>,
    /// 排序方向 `asc` / `desc`；默认升序。
    pub sort_dir: Option<String>,
    /// 服务端解释的资格业务日期；空表示服务端今天。
    pub eligibility_as_of: Option<BusinessDate>,
    /// 页码（1 起）。
    #[validate(range(min = 1, message = "页码必须大于0"))]
    pub page: Option<u64>,
    /// 单页条数（1–100）。
    #[validate(range(min = 1, max = 100, message = "分页大小必须在1-100之间"))]
    pub page_size: Option<u32>,
}

/// 公司商品池销售只读行。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SellableSkuView {
    /// 稳定 SKU ID；公司商品池不生成独立池条目 ID。
    pub sku_id: String,
    /// 稳定 SKU 乐观锁版本。
    pub sku_version: u64,
    /// 当前且符合资格的精确 SKU 修订 ID。
    pub sku_revision_id: String,
    /// 当前 SKU 修订号。
    pub sku_revision_no: u32,
    /// SKU 编码。
    pub sku_no: String,
    /// 所属稳定商品 ID。
    pub product_id: String,
    /// 商品编码。
    pub product_no: String,
    /// 商品业务类型。
    pub product_kind: ProductKind,
    /// 公司审核后的 SKU 名称。
    pub name: String,
    /// 稳定 SKU 身份对应的规格属性名与取值。
    pub specification_attributes: Vec<SellableSkuSpecificationAttributeView>,
    /// 公司审核后的规格文案。
    pub specification: Option<String>,
    /// 条码。
    pub barcode: Option<String>,
    /// 基础单位 ID。
    pub base_unit_id: String,
    /// 基础单位编码。
    pub base_unit_code: Option<String>,
    /// 基础单位名称。
    pub base_unit_name: Option<String>,
    /// 公司一件代发含税参考价。
    pub sales_visible_price_gross: Amount,
    /// 公司集采含税销售参考价（独立维护，非负）。
    #[serde(default)]
    pub bulk_price_gross: Option<Amount>,
    /// 公司集采价起订数量；未维护时按一件代发价取价，有值必须大于零。
    #[serde(default)]
    pub bulk_min_quantity: Option<Quantity>,
    /// 含税市场参考价。
    pub market_price: Option<Amount>,
    /// SKU 主图文件 ID。
    pub main_image_asset_id: Option<String>,
    /// 当前 SKU 修订生效开始日。
    pub effective_from: BusinessDate,
    /// 当前 SKU 修订生效结束日；空表示长期。
    pub effective_to: Option<BusinessDate>,
    /// 当前有效供给对应的去重供应商数量。
    pub supplier_count: u32,
    /// 当前有效供给对应的去重供应商业务编号，由跨域读取批量补齐。
    pub supplier_codes: Vec<String>,
    /// 按地区筛选且含运费另计时，所选地区内是否有需另付运费才能送到的地方。
    pub delivery_freight_extra: bool,
    /// 本次资格判定的服务端业务日期。
    pub eligibility_as_of: BusinessDate,
}

/// 公司商品池中一项 SKU 规格属性。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SellableSkuSpecificationAttributeView {
    /// SPU 内的规格属性名。
    pub name: String,
    /// 当前 SKU 选中的规格属性值。
    pub value: String,
}

// 将稳定 SKU 规格签名映射为对外的结构化规格属性。
//
// 规范签名由 [`crate::entity::catalog::read_specification_signature`] 解析；历史非法签名在审计清零前兼容为空属性，
// 避免列表整页失败。
//
// 返回按规范顺序排列的规格属性视图；非法历史签名返回空集合。
fn specification_attribute_views(signature: &str) -> Vec<SellableSkuSpecificationAttributeView> {
    match crate::entity::catalog::read_specification_signature(signature) {
        crate::entity::catalog::SpecificationSignatureRead::Canonical(entries) => entries
            .into_iter()
            .map(|entry| SellableSkuSpecificationAttributeView {
                name: entry.attribute_code,
                value: entry.value_code,
            })
            .collect(),
        crate::entity::catalog::SpecificationSignatureRead::LegacyNonCanonical => Vec::new(),
    }
}

/// 构造销售资格失效错误。返回可直接向业务调用方暴露的 fail-closed 错误。
///
/// `sku_ids` 为已失效或修订已变化的稳定 SKU ID 集合。
pub fn sellable_sku_invalid_error(sku_ids: &[String]) -> Error {
    Error::BusinessLogicError(crate::error::formatting::catalog!(
        product_specification_blocked,
        sku_ids.len()
    ))
}

/// 校验分页、价格并在原时点解释资格日期。
///
/// 返回规范化筛选；未传 `eligibility_as_of` 时使用 `BusinessDate::today`。分页、供应商数量上限等请求校验失败，或销售价为负、
/// 下限高于上限时返回 `ValidationError`。
pub fn prepare_sellable_sku_list(params: &SellableSkuListParams) -> Result<SellableSkuFilter> {
    prepare_sellable_skus(params, MAX_REQUESTED_SKUS)
}

/// 商品池 Excel 的筛选结果和勾选结果共用的 SKU 数量上限。
pub const MAX_POOL_EXPORT_SKUS: usize = 2_000;

/// 使用 Excel 导出上限校验指定 SKU，复用商品池查询的其余规则。
pub fn prepare_sellable_sku_export(params: &SellableSkuListParams) -> Result<SellableSkuFilter> {
    prepare_sellable_skus(params, MAX_POOL_EXPORT_SKUS)
}

fn prepare_sellable_skus(params: &SellableSkuListParams, max_skus: usize) -> Result<SellableSkuFilter> {
    use application_core::{page_or_default, page_size_or_default};

    params.validate()?;
    validate_sales_price_range(params.sales_price_min, params.sales_price_max)?;

    let page = page_or_default(params.page);
    let page_size = page_size_or_default(params.page_size);
    let eligibility_as_of = params.eligibility_as_of.unwrap_or_else(BusinessDate::today);
    Ok(SellableSkuFilter {
        keyword: normalized_text(params.q.as_deref()),
        product_kind: params.product_kind,
        category_id: normalized_text(params.category_id.as_deref()),
        brand_id: normalized_text(params.brand_id.as_deref()),
        supplier_id: normalized_text(params.supplier_id.as_deref()),
        max_supplier_count: params.max_supplier_count,
        price_kind: params.price_kind,
        sales_price_min: params.sales_price_min,
        sales_price_max: params.sales_price_max,
        delivery: delivery_query(params)?,
        sku_ids: requested_sku_ids(params.sku_ids.as_deref(), max_skus)?,
        sort: SellableSort {
            field: params.sort_by.unwrap_or_default(),
            descending: sort_descending(params.sort_dir.as_deref())?,
        },
        eligibility_as_of,
        page,
        page_size,
    })
}

/// 一次按 SKU 查询的数量上限，与选品册勾选上限一致。
const MAX_REQUESTED_SKUS: usize = 500;

// 解析逗号分隔的 SKU；空白项忽略并去重。
//
// 未传或全为空白时返回 `None`。超过查询上限时返回校验错误。
fn requested_sku_ids(raw: Option<&str>, max_skus: usize) -> Result<Option<Vec<String>>> {
    let mut seen = HashSet::new();
    let mut ids: Vec<String> = Vec::new();
    for id in raw.unwrap_or_default().split(',').map(str::trim).filter(|id| !id.is_empty()) {
        if !seen.insert(id) {
            continue;
        }
        if ids.len() == max_skus {
            return Err(Error::ValidationError(crate::error::formatting::catalog!(
                sku_query_invalid,
                MAX_REQUESTED_SKUS = max_skus
            )));
        }
        ids.push(id.to_string());
    }
    Ok((!ids.is_empty()).then_some(ids))
}

// 解析排序方向；默认升序。
//
// 降序时为真。其他取值返回校验错误。
fn sort_descending(raw: Option<&str>) -> Result<bool> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        None | Some("asc") => Ok(false),
        Some("desc") => Ok(true),
        Some(_) => Err(crate::error::messages::catalog::selection_invalid()),
    }
}

// 解析配送地区筛选；未选地区时范围与运费另计参数不生效。
//
// 选了地区时返回筛选条件，范围默认整片可送、默认不含运费另计。地区代码格式非法或不存在时返回校验错误。
fn delivery_query(params: &SellableSkuListParams) -> Result<Option<DeliveryCoverageQuery>> {
    let Some(code) = normalized_text(params.delivery_region_code.as_deref()) else {
        return Ok(None);
    };
    let region = RegionCode::parse(&code).map_err(|error| Error::ValidationError(error.to_string()))?;
    Ok(Some(DeliveryCoverageQuery {
        region,
        extent: params.delivery_extent.unwrap_or_default(),
        include_freight_extra: params.include_freight_extra.unwrap_or(false),
    }))
}

/// 投影可售行，保留历史非法规格签名为空属性的合同。返回可售视图；`supplier_codes` 保持为空，规格属性由签名投影。
///
/// `filter` 为提供页码、单页条数和资格日期的筛选。
pub fn sellable_sku_page_view(
    rows: persistence_core::PageResult<crate::repository::SellableSkuRow>,
    filter: &SellableSkuFilter,
) -> Result<PageView<SellableSkuView>> {
    let page = filter.page;
    let page_size = filter.page_size;
    let eligibility_as_of = filter.eligibility_as_of;

    let mut items = Vec::with_capacity(rows.items.len());
    for row in rows.items {
        items.push(SellableSkuView {
            sku_id: row.sku_id,
            sku_version: row.sku_version,
            sku_revision_id: row.sku_revision_id,
            sku_revision_no: row.sku_revision_no,
            sku_no: row.sku_no,
            product_id: row.product_id,
            product_no: row.product_no,
            product_kind: row.product_kind,
            name: row.name,
            specification_attributes: specification_attribute_views(&row.specification_signature),
            specification: row.specification,
            barcode: row.barcode,
            base_unit_id: row.base_unit_id,
            base_unit_code: row.base_unit_code,
            base_unit_name: row.base_unit_name,
            sales_visible_price_gross: row.sales_visible_price_gross,
            bulk_price_gross: row.bulk_price_gross,
            bulk_min_quantity: row.bulk_min_quantity,
            market_price: row.market_price,
            main_image_asset_id: row.main_image_asset_id,
            effective_from: row.effective_from,
            effective_to: row.effective_to,
            supplier_count: row.supplier_count,
            supplier_codes: Vec::new(),
            delivery_freight_extra: row.delivery_freight_extra,
            eligibility_as_of,
        });
    }
    Ok(PageView { items, total: rows.total, page, page_size })
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use erp_core::common::time::BusinessDate;
    use erp_core::money::{Amount, Quantity};
    use persistence_core::PageResult;
    use serde_json::json;
    use validator::Validate;

    use super::{SellableSkuListParams, sellable_sku_page_view, specification_attribute_views};
    use crate::repository::{SellableSkuFilter, SellableSkuRow};

    // 商品池投影保留三种独立参考价与起订量，供应商内部身份不对外序列化。
    #[test]
    fn sellable_view_preserves_reference_prices_without_internal_supplier_ids() {
        let row: SellableSkuRow = serde_json::from_value(json!({
            "sku_id": "sku-1", "sku_version": 1,
            "sku_revision_id": "rev-1", "sku_revision_no": 1, "sku_no": "SKU-01",
            "product_id": "product-1", "product_no": "P-01", "product_kind": "PHYSICAL",
            "name": "礼盒", "specification_signature": "", "base_unit_id": "unit-1",
            "sales_visible_price_gross": "99.90",
            "bulk_price_gross": "80.00", "bulk_min_quantity": "10.000000", "market_price": "129.00",
            "effective_from": "2026-01-01", "supplier_count": 1, "supplier_ids": ["supplier-1"]
        }))
        .unwrap();

        let filter = SellableSkuFilter::as_of(BusinessDate::from_ymd(2026, 1, 1).unwrap());
        let page = sellable_sku_page_view(PageResult { items: vec![row], total: 1 }, &filter).unwrap();
        let item = &page.items[0];
        assert_eq!(item.sales_visible_price_gross, Amount::from_str("99.90").unwrap());
        assert_eq!(item.bulk_price_gross, Some(Amount::from_str("80.00").unwrap()));
        assert_eq!(item.bulk_min_quantity, Some(Quantity::from_str("10.000000").unwrap()));
        assert_eq!(item.market_price, Some(Amount::from_str("129.00").unwrap()));
        assert!(item.supplier_codes.is_empty());

        let wire = serde_json::to_value(item).unwrap();
        assert!(wire.get("supplier_ids").is_none());
    }

    #[test]
    fn delivery_filter_defaults_to_full_included_and_rejects_unknown_regions() {
        use erp_core::delivery_coverage::DeliveryExtent;

        use super::prepare_sellable_sku_list;

        let params: SellableSkuListParams =
            serde_json::from_value(json!({ "delivery_region_code": " 440300 " })).unwrap();
        let query = prepare_sellable_sku_list(&params).unwrap().delivery.unwrap();
        assert_eq!(query.region.as_str(), "440300");
        assert_eq!(query.extent, DeliveryExtent::Full);
        assert!(!query.include_freight_extra);

        let params: SellableSkuListParams = serde_json::from_value(json!({
            "delivery_region_code": "650000", "delivery_extent": "PARTIAL", "include_freight_extra": true
        }))
        .unwrap();
        let query = prepare_sellable_sku_list(&params).unwrap().delivery.unwrap();
        assert_eq!(query.extent, DeliveryExtent::Partial);
        assert!(query.include_freight_extra);

        let params: SellableSkuListParams =
            serde_json::from_value(json!({ "delivery_extent": "PARTIAL", "include_freight_extra": true }))
                .unwrap();
        assert!(prepare_sellable_sku_list(&params).unwrap().delivery.is_none());

        for invalid in ["999999", "44030", "abcdef"] {
            let params: SellableSkuListParams =
                serde_json::from_value(json!({ "delivery_region_code": invalid })).unwrap();
            assert!(matches!(
                prepare_sellable_sku_list(&params),
                Err(crate::error::Error::ValidationError(_))
            ));
        }
    }

    #[test]
    fn sort_and_requested_skus_are_parsed_and_bounded() {
        use super::{MAX_POOL_EXPORT_SKUS, prepare_sellable_sku_export, prepare_sellable_sku_list};
        use crate::repository::catalog::SellableSortField;

        let params: SellableSkuListParams = serde_json::from_value(json!({
            "sort_by": "bulk_price", "sort_dir": "desc", "sku_ids": " sku-2, sku-1 ,,sku-2 "
        }))
        .unwrap();
        let filter = prepare_sellable_sku_list(&params).unwrap();
        assert_eq!(filter.sort.field, SellableSortField::BulkPrice);
        assert!(filter.sort.descending);
        assert_eq!(filter.sku_ids, Some(vec!["sku-2".to_string(), "sku-1".to_string()]));

        let defaults = prepare_sellable_sku_list(&SellableSkuListParams::default()).unwrap();
        assert_eq!(defaults.sort.field, SellableSortField::SkuNo);
        assert!(!defaults.sort.descending);
        assert!(defaults.sku_ids.is_none());

        let params: SellableSkuListParams = serde_json::from_value(json!({ "sort_dir": "down" })).unwrap();
        assert!(prepare_sellable_sku_list(&params).is_err());

        let many = (0..501).map(|index| format!("sku-{index}")).collect::<Vec<_>>().join(",");
        let params: SellableSkuListParams = serde_json::from_value(json!({ "sku_ids": many })).unwrap();
        assert!(prepare_sellable_sku_list(&params).is_err());
        assert_eq!(prepare_sellable_sku_export(&params).unwrap().sku_ids.unwrap().len(), 501);
        let params = SellableSkuListParams {
            sku_ids: Some(
                (0..=MAX_POOL_EXPORT_SKUS).map(|index| format!("sku-{index}")).collect::<Vec<_>>().join(","),
            ),
            ..Default::default()
        };
        assert!(prepare_sellable_sku_export(&params).is_err());
        assert!(serde_json::from_value::<SellableSkuListParams>(json!({ "sort_by": "name" })).is_err());
    }

    #[test]
    fn freight_extra_marker_reaches_the_view() {
        let row: SellableSkuRow = serde_json::from_value(json!({
            "sku_id": "sku-1", "sku_version": 1,
            "sku_revision_id": "rev-1", "sku_revision_no": 1, "sku_no": "SKU-01",
            "product_id": "product-1", "product_no": "P-01", "product_kind": "PHYSICAL",
            "name": "礼盒", "specification_signature": "", "base_unit_id": "unit-1",
            "sales_visible_price_gross": "99.90", "market_price": null,
            "effective_from": "2026-01-01", "supplier_count": 1, "delivery_freight_extra": true
        }))
        .unwrap();
        let filter = SellableSkuFilter::as_of(BusinessDate::from_ymd(2026, 1, 1).unwrap());
        let page = sellable_sku_page_view(PageResult { items: vec![row], total: 1 }, &filter).unwrap();
        assert!(page.items[0].delivery_freight_extra);
    }

    #[test]
    fn price_filter_keeps_one_kind_and_validates_range() {
        use super::prepare_sellable_sku_list;
        use crate::entity::catalog::SellablePriceKind;

        for (wire, kind) in [
            ("dropship", SellablePriceKind::Dropship),
            ("bulk", SellablePriceKind::Bulk),
            ("market", SellablePriceKind::Market),
        ] {
            for (min, max) in [(Some("0.00"), None), (None, Some("99.90")), (Some("5.00"), Some("5.00"))] {
                let params: SellableSkuListParams = serde_json::from_value(serde_json::json!({
                    "price_kind": wire, "sales_price_min": min, "sales_price_max": max
                }))
                .unwrap();
                let filter = prepare_sellable_sku_list(&params).unwrap();
                assert_eq!(filter.price_kind, kind);
                assert_eq!(filter.sales_price_min, params.sales_price_min);
                assert_eq!(filter.sales_price_max, params.sales_price_max);
            }

            for (min, max) in [("10.01", "10.00"), ("-0.01", "10.00"), ("0.00", "-0.01")] {
                let params: SellableSkuListParams = serde_json::from_value(serde_json::json!({
                    "price_kind": wire, "sales_price_min": min, "sales_price_max": max
                }))
                .unwrap();
                assert!(prepare_sellable_sku_list(&params).is_err());
            }
        }

        let default: SellableSkuListParams = serde_json::from_str("{}").unwrap();
        assert_eq!(default.price_kind, SellablePriceKind::Dropship);
        assert!(
            serde_json::from_value::<SellableSkuListParams>(serde_json::json!({"price_kind": "unknown"}))
                .is_err()
        );
        assert!(
            serde_json::from_value::<SellableSkuListParams>(
                serde_json::json!({"price_kind": ["bulk", "market"]})
            )
            .is_err()
        );
    }

    // 公司商品池分页上限固定为一百，阻止无界销售查询。
    #[test]
    fn sellable_sku_page_size_is_bounded() {
        let params = SellableSkuListParams { page: Some(1), page_size: Some(101), ..Default::default() };
        assert!(params.validate().is_err());
    }

    // 供应商数量上限必须为正整数，避免把无供给 SKU 误当成筛选条件。
    #[test]
    fn sellable_sku_max_supplier_count_rejects_zero() {
        let params = SellableSkuListParams {
            max_supplier_count: Some(0),
            page: Some(1),
            page_size: Some(20),
            ..Default::default()
        };

        assert!(params.validate().is_err());
    }

    // 公司商品池只映射规范签名；无规格 SKU 返回空集合。
    #[test]
    fn sellable_sku_specification_attributes_come_from_stable_identity() {
        let attributes = specification_attribute_views("尺码=L|颜色=红色");

        assert_eq!(attributes.len(), 2);
        assert_eq!(attributes[0].name, "尺码");
        assert_eq!(attributes[0].value, "L");
        assert_eq!(attributes[1].name, "颜色");
        assert_eq!(attributes[1].value, "红色");

        assert!(specification_attribute_views("").is_empty());
        assert!(specification_attribute_views("尺码L").is_empty());
    }
}
