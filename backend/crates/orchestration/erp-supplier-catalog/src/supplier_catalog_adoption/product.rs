use application_core::AuditActor;
use entity_core::BaseModel;
use erp_catalog::repository::prelude::*;
use erp_catalog::service::catalog::ProductDraft;
use erp_catalog::{CatalogExt, CreateProductBrandRequest, ProductSkuInput, Sku};
use erp_core::ids::ProductId;
use erp_permissions::catalog as catalog_permissions;
use erp_supply::catalog_adoption::{
    AdoptionRow, AdoptionTarget, BatchMatchAnchor, CatalogAdoptionExt, CatalogAdoptionProduct,
    adoption_identity,
};
use erp_supply::entity::supplier_catalog::SupplierCatalogItem;
use persistence_core::{Executor, NoTransaction};
use sha2::{Digest, Sha256};

use super::SupplierCatalogAdoptionProcess;
use super::request::{product_request, sku_input};
use crate::Result;
use crate::source_media::PreparedSourceMedia;

pub(super) struct PreparedAdoption {
    pub media: PreparedSourceMedia,
    pub materialized_item: SupplierCatalogItem,
    pub draft: Option<ProductDraft>,
    pub creates_product: bool,
    pub sku_input: Option<ProductSkuInput>,
    pub resolved_row: AdoptionRow,
    pub parent_product_id: Option<String>,
}

impl SupplierCatalogAdoptionProcess {
    pub(super) async fn prepare_row_with_anchor(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        actor: &AuditActor,
        command: &str,
        anchor: Option<&BatchMatchAnchor>,
    ) -> Result<PreparedAdoption> {
        let media = PreparedSourceMedia::from_archived(item);
        let cleanup = media.cleanup_handle();
        let outcome = self.prepare_row_with_media(item, row, actor, command, media, anchor).await;
        if outcome.is_err() {
            cleanup.discard_uncommitted().await;
        }
        outcome
    }

    async fn prepare_row_with_media(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        actor: &AuditActor,
        command: &str,
        media: PreparedSourceMedia,
        anchor: Option<&BatchMatchAnchor>,
    ) -> Result<PreparedAdoption> {
        let mut materialized_item = item.clone();
        media.apply_to(&mut materialized_item)?;

        let (source, target, acting, command_id, parent) =
            (item.clone(), row.clone(), actor.clone(), command.to_owned(), anchor.cloned());
        let mut resolved_row = self
            .with_snapshot(move |process, executor| {
                Box::pin(async move {
                    let resolved = process
                        .automatic_row_with_anchor(
                            &source,
                            &target,
                            &acting,
                            &command_id,
                            parent.as_ref(),
                            executor,
                        )
                        .await?;
                    process.prepare_source_unit(&source, &target, &resolved, &acting, executor).await?;
                    Ok(resolved)
                })
            })
            .await?;

        if let AdoptionTarget::Create { brand_id, .. } = &mut resolved_row.target
            && brand_id.is_empty()
        {
            *brand_id = self.resolve_source_brand(item, actor).await?;
        }

        let (draft, input) = self.prepare_product_target(item, &resolved_row, &media, actor, anchor).await?;
        Ok(PreparedAdoption {
            media,
            materialized_item,
            creates_product: draft.is_some(),
            draft,
            sku_input: input,
            resolved_row,
            parent_product_id: anchor.map(|value| value.target.product_id.clone()),
        })
    }

    // 在匹配快照外准备新商品草稿及规格输入，既有同源商品保留原映射。
    async fn prepare_product_target(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        media: &PreparedSourceMedia,
        actor: &AuditActor,
        anchor: Option<&BatchMatchAnchor>,
    ) -> Result<(Option<ProductDraft>, Option<ProductSkuInput>)> {
        if !matches!(row.target, AdoptionTarget::Create { .. }) {
            return Ok((None, None));
        }

        let request = product_request(item, row, media)?;
        let input = sku_input(item, row, media)?;

        let mapping = self
            .db
            .catalog_adoption_products()
            .find_by_id(&product_binding_id(item), &mut NoTransaction)
            .await?;
        let draft = match mapping {
            Some(_) => None,
            None if anchor.is_none() => Some(
                self.services.catalog.prepare_product_create(request, &media.pending_assets, actor).await?,
            ),
            None => None,
        };
        Ok((draft, Some(input)))
    }

