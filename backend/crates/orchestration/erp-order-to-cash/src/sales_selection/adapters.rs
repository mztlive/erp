//! 选品册跨域适配器。

use std::sync::Arc;

use async_trait::async_trait;
use erp_catalog::entity::catalog::{
    SellablePriceKind, SpecificationSignatureRead, read_specification_signature,
};
use erp_catalog::ports::supply::CatalogSupplyQueryPort;
use erp_core::common::time::BusinessDate;
use erp_customer::CustomerAccountStatus;
use erp_sales::Result as SalesResult;
use erp_sales::entity::sales_selection::{
    ImageAssetSnapshot, PoolFilterSnapshot, PoolPriceKind, SelectionReferencePrices,
    SpecificationAttributeSnapshot,
};
use erp_sales::ports::sales_selection::{
    SelectionCatalogPort, SelectionCustomerFact, SelectionCustomerPort, SelectionImagePort, SelectionSkuFact,
};
use persistence_core::{Executor, ReadExecutor};
use storage::S3Storage;

/// 客户适配器。
pub(super) struct CustomerAdapter {
    pub service: erp_read_customer::CustomerReadService,
}

#[async_trait]
impl SelectionCustomerPort for CustomerAdapter {
    // 读取客户编号与展示名称。
    //
    // `customer_id` 为客户身份。返回客户事实。不存在。
    async fn customer_fact(&self, customer_id: &str) -> SalesResult<SelectionCustomerFact> {
        let detail =
            self.service.load_customer_detail(customer_id, &mut ReadExecutor::default()).await.map_err(
                |error| {
                    tracing::debug!(error_kind = ?std::mem::discriminant(&error), "选品客户资料读取失败");
                    erp_sales::Error::NotFound(
                        crate::errors::messages::sales_selection::READ_CUSTOMER_NOT_FOUND.into(),
                    )
                },
            )?;
        Ok(SelectionCustomerFact {
            id: detail.account.id,
            customer_no: detail.account.customer_no.clone(),
            display_name: detail
                .legal_name
                .or(detail.account.legal_name)
                .unwrap_or_else(|| detail.account.customer_no.clone()),
            active: matches!(detail.account.status, CustomerAccountStatus::Active),
        })
    }
}

/// 商品池适配器。
pub(super) struct CatalogAdapter {
    pub query: Arc<dyn CatalogSupplyQueryPort>,
}

#[async_trait]
impl SelectionCatalogPort for CatalogAdapter {
    // 按筛选取出可售 SKU。
    //
    // `filter` 为筛选；`as_of` 为资格日期。最多取 501 条以检测超限。仓储失败。
    async fn collect_by_filter(
        &self,
        filter: &PoolFilterSnapshot,
        as_of: BusinessDate,
    ) -> SalesResult<Vec<SelectionSkuFact>> {
        let catalog_filter = erp_catalog::repository::SellableSkuFilter {
            keyword: filter.q.clone(),
            product_kind: filter
                .product_kind
                .as_deref()
                .and_then(|value| serde_json::from_value(serde_json::Value::String(value.to_string())).ok()),
            category_id: filter.category_id.clone(),
            brand_id: filter.brand_id.clone(),
            supplier_id: filter.supplier_id.clone(),
            max_supplier_count: filter.max_supplier_count,
            price_kind: match filter.price_kind {
                PoolPriceKind::Dropship => SellablePriceKind::Dropship,
                PoolPriceKind::Bulk => SellablePriceKind::Bulk,
                PoolPriceKind::Market => SellablePriceKind::Market,
            },
            sales_price_min: filter.sales_price_min,
            sales_price_max: filter.sales_price_max,
            delivery: filter.delivery_query()?,
            sku_ids: None,
            sort: Default::default(),
            eligibility_as_of: as_of,
            page: 1,
            page_size: 501,
        };

        let page = self
            .query
            .search_sellable_skus(&catalog_filter, &mut ReadExecutor::default())
            .await
            .map_err(map_store)?;
        Ok(page.items.into_iter().map(to_fact).collect())
    }

    // 按身份取出当前可售修订。
    //
    // `sku_ids` 为稳定身份；`as_of` 为资格日期。返回仍可售行。仓储失败。
    async fn collect_by_ids(
        &self,
        sku_ids: &[String],
        as_of: BusinessDate,
    ) -> SalesResult<Vec<SelectionSkuFact>> {
        let rows = self
            .query
            .find_sellable_skus_by_ids(sku_ids, as_of, &mut ReadExecutor::default())
            .await
            .map_err(map_store)?;
        Ok(rows.into_iter().map(to_fact).collect())
    }

