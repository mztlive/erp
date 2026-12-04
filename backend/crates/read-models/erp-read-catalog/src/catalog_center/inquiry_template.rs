//! 客户模板按勾选顺序整体校验，只暴露已授权的商品资料。

use std::collections::{BTreeMap, BTreeSet};

use application_core::AuditActor;
use erp_catalog::entity::catalog::ProductKind;
use erp_catalog::repository::SellableSkuRow;
use erp_core::common::time::BusinessDate;
use erp_identity::AccessTarget;
use erp_permissions::internal;
use persistence_core::Transactional;
use serde::{Deserialize, Serialize};

use super::CatalogCenterReadService;
use crate::{Result, errors};

/// 仅传入公司 SKU 稳定身份，不接受商品快照或价格。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InquiryTemplateProductsRequest {
    pub sku_ids: Vec<String>,
}

/// 客户模板商品白名单；不含供给身份、采购价、供应商或内部附件。
#[derive(Debug, Serialize)]
pub struct InquiryTemplateProduct {
    pub sku_id: String,
    pub sku_code: String,
    pub product_name: String,
    pub specification: Option<String>,
    pub unit: String,
    pub unit_name: Option<String>,
}

impl CatalogCenterReadService {
    /// 依据当前商品选择资格重验模板商品，结果只包含对客字段。
    ///
    /// # 参数
    /// `actor` 为当前销售，`ids` 为至多 1000 个唯一 SKU 稳定身份。
    ///
    /// # 返回
    /// 全部可选商品的客户安全快照，不存在和无权采用统一语义。
    ///
    /// # 错误
    /// 任一商品不可选、权限失效或数量超限时整体拒绝。
    pub async fn template_products(
        &self,
        actor: &AuditActor,
        ids: &[String],
    ) -> Result<Vec<InquiryTemplateProduct>> {
        validate_template_ids(ids)?;
        let authorization = self.authorization.clone();
        let catalog = self.query.clone();
        let actor = actor.clone();
        let ids = ids.to_vec();
        self.db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    authorization
                        .require(
                            &actor,
                            &internal::SALES_INQUIRY_TEMPLATE_PRODUCTS,
                            AccessTarget::Operation,
                            executor,
                        )
                        .await?;
                    let rows =
                        catalog.find_sellable_skus_by_ids(&ids, BusinessDate::today(), executor).await?;
                    InquiryTemplateProduct::from_selection(&ids, rows)
                })
            })
            .await
    }
}

fn validate_template_ids(ids: &[String]) -> Result<()> {
    if ids.is_empty()
        || ids.len() > 1000
        || ids.iter().any(|id| id.trim().is_empty())
        || ids.iter().collect::<BTreeSet<_>>().len() != ids.len()
    {
        return Err(errors::inquiry_template_product_selection_invalid());
    }
    Ok(())
}

