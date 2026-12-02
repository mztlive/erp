//! 自动匹配的跨域读取与提交重验；身份规则由商品领域执行。
use application_core::AuditActor;
use erp_catalog::entity::catalog::auto_match::{MatchIdentity, match_text, same_specification, unique_match};
use erp_catalog::{CatalogExt, Product, ProductKind, Sku};
use erp_core::common::time::Instant;
use erp_permissions::catalog as catalog_permissions;
use erp_supply::catalog_adoption::{
    AdoptionMapping, AdoptionRow, AdoptionSpecEntry, AdoptionTarget, BatchMatchAnchor, CatalogAdoptionExt,
    ResolveAdoptionRequest, has_product_receipt,
};
use erp_supply::entity::supplier_catalog::SupplierCatalogItem;
use persistence_core::Executor;
use serde::Serialize;
use sha2::{Digest, Sha256};

use super::SupplierCatalogAdoptionProcess;
use super::product::product_binding_id;
use crate::Result;

#[derive(Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MatchKind {
    Existing,
    CreateSku,
    CreateProduct,
}

#[derive(Serialize)]
pub struct AdoptionResolution {
    pub kind: MatchKind,
    pub expected_match: String,
    pub sku_no: Option<String>,
    pub product_id: Option<String>,
    pub reason: String,
    #[serde(skip)]
    pub(super) group_anchor: Option<BatchMatchAnchor>,
    #[serde(skip)]
    pub(super) target: AdoptionTarget,
}

impl AdoptionResolution {
    fn existing(sku: Sku, product: Product, unit_id: String) -> Self {
        Self {
            kind: MatchKind::Existing,
            expected_match: String::new(),
            sku_no: Some(sku.sku_no),
            product_id: Some(product.base.id),
            reason: String::new(),
            group_anchor: None,
            target: AdoptionTarget::Existing {
                sku_id: sku.base.id,
                expected_sku_version: sku.base.version,
                expected_product_version: product.base.version,
                unit_id,
                specification_confirmed: true,
            },
        }
    }
    fn created(
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        category_id: String,
        brand_id: String,
        bound_id: Option<&str>,
    ) -> Self {
        Self {
            kind: if bound_id.is_some() { MatchKind::CreateSku } else { MatchKind::CreateProduct },
            expected_match: String::new(),
            sku_no: None,
            product_id: bound_id.map(str::to_owned),
            reason: String::new(),
            group_anchor: None,
            target: AdoptionTarget::Create {
                category_id,
                brand_id,
                unit_id: mapping.unit_id.clone(),
                product_kind: mapping.product_kind.clone(),
                company_name: mapping.company_name.clone(),
                company_description: mapping.company_description.clone(),
                spec_entries: vec![AdoptionSpecEntry {
                    attribute_code: "规格".into(),
                    attribute_value_code: item.specification.clone(),
                }],
                unit_confirmed: true,
                specification_confirmed: true,
            },
        }
    }
}

impl SupplierCatalogAdoptionProcess {
    /// 在冻结预览内自动解析目标，不接受客户端指定 SKU。
    ///
    /// 连接、预览、建档映射及认证操作人。
    ///
    /// 将关联或创建的结果和提交重验摘要。
    ///
    /// 越权、过期、身份冲突、资料不足或重复候选时拒绝。
    pub async fn resolve(
        &self,
        connection: &str,
        preview_id: &str,
        request: ResolveAdoptionRequest,
        actor: &AuditActor,
    ) -> Result<AdoptionResolution> {
        let (connection, preview_id, actor) = (connection.to_owned(), preview_id.to_owned(), actor.clone());
        self.with_snapshot(move |process, executor| {
            Box::pin(async move {
                process.resolve_in_snapshot(&connection, &preview_id, request, &actor, executor).await
            })
        })
        .await
    }