    // 复核精确修订。
    //
    // `refs` 为引用；`as_of` 为资格日期；`executor` 为发布入口持有的原事务执行器。返回仍合格引用。仓储失败。
    async fn qualified_refs(
        &self,
        refs: &[(String, String)],
        as_of: BusinessDate,
        executor: &mut dyn Executor,
    ) -> SalesResult<Vec<(String, String)>> {
        let rows = self.query.find_sellable_sku_refs(refs, as_of, executor).await.map_err(map_store)?;
        Ok(rows.into_iter().map(|row| (row.sku_id, row.sku_revision_id)).collect())
    }
}

/// 图片适配器。
pub(super) struct ImageAdapter {
    pub files: Arc<erp_support::FileAssetService>,
    pub storage: Arc<S3Storage>,
}

#[async_trait]
impl SelectionImagePort for ImageAdapter {
    // 快照 SKU 主图。无法读取时按无图处理。
    //
    // `source_asset_id` 为原资产；`booklet_id` 为选品册；`batch_id` 为批次。返回快照引用。存储失败以外的缺失返回 `None`。
    async fn snapshot_image(
        &self,
        source_asset_id: Option<&str>,
        booklet_id: &str,
        batch_id: &str,
    ) -> SalesResult<Option<ImageAssetSnapshot>> {
        let Some(source_asset_id) = source_asset_id.filter(|value| !value.is_empty()) else {
            return Ok(None);
        };
        let Ok(view) = self.files.asset_view(source_asset_id, &mut ReadExecutor::default()).await else {
            return Ok(None);
        };
        let Ok(bytes) = self.storage.read(&view.storage_object_key).await else {
            return Ok(None);
        };

        let new_key = format!("sales-selection/{booklet_id}/{batch_id}/{source_asset_id}");
        if self.storage.save_with_content_type(&new_key, &bytes, Some(&view.content_type)).await.is_err() {
            return Err(erp_sales::Error::selection_prepare_failed(
                crate::errors::messages::sales_selection::SAVE_SELECTION_SELECTION_PREPARE_FAILED,
            ));
        }

        Ok(Some(ImageAssetSnapshot {
            file_asset_id: view.id,
            content_checksum: view.content_hmac,
            storage_object_key: new_key,
        }))
    }

    // 读取快照对象。
    //
    // `storage_object_key` 为对象键。返回字节与内容类型。对象不存在。
    async fn load_bytes(&self, storage_object_key: &str) -> SalesResult<(Vec<u8>, String)> {
        let bytes = self.storage.read(storage_object_key).await.map_err(|error| {
            tracing::debug!(error_kind = ?std::mem::discriminant(&error), "选品图片读取失败");
            erp_sales::Error::NotFound(
                crate::errors::messages::sales_selection::SELECTION_IMAGE_UNAVAILABLE.into(),
            )
        })?;
        Ok((bytes, "image/jpeg".into()))
    }
}

// 映射商品池行为。
//
// `row` 为可售行。返回选品事实。
fn to_fact(row: erp_catalog::repository::SellableSkuRow) -> SelectionSkuFact {
    let specification_attributes = match read_specification_signature(&row.specification_signature) {
        SpecificationSignatureRead::Canonical(entries) => entries
            .into_iter()
            .map(|entry| SpecificationAttributeSnapshot {
                name: entry.attribute_code,
                value: entry.value_code,
            })
            .collect(),
        SpecificationSignatureRead::LegacyNonCanonical => Vec::new(),
    };

    SelectionSkuFact {
        sku_id: row.sku_id,
        sku_revision_id: row.sku_revision_id,
        product_id: row.product_id,
        product_kind: row.product_kind.as_str().to_string(),
        category_id: row.category_id,
        name: row.name,
        specification_attributes,
        unit: row.base_unit_name.or(row.base_unit_code).unwrap_or_else(|| "件".into()),
        main_image_asset_id: row.main_image_asset_id,
        reference_prices: SelectionReferencePrices {
            dropship_price_gross: Some(row.sales_visible_price_gross),
            bulk_price_gross: row.bulk_price_gross,
            market_price: row.market_price,
        },
        sales_visible_price_gross: row.sales_visible_price_gross,
    }
}

// 映射存储错误。
//
// `error` 为持久化错误。返回销售错误。
fn map_store(error: persistence_core::Error) -> erp_sales::Error {
    erp_sales::Error::from(error)
}

#[cfg(test)]
mod tests;