    async fn prepare_source_unit(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        resolved: &AdoptionRow,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        if !matches!(&row.target, AdoptionTarget::Auto { mapping, .. } if mapping.unit_id.is_empty()) {
            return Ok(());
        }
        let unit_id = match &resolved.target {
            AdoptionTarget::Existing { unit_id, .. } | AdoptionTarget::Create { unit_id, .. } => unit_id,
            AdoptionTarget::Auto { .. } => {
                return Err(crate::errors::messages::supplier_catalog_adoption::unit_parse_failed());
            },
        };
        let name = item
            .suggested_unit()
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::product_unit_unavailable)?;
        self.services.catalog.ensure_source_unit(&name, unit_id, actor, executor).await?;
        Ok(())
    }

    async fn resolve_source_brand(&self, item: &SupplierCatalogItem, actor: &AuditActor) -> Result<String> {
        let name = source_brand_name(item.brand_name.as_deref());
        if let Some(brand) =
            self.db.product_brands().find_enabled_by_exact_name(name, &mut NoTransaction).await?
        {
            return Ok(brand.base.id);
        }

        let mut hasher = Sha256::new();
        hasher.update(name.as_bytes());
        hasher.update([0u8]);
        let code = format!("BRD-{}", hex::encode(&hasher.finalize()[..6])).to_uppercase();
        match self
            .services
            .catalog
            .product_brand_create(CreateProductBrandRequest::new(code, name), actor)
            .await
        {
            Ok(brand) => Ok(brand.id),
            Err(erp_catalog::Error::ConflictError(_)) => self
                .db
                .product_brands()
                .find_enabled_by_exact_name(name, &mut NoTransaction)
                .await?
                .map(|brand| brand.base.id)
                .ok_or_else(crate::errors::messages::supplier_catalog_adoption::create_conflict),
            Err(error) => Err(error.into()),
        }
    }

    pub(super) async fn materialize_target(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        prepared: &mut PreparedAdoption,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Sku> {
        let mapping =
            self.db.catalog_adoption_products().find_by_id(&product_binding_id(item), executor).await?;
        if let (Some(mapping), Some(expected)) = (&mapping, &prepared.parent_product_id)
            && mapping.product_id != *expected
        {
            return Err(crate::errors::messages::supplier_catalog_adoption::materialize_target_source_product_owner_mismatch());
        }
        let effective_mapping = mapping.clone().or_else(|| {
            prepared.parent_product_id.as_ref().map(|id| CatalogAdoptionProduct {
                base: BaseModel::new(product_binding_id(item)),
                connection_id: item.connection_id.clone(),
                source_product_id: item.product_id.clone(),
                product_id: id.clone(),
            })
        });

        let sku = match &row.target {
            AdoptionTarget::Auto { .. } => {
                return Err(crate::errors::messages::supplier_catalog_adoption::parse_failed());
            },
            AdoptionTarget::Existing { .. } => {
                self.reuse_target(item, &row.target, prepared, actor, executor).await?
            },
            AdoptionTarget::Create { .. } => {
                self.create_target(effective_mapping.as_ref(), item, row, prepared, actor, executor).await?
            },
        };

        if let Some(mapping) = mapping {
            if mapping.product_id != sku.product_id.as_ref() {
                return Err(crate::errors::messages::supplier_catalog_adoption::source_product_conflict());
            }
        } else {
            let mapping = CatalogAdoptionProduct {
                base: BaseModel::new(product_binding_id(item)),
                connection_id: item.connection_id.clone(),
                source_product_id: item.product_id.clone(),
                product_id: sku.product_id.to_string(),
            };
            self.db.catalog_adoption_products().create(&mapping, executor).await?;
        }
        Ok(sku)
    }

    async fn reuse_target(
        &self,
        item: &SupplierCatalogItem,
        target: &AdoptionTarget,
        prepared: &PreparedAdoption,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Sku> {
        let AdoptionTarget::Existing {
            sku_id, expected_sku_version, expected_product_version, unit_id, ..
        } = target
        else {
            return Err(crate::errors::messages::supplier_catalog_adoption::reuse_target_failed());
        };
        let sku = self.db.skus().find_by_id(sku_id, executor).await?.ok_or_else(
            crate::errors::messages::supplier_catalog_adoption::product_specification_not_found,
        )?;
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
        if !sku.is_active()
            || !product.is_active()
            || sku.base.version != *expected_sku_version
            || product.base.version != *expected_product_version
            || sku.base_unit_id.as_ref() != unit_id
        {
            return Err(crate::errors::messages::supplier_catalog_adoption::product_specification_changed());
        }

        if let Some(barcode) = &item.barcode {
            let mut revision = self
                .db
                .catalog()
                .current_sku_revision(&sku, executor)
                .await?
                .ok_or_else(crate::errors::messages::supplier_catalog_adoption::sku_missing)?;
            revision.barcode = Some(barcode.clone());
            self.db.catalog().claim_sku_barcode(&revision, executor).await?;
        }

        self.db.catalog().lock_match_target(&product, &sku, executor).await?;
        prepared.media.pending_assets.persist(&self.db, executor).await?;
        Ok(sku)
    }

    async fn create_target(
        &self,
        mapping: Option<&CatalogAdoptionProduct>,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        prepared: &mut PreparedAdoption,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<Sku> {
        self.ensure_create_dictionaries(item, row, executor).await?;
        let service = &self.services.catalog;

        if let Some(mapping) = mapping {
            self.ensure_bound_product(mapping, item, row, actor, executor).await?;
            prepared.media.pending_assets.persist(&self.db, executor).await?;
            let mut input = prepared.sku_input.take().ok_or_else(
                crate::errors::messages::supplier_catalog_adoption::specification_result_missing,
            )?;
            input.main_image_asset_id = prepared
                .media
                .carousel_media
                .iter()
                .find(|image| image.sort_order == 0)
                .map(|image| image.file_asset_id.clone());
            return Ok(service.append_source_sku(&mapping.product_id, input, actor, executor).await?);
        }

        let draft = prepared
            .draft
            .take()
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::source_product_changed)?;
        let product = service
            .write_product_draft(draft, actor, prepared.media.pending_assets.clone(), executor)
            .await?;

        let mut skus = self.db.catalog().skus_for_product(&ProductId::new(product.base.id), executor).await?;
        if skus.len() != 1 {
            return Err(crate::errors::messages::supplier_catalog_adoption::selection_specification_failed());
        }
        Ok(skus.remove(0))
    }

    async fn ensure_create_dictionaries(
        &self,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let AdoptionTarget::Create { category_id, brand_id, unit_id, .. } = &row.target else {
            return Ok(());
        };
        let request = product_request(item, row, &PreparedSourceMedia::empty())?;
        self.db
            .product_categories()
            .find_by_id(category_id, executor)
            .await?
            .filter(|category| category.is_active() && category.product_kind == request.product_kind)
            .ok_or_else(crate::errors::messages::supplier_catalog_adoption::product_unsupported)?;

        let brand =
            self.db.product_brands().find_by_id(brand_id, executor).await?.filter(|brand| brand.is_active());
        let unit =
            self.db.unit_of_measures().find_by_id(unit_id, executor).await?.filter(|unit| unit.is_active());
        if brand.is_none() || unit.is_none() {
            return Err(crate::errors::messages::supplier_catalog_adoption::unit_not_found());
        }
        Ok(())
    }

    async fn ensure_bound_product(
        &self,
        mapping: &CatalogAdoptionProduct,
        item: &SupplierCatalogItem,
        row: &AdoptionRow,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<()> {
        let request = product_request(item, row, &PreparedSourceMedia::empty())?;
        let product = self
            .services
            .catalog_access
            .require_product(
                actor,
                &catalog_permissions::PRODUCT_PRODUCT_UPDATE,
                &mapping.product_id,
                executor,
            )
            .await?;
        let revision = self.db.catalog().current_product_revision(&product, executor).await?.ok_or_else(
            crate::errors::messages::supplier_catalog_adoption::ensure_bound_product_product_missing,
        )?;
        if product.product_kind != request.product_kind
            || revision.category_id != request.category_id
            || revision.brand_id != request.brand_id
        {
            return Err(crate::errors::messages::supplier_catalog_adoption::source_product_mismatch());
        }
        Ok(())
    }
}

pub(super) fn product_binding_id(item: &SupplierCatalogItem) -> String {
    adoption_identity(&[&item.connection_id, &item.product_id])
}

fn source_brand_name(name: Option<&str>) -> &str {
    name.map(str::trim).filter(|name| !name.is_empty()).unwrap_or("无品牌")
}

#[cfg(test)]
mod tests {
    use super::source_brand_name;

    #[test]
    fn source_brand_name_uses_supplier_name_or_unbranded_fallback() {
        assert_eq!(source_brand_name(Some("  山姆  ")), "山姆");
        assert_eq!(source_brand_name(None), "无品牌");
        assert_eq!(source_brand_name(Some("  ")), "无品牌");
    }
}