    // 使用原快照核验预览、来源与匹配商品的修改资格。
    async fn resolve_in_snapshot(
        &self,
        connection: &str,
        preview_id: &str,
        request: ResolveAdoptionRequest,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionResolution> {
        self.batch_access(connection, actor, executor).await?;
        self.require_preview_owner(actor, preview_id, executor).await?;

        let preview = self
            .db
            .catalog_adoption_previews()
            .find_by_id(preview_id, executor)
            .await?
            .filter(|p| p.connection_id == connection)
            .ok_or_else(
                crate::errors::messages::supplier_catalog_adoption::confirmation_preview_selection_not_found,
            )?;
        if preview.expires_at <= Instant::now() {
            return Err(
                crate::errors::messages::supplier_catalog_adoption::resolve_in_snapshot_selection_expired(),
            );
        }

        let item = preview
            .items
            .iter()
            .find(|i| i.base.id == request.item_id)
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::product_selection_invalid)?;
        self.resolve_item(item, &request.mapping, actor, executor).await
    }

    pub(super) async fn automatic_row_with_anchor(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        actor: &AuditActor,
        command: &str,
        anchor: Option<&BatchMatchAnchor>,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionRow> {
        let AdoptionTarget::Auto { mapping, expected_match } = &row.target else {
            return Err(crate::errors::messages::supplier_catalog_adoption::automatic_row_with_anchor_selection_invalid());
        };
        let resolution =
            self.resolve_batch_item(item, mapping, anchor, Some(command), actor, executor).await?;
        if resolution.expected_match != *expected_match
            && !self.created_in_batch(item, row, &resolution, command, actor, executor).await?
        {
            return Err(crate::errors::messages::supplier_catalog_adoption::product_result_changed());
        }

        let mut resolved = row.clone();
        resolved.target = resolution.target;
        Ok(resolved)
    }

    async fn created_in_batch(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        current: &AdoptionResolution,
        command: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let AdoptionTarget::Auto { mapping, expected_match: expected } = &row.target else {
            return Ok(false);
        };
        let Some(product_id) = current.product_id.as_deref() else { return Ok(false) };
        if !has_product_receipt(&self.db, command, product_id, executor).await? {
            return Ok(false);
        }

        let kind = serde_json::from_value(serde_json::Value::String(mapping.product_kind.clone())).map_err(
            |_| crate::errors::messages::supplier_catalog_adoption::created_in_batch_product_invalid(),
        )?;
        let mapping = self.resolve_unit_mapping(item, mapping, actor, executor).await?;
        let original = self.create_resolution(item, &mapping, None, kind, actor, executor).await?;
        Ok(resolution_digest(item, &mapping, &original)? == *expected)
    }

    pub(super) async fn resolve_item(
        &self,
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionResolution> {
        self.resolve_item_with_parent(item, mapping, None, actor, executor).await
    }

    pub(super) async fn resolve_item_with_parent(
        &self,
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        parent: Option<&str>,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionResolution> {
        let connection = self.batch_access(&item.connection_id, actor, executor).await?;
        self.ensure_source(&connection)?;
        connection.ensure_offering_source(&item.supplier_id)?;

        let kind: ProductKind =
            serde_json::from_value(serde_json::Value::String(mapping.product_kind.clone())).map_err(
                |_| crate::errors::messages::supplier_catalog_adoption::created_in_batch_product_invalid(),
            )?;
        if kind == ProductKind::Voucher
            || item.specification.trim().is_empty()
            || item.requires_identity_review
        {
            return Err(crate::errors::messages::supplier_catalog_adoption::source_specification_missing());
        }

        let mapping = self.resolve_unit_mapping(item, mapping, actor, executor).await?;
        let mapping = &mapping;

        let binding =
            self.db.catalog_adoption_products().find_by_id(&product_binding_id(item), executor).await?;
        let bound_id = binding.as_ref().map(|b| b.product_id.as_str());
        if matches!((bound_id, parent), (Some(existing), Some(expected)) if existing != expected) {
            return Err(crate::errors::messages::supplier_catalog_adoption::source_product_owner_mismatch());
        }
        let bound_id = bound_id.or(parent);

        let (sku, reason) = self.find_match(item, mapping, bound_id, kind, executor).await?;
        let mut resolution = if let Some(sku) = sku {
            if bound_id.is_some_and(|id| id != sku.product_id.as_ref()) {
                return Err(crate::errors::messages::supplier_catalog_adoption::sku_source_owner_mismatch());
            }
            self.existing_resolution(item, mapping, sku, kind, actor, executor).await?
        } else {
            self.create_resolution(item, mapping, bound_id, kind, actor, executor).await?
        };

        resolution.reason = reason;
        resolution.expected_match = resolution_digest(item, mapping, &resolution)?;
        Ok(resolution)
    }

    pub(super) async fn resolve_unit_mapping(
        &self,
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionMapping> {
        let unit = if mapping.unit_id.is_empty() {
            let name = item
                .suggested_unit()
                .ok_or_else(crate::errors::messages::supplier_catalog_adoption::resolve_unit_mapping_product_unit_unavailable)?;
            self.services.catalog.source_unit(&name, actor, executor).await?
        } else {
            self.db
                .unit_of_measures()
                .find_by_id(&mapping.unit_id, executor)
                .await?
                .filter(|u| u.is_active() && !u.base.is_deleted())
                .ok_or_else(crate::errors::messages::supplier_catalog_adoption::resolve_unit_mapping_selection_unit_invalid)?
        };

        if let Some(source) = item.unit.as_deref().filter(|u| !u.trim().is_empty())
            && ![unit.name.as_str(), unit.symbol.as_str(), unit.unit_code.as_str()]
                .iter()
                .any(|v| match_text(v) == match_text(source))
        {
            return Err(crate::errors::messages::supplier_catalog_adoption::source_unit_mismatch());
        }
        let mut mapping = mapping.clone();
        mapping.unit_id = unit.base.id;
        Ok(mapping)
    }

    async fn find_match(
        &self,
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        bound_id: Option<&str>,
        kind: ProductKind,
        executor: &mut dyn Executor,
    ) -> Result<(Option<Sku>, String)> {
        if let Some(id) = &item.sku_id {
            return Ok((Some(self.match_sku(id, executor).await?), "复用已有来源绑定".into()));
        }

        if let Some(barcode) = &item.barcode {
            let ids = self.db.catalog().match_barcode(barcode, executor).await?;
            if let Some(id) = unique_match(&ids)? {
                return Ok((Some(self.match_sku(&id, executor).await?), "条码、规格和单位一致".into()));
            }
        }

        let products =
            if let Some(id) = bound_id {
                vec![self.db.products().find_by_id(id, executor).await?.ok_or_else(
                    crate::errors::messages::supplier_catalog_adoption::source_binding_not_found,
                )?]
            } else if item.brand_name.as_deref().is_some_and(|b| !b.trim().is_empty() && b.trim() != "无品牌")
            {
                self.db.catalog().match_products(&item.name, executor).await?
            } else {
                vec![]
            };
        let mut candidates = Vec::new();
        for product in products {
            if product.product_kind != kind || !self.same_brand(item, &product, executor).await? {
                continue;
            }
            for sku in self.db.catalog().match_skus(&product.base.id, executor).await? {
                if same_specification(&item.specification, &sku.specification_signature)?
                    && sku.base_unit_id.as_ref() == mapping.unit_id
                {
                    candidates.push(sku.base.id);
                }
            }
        }

        let sku = match unique_match(&candidates)? {
            Some(id) => Some(self.match_sku(&id, executor).await?),
            None => None,
        };
        Ok((
            sku,
            if bound_id.is_some() {
                "同一来源商品内按规格和单位匹配"
            } else {
                "按品牌、完整名称、规格和单位精确匹配；无匹配时新建"
            }
            .into(),
        ))
    }

    async fn match_sku(&self, id: &str, executor: &mut dyn Executor) -> Result<Sku> {
        self.db
            .skus()
            .find_by_id(id, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::sku_binding_not_found)
    }

    async fn same_brand(
        &self,
        item: &SupplierCatalogItem,
        product: &Product,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let revision = self
            .db
            .catalog()
            .current_product_revision(product, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::product_missing)?;
        let brand = self
            .db
            .product_brands()
            .find_by_id(revision.brand_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::same_brand_conflict)?;
        Ok(item
            .brand_name
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .is_none_or(|source| match_text(source) == match_text(&brand.name)))
    }

    async fn existing_resolution(
        &self,
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        sku: Sku,
        kind: ProductKind,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionResolution> {
        let product = self
            .services
            .catalog_access
            .require_product(
                actor,
                &catalog_permissions::PRODUCT_PRODUCT_UPDATE,
                sku.product_id.as_ref(),
                executor,
            )
            .await?;

        let revision = self
            .db
            .catalog()
            .current_sku_revision(&sku, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::sku_missing)?;
        let product_revision = self
            .db
            .catalog()
            .current_product_revision(&product, executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::product_missing)?;
        let brand = self
            .db
            .product_brands()
            .find_by_id(product_revision.brand_id.as_ref(), executor)
            .await?
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::same_brand_conflict)?;

        let source_identity = MatchIdentity {
            kind,
            brand: item.brand_name.as_deref(),
            specification: &item.specification,
            unit: &mapping.unit_id,
            barcode: item.barcode.as_deref(),
        };
        let company_identity = MatchIdentity {
            kind: product.product_kind,
            brand: Some(&brand.name),
            specification: &sku.specification_signature,
            unit: sku.base_unit_id.as_ref(),
            barcode: revision.barcode.as_deref(),
        };
        source_identity
            .ensure_matches(&company_identity, sku.is_active() && product.is_active() && brand.is_active())?;
        Ok(AdoptionResolution::existing(sku, product, mapping.unit_id.clone()))
    }

    async fn create_resolution(
        &self,
        item: &SupplierCatalogItem,
        mapping: &AdoptionMapping,
        bound_id: Option<&str>,
        kind: ProductKind,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<AdoptionResolution> {
        let mut category_id = mapping.category_id.clone();
        let mut brand_id = String::new();
        if let Some(id) = bound_id {
            let product = self
                .services
                .catalog_access
                .require_product(actor, &catalog_permissions::PRODUCT_PRODUCT_UPDATE, id, executor)
                .await?;
            if !product.is_active()
                || product.product_kind != kind
                || !self.same_brand(item, &product, executor).await?
            {
                return Err(crate::errors::messages::supplier_catalog_adoption::source_binding_mismatch());
            }
            let revision = self
                .db
                .catalog()
                .current_product_revision(&product, executor)
                .await?
                .ok_or_else(crate::errors::messages::supplier_catalog_adoption::product_missing)?;
            category_id = revision.category_id.to_string();
            brand_id = revision.brand_id.to_string();
        }

        self.db
            .product_categories()
            .find_by_id(&category_id, executor)
            .await?
            .filter(|category| category.is_active() && category.product_kind == kind)
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::create_resolution_invalid)?;
        Ok(AdoptionResolution::created(item, mapping, category_id, brand_id, bound_id))
    }
}

pub(super) fn resolution_digest(
    item: &SupplierCatalogItem,
    mapping: &AdoptionMapping,
    resolution: &AdoptionResolution,
) -> Result<String> {
    let mut target = resolution.target.clone();
    if let (Some(anchor), AdoptionTarget::Existing { expected_product_version, .. }) =
        (&resolution.group_anchor, &mut target)
    {
        *expected_product_version = anchor.target.product_version;
    }

    let identity = (
        &item.base.id,
        (&item.name, &item.specification, &item.unit, &item.brand_name, &item.barcode),
        mapping,
        &resolution.kind,
        &resolution.product_id,
        &target,
    );
    let encoded = match &resolution.group_anchor {
        Some(anchor) => serde_json::to_vec(&(identity, anchor)),
        None => serde_json::to_vec(&identity),
    }
    .map_err(|_| crate::errors::messages::supplier_catalog_adoption::result_code_unavailable())?;
    Ok(hex::encode(Sha256::digest(encoded)))
}

#[cfg(test)]
mod tests {
    use erp_supply::catalog_adoption::BatchAnchorTarget;
    use erp_supply::ports::connector::common::{Snapshot, SourceRevision, SourceStamp, SupplierSku};
    use erp_supply::ports::connector::offer::{Offer, OfferDetails};

    use super::*;

    #[test]
    fn reviewed_result_tracks_identity_mapping_and_versions_but_not_background_media() {
        let mut item = SupplierCatalogItem::observed(
            "connection",
            "supplier",
            "job",
            Snapshot {
                stamp: SourceStamp {
                    revision: SourceRevision::Unversioned,
                    changed_at: None,
                    observed_at: Instant::from_unix_secs(1),
                },
                value: Offer {
                    sku: SupplierSku { product_id: Some("product".into()), spec_id: "spec".into() },
                    name: "牛奶".into(),
                    specification: "250ml×12盒".into(),
                    unit: Some("箱".into()),
                    quote: None,
                    details: OfferDetails::default(),
                },
            },
        )
        .unwrap();
        let mut mapping = AdoptionMapping {
            category_id: "cat".into(),
            unit_id: "unit".into(),
            product_kind: "PHYSICAL".into(),
            company_name: None,
            company_description: None,
        };
        let mut resolution = AdoptionResolution {
            kind: MatchKind::Existing,
            expected_match: String::new(),
            sku_no: Some("SKU-1".into()),
            product_id: Some("company".into()),
            reason: String::new(),
            group_anchor: None,
            target: AdoptionTarget::Existing {
                sku_id: "sku".into(),
                expected_sku_version: 1,
                expected_product_version: 1,
                unit_id: "unit".into(),
                specification_confirmed: true,
            },
        };

        let original = resolution_digest(&item, &mapping, &resolution).unwrap();
        item.source_fingerprint = "background-image-archive".into();
        assert_eq!(original, resolution_digest(&item, &mapping, &resolution).unwrap());

        item.barcode = Some("00123".into());
        assert_ne!(original, resolution_digest(&item, &mapping, &resolution).unwrap());

        item.barcode = None;
        mapping.unit_id = "other".into();
        assert_ne!(original, resolution_digest(&item, &mapping, &resolution).unwrap());

        mapping.unit_id = "unit".into();
        if let AdoptionTarget::Existing { expected_sku_version, .. } = &mut resolution.target {
            *expected_sku_version = 2;
        }
        assert_ne!(original, resolution_digest(&item, &mapping, &resolution).unwrap());
    }

    #[test]
    fn grouped_preview_fixes_server_proof_and_ignores_only_parent_counter_changes() {
        let item = SupplierCatalogItem::observed(
            "connection",
            "supplier",
            "sync",
            Snapshot {
                stamp: SourceStamp {
                    revision: SourceRevision::Unversioned,
                    changed_at: None,
                    observed_at: Instant::from_unix_secs(1),
                },
                value: Offer {
                    sku: SupplierSku { product_id: Some("source".into()), spec_id: "5kg".into() },
                    name: "大米".into(),
                    specification: "5kg".into(),
                    unit: Some("袋".into()),
                    quote: None,
                    details: OfferDetails::default(),
                },
            },
        )
        .unwrap();
        let mapping = AdoptionMapping {
            category_id: "food".into(),
            unit_id: "bag".into(),
            product_kind: "PHYSICAL".into(),
            company_name: None,
            company_description: None,
        };
        let mut resolution = AdoptionResolution {
            kind: MatchKind::Existing,
            expected_match: String::new(),
            sku_no: Some("SKU-1".into()),
            product_id: Some("company".into()),
            reason: String::new(),
            target: AdoptionTarget::Existing {
                sku_id: "sku".into(),
                expected_sku_version: 1,
                expected_product_version: 2,
                unit_id: "bag".into(),
                specification_confirmed: true,
            },
            group_anchor: Some(BatchMatchAnchor {
                source: item.clone(),
                mapping: mapping.clone(),
                target: BatchAnchorTarget {
                    product_id: "company".into(),
                    sku_id: "anchor".into(),
                    sku_version: 1,
                    product_version: 2,
                    product_revision_id: "revision".into(),
                },
            }),
        };

        let initial = resolution_digest(&item, &mapping, &resolution).unwrap();
        if let AdoptionTarget::Existing { expected_product_version, .. } = &mut resolution.target {
            *expected_product_version += 1;
        }
        assert_eq!(initial, resolution_digest(&item, &mapping, &resolution).unwrap());

        if let AdoptionTarget::Existing { expected_sku_version, .. } = &mut resolution.target {
            *expected_sku_version += 1;
        }
        assert_ne!(initial, resolution_digest(&item, &mapping, &resolution).unwrap());

        if let AdoptionTarget::Existing { expected_sku_version, .. } = &mut resolution.target {
            *expected_sku_version = 1;
        }
        resolution.group_anchor.as_mut().unwrap().target.product_revision_id = "new-revision".into();
        assert_ne!(initial, resolution_digest(&item, &mapping, &resolution).unwrap());

        resolution.group_anchor = None;
        assert_ne!(initial, resolution_digest(&item, &mapping, &resolution).unwrap());
    }
}