impl InquiryTemplateProduct {
    // 生成客户询价模板视图时，将当前可选商品转换为完整模板，按勾选顺序定位不可用项。
    //
    // 调用参数：
    // `ids` 为已校验的唯一勾选身份，`rows` 为经过当前授权及可售资格重验的行。
    //
    // 全部商品的客户安全字段，顺序与勾选一致。
    //
    // 失败边界：
    // 不可选、卡券或缺少单位时整批拒绝；不可选项不泄露主数据。
    fn from_selection(ids: &[String], rows: Vec<SellableSkuRow>) -> Result<Vec<Self>> {
        let mut rows = rows.into_iter().map(|row| (row.sku_id.clone(), row)).collect::<BTreeMap<_, _>>();
        let mut products = Vec::with_capacity(ids.len());
        let mut issues = Vec::new();
        for (index, id) in ids.iter().enumerate() {
            let Some(row) = rows.remove(id) else {
                issues
                    .push(format!("第 {} 个勾选商品不存在或当前不可选用，请刷新商品池后重新选择", index + 1));
                continue;
            };
            let label = format!("{}（{}）", row.name, row.sku_no);
            if row.product_kind == ProductKind::Voucher {
                issues.push(format!("{label}为卡券，本询价模板不支持卡券，请取消勾选"));
                continue;
            }
            let Some(unit) = row.base_unit_code.filter(|code| !code.trim().is_empty()) else {
                issues.push(format!("{label}缺少有效的计量单位，请维护单位后重新下载"));
                continue;
            };
            products.push(Self {
                sku_id: row.sku_id,
                sku_code: row.sku_no,
                product_name: row.name,
                specification: row.specification,
                unit,
                unit_name: row.base_unit_name,
            });
        }

        if !issues.is_empty() {
            let count = issues.len();
            let details = issues.into_iter().take(5).collect::<Vec<_>>().join("；");
            return Err(errors::inquiry_template_products_unavailable(count, &details));
        }
        Ok(products)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Error;

    #[test]
    fn rejects_empty_or_duplicate_selection() {
        assert!(validate_template_ids(&[]).is_err());
        assert!(validate_template_ids(&["sku".into(), "sku".into()]).is_err());
        assert!(validate_template_ids(&["sku".into()]).is_ok());
    }

    fn row(id: &str, kind: ProductKind, unit: Option<&str>) -> SellableSkuRow {
        serde_json::from_value(serde_json::json!({
            "sku_id": id, "sku_version": 1, "sku_revision_id": "revision", "sku_revision_no": 1,
            "sku_no": format!("SKU-{id}"), "product_id": "product", "product_no": "P-1",
            "product_kind": kind, "name": format!("商品{id}"), "specification_signature": "",
            "base_unit_id": "unit", "base_unit_code": unit, "base_unit_name": "件", "sales_visible_price_gross": "10.00",
            "effective_from": "2026-10-01", "supplier_count": 1
        }))
        .unwrap()
    }

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).into()).collect()
    }

    #[test]
    fn batch_template_keeps_all_supported_products_in_selection_order() {
        let result = InquiryTemplateProduct::from_selection(
            &ids(&["service", "physical", "virtual"]),
            vec![
                row("physical", ProductKind::Physical, Some("PCS")),
                row("virtual", ProductKind::Virtual, Some("PCS")),
                row("service", ProductKind::OfflineService, Some("TIME")),
            ],
        )
        .unwrap();
        assert_eq!(
            result.iter().map(|row| row.sku_id.as_str()).collect::<Vec<_>>(),
            ["service", "physical", "virtual"]
        );
        assert_eq!(result[0].unit, "TIME");
        assert_eq!(result[1].unit, "PCS");
        assert_eq!(result[1].unit_name.as_deref(), Some("件"));
        assert!(result[1].specification.is_none());
    }

    #[test]
    fn mixed_selection_identifies_voucher_and_missing_unit_without_partial_download() {
        let error = InquiryTemplateProduct::from_selection(
            &ids(&["valid", "voucher", "unit", "missing"]),
            vec![
                row("valid", ProductKind::Physical, Some("PCS")),
                row("voucher", ProductKind::Voucher, Some("PCS")),
                row("unit", ProductKind::Physical, None),
            ],
        )
        .unwrap_err();
        let Error::ValidationError(message) = error else { panic!("expected validation error") };
        assert!(message.contains("有 3 个商品"));
        assert!(message.contains("SKU-voucher）为卡券"));
        assert!(message.contains("SKU-unit）缺少有效的计量单位"));
        assert!(message.contains("第 4 个勾选商品不存在或当前不可选用"));
        assert!(!message.contains("SKU-valid"));
        assert!(!message.contains("missing"));
    }

    #[test]
    fn whitespace_unit_is_rejected_and_diagnostics_are_bounded() {
        let requested = (0..6).map(|i| i.to_string()).collect::<Vec<_>>();
        let rows = requested.iter().map(|id| row(id, ProductKind::Physical, Some("  "))).collect();
        let message = InquiryTemplateProduct::from_selection(&requested, rows).unwrap_err().to_string();
        assert!(message.contains("有 6 个商品"));
        assert!(message.contains("SKU-4"));
        assert!(!message.contains("SKU-5"));
        assert!(message.contains("仅显示前 5 项"));
    }
}
