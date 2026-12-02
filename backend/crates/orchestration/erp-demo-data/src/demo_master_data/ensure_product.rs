//! 生成或恢复演示商品。商品引用已经生成的单位、品牌和分类。

use std::collections::HashMap;

use application_core::AuditActor;
use erp_catalog::{CatalogExt, CreateProductRequest, HandoverProductRequest, Product};
use erp_core::ids::{ProductBrandId, ProductCategoryId, UnitOfMeasureId};
use erp_master_data::handover_product;
use erp_master_data::product_handover::CatalogHandoverPorts;
use erp_permissions::catalog as catalog_permissions;
use erp_workflow::ports::WorkflowAuthorizationPort;
use persistence_core::{ReadExecutor, Transactional};

use super::ensure_dictionary::EnsureOutcome;
use super::plan::{DemoKind, DemoStep};
use super::record::{self, DemoMasterRecord};
use super::{DemoMasterDataProcess, lifecycle, spec};
use crate::{Error, Result};

impl<A: WorkflowAuthorizationPort> DemoMasterDataProcess<A> {
    // 将商品种子的字典引用解析为真实 ID，再走正式创建或恢复流程，使商品及 SKU 可供后续补图、供给和上架复用。引用、编号归属或写入无效时停止。
    pub(super) async fn ensure_product(
        &self,
        actor: &AuditActor,
        step: &DemoStep,
        records: &HashMap<String, DemoMasterRecord>,
        template: &CreateProductRequest,
    ) -> Result<EnsureOutcome> {
        let maintainer_id = self.account_id(&spec::foundation_spec().product_maintainer_account).await?;
        if let Some(existing) = self
            .db
            .products()
            .find_one_by_field_including_deleted("product_no", step.key.clone(), &mut ReadExecutor::default())
            .await?
        {
            return self.adopt_product(actor, step, &existing, &maintainer_id).await;
        }

        let request = product_request(template, records, &maintainer_id)?;
        let id = self.create_demo_product(request, actor).await?;

        let sku_ids = self.sku_ids(&id).await?;
        record::save(&self.db, step, id, sku_ids).await?;
        Ok(EnsureOutcome::Created)
    }

    // 校验已存在商品的登记归属，必要时恢复商品和 SKU，再用正式交接对齐采购维护责任，不认领同编号的非演示商品。
    async fn adopt_product(
        &self,
        actor: &AuditActor,
        step: &DemoStep,
        product: &Product,
        maintainer_id: &str,
    ) -> Result<EnsureOutcome> {
        let id = &product.base.id;
        record::ensure_owned(&self.db, &step.key, id).await?;
        let sku_ids = self.sku_ids(id).await?;

        let live = product.base.deleted_at == entity_core::NOT_DELETED_TIMESTAMP;
        if !live {
            lifecycle::restore_product_graph(&self.db, self.authorization.clone(), actor, id, &sku_ids)
                .await?;
        }

        self.align_product_maintainer(actor, id, maintainer_id).await?;
        record::save(&self.db, step, id.to_string(), sku_ids).await?;
        Ok(if live { EnsureOutcome::Skipped } else { EnsureOutcome::Restored })
    }

    // 用恢复后的最新商品版本和有效岗位组织准备交接，仅在责任未对齐时提交；交接失败即停止本次生成。
    async fn align_product_maintainer(
        &self,
        actor: &AuditActor,
        id: &str,
        maintainer_id: &str,
    ) -> Result<()> {
        let access = self.ports.catalog_access.clone();
        let read_access = access.clone();
        let read_actor = actor.clone();
        let product_id = id.to_owned();
        let maintainer_id = maintainer_id.to_owned();

        let request = self
            .db
            .client()
            .with_transaction(move |executor| {
                Box::pin(async move {
                    let (maintainer, org) =
                        read_access.maintainer_org(Some(&maintainer_id), &read_actor, executor).await?;
                    let product = read_access
                        .require_product(
                            &read_actor,
                            &catalog_permissions::PRODUCT_PRODUCT_UPDATE,
                            &product_id,
                            executor,
                        )
                        .await?;
                    Ok::<_, Error>(product_handover_request(&product, &maintainer, &org))
                })
            })
            .await?;

        if let Some(request) = request {
            handover_product(
                self.db.clone(),
                self.authorization.clone(),
                CatalogHandoverPorts::new(access, self.ports.catalog.clone()),
                id,
                request,
                actor,
            )
            .await?;
        }
        Ok(())
    }

    // 读取该商品当前和历史 SKU 的实际主键，供恢复商品关系及登记清单使用。
    async fn sku_ids(&self, product_id: &str) -> Result<Vec<String>> {
        let skus = self
            .db
            .skus()
            .find_many_by_field_including_deleted(
                "product_id",
                product_id.to_string(),
                &mut ReadExecutor::default(),
            )
            .await?;
        Ok(skus.into_iter().map(|sku| sku.base.id).collect())
    }
}

// 只将种类正确且未删除的清单记录解析为真实 ID，防止商品引用未准备或已失效的字典。
fn required_link(records: &HashMap<String, DemoMasterRecord>, key: &str, kind: DemoKind) -> Result<String> {
    let record = records
        .get(key)
        .filter(|record| !record.removed && record.kind() == Some(kind))
        .ok_or_else(|| {
            Error::ValidationError(crate::errors::formatting::demo_master_data!(
                generate_data_invalid,
                key = key
            ))
        })?;
    Ok(record.entity_id.clone())
}

// 用当前环境的字典 ID 和采购维护人构造商品请求，保持模板价格、规格和 SKU 编号不变。
fn product_request(
    template: &CreateProductRequest,
    records: &HashMap<String, DemoMasterRecord>,
    maintainer_id: &str,
) -> Result<CreateProductRequest> {
    let mut request = template.clone();
    request.maintainer_user_id = Some(maintainer_id.to_string());
    request.brand_id =
        ProductBrandId::new(required_link(records, template.brand_id.as_ref(), DemoKind::Brand)?);
    request.category_id =
        ProductCategoryId::new(required_link(records, template.category_id.as_ref(), DemoKind::Category)?);
    for sku in &mut request.skus {
        sku.base_unit_id =
            UnitOfMeasureId::new(required_link(records, sku.base_unit_id.as_ref(), DemoKind::Unit)?);
    }
    Ok(request)
}

// 仅在维护人或业务组织尚未对齐时，按当前版本构造可重试的交接请求，避免覆盖已完成的演示交接。
fn product_handover_request(
    product: &Product,
    maintainer: &str,
    org: &str,
) -> Option<HandoverProductRequest> {
    if product.maintainer_user_id == maintainer && product.business_org_unit_id == org {
        return None;
    }
    Some(HandoverProductRequest {
        target_user_id: maintainer.to_string(),
        target_org_unit_id: Some(org.to_string()),
        reason: "演示商品交给采购账号及其主属部门".to_string(),
        expected_version: product.base.version,
        idempotency_key: format!("demo-product-handover-{}", product.base.version),
    })
}

#[cfg(test)]
mod tests {
    use erp_catalog::EnableStatus;
    use erp_catalog::entity::catalog::product::ProductData;
    use erp_core::ids::ProductId;
    use validator::Validate;

    use super::*;
    use crate::demo_master_data::plan;
    use crate::demo_master_data::seed::SeedRequest;

    #[test]
    fn references_resolve_to_registered_ids_and_reject_missing_removed_or_wrong_kind() {
        let steps = plan::demo_steps().unwrap();
        let SeedRequest::Product(template) = &steps.last().unwrap().request else {
            panic!("missing product")
        };
        let mut records = HashMap::new();
        for (key, kind, id) in [
            (template.brand_id.as_ref(), DemoKind::Brand, "brand-db-id"),
            (template.category_id.as_ref(), DemoKind::Category, "category-db-id"),
            (template.skus[0].base_unit_id.as_ref(), DemoKind::Unit, "unit-db-id"),
        ] {
            records.insert(
                key.to_string(),
                DemoMasterRecord {
                    key: key.into(),
                    kind: kind.as_str().into(),
                    entity_id: id.into(),
                    related_ids: vec![],
                    label: "label".into(),
                    removed: false,
                },
            );
        }

        let request = product_request(template, &records, "buyer-db-id").unwrap();
        assert_eq!(request.maintainer_user_id.as_deref(), Some("buyer-db-id"));
        assert_eq!(request.brand_id.as_ref(), "brand-db-id");
        assert_eq!(request.category_id.as_ref(), "category-db-id");
        assert_eq!(request.skus[0].base_unit_id.as_ref(), "unit-db-id");
        assert_eq!(request.skus[0].sales_visible_price_gross, template.skus[0].sales_visible_price_gross);

        let brand = records.get_mut(template.brand_id.as_ref()).unwrap();
        brand.removed = true;
        assert!(product_request(template, &records, "buyer-db-id").is_err());

        let brand = records.get_mut(template.brand_id.as_ref()).unwrap();
        brand.removed = false;
        brand.kind = DemoKind::Category.as_str().into();
        assert!(product_request(template, &records, "buyer-db-id").is_err());

        records.remove(template.brand_id.as_ref());
        assert!(product_request(template, &records, "buyer-db-id").is_err());
    }

    #[test]
    fn existing_demo_product_handover_aligns_owner_and_org_and_then_skips() {
        let mut product = existing_product("admin", "system-org");
        product.base.version = 7;
        let request = product_handover_request(&product, "buyer-db-id", "procurement-org").unwrap();
        request.validate().unwrap();
        assert_eq!(request.expected_version, 7);
        assert_eq!(request.idempotency_key, "demo-product-handover-7");
        let retry = product_handover_request(&product, "buyer-db-id", "procurement-org").unwrap();
        assert_eq!(serde_json::to_value(&request).unwrap(), serde_json::to_value(retry).unwrap());

        product.handover(request.target_user_id, request.target_org_unit_id, "admin").unwrap();
        assert_eq!(product.maintainer_user_id, "buyer-db-id");
        assert_eq!(product.business_org_unit_id, "procurement-org");
        assert_eq!(product.stable.created_by, "admin");
        assert!(product_handover_request(&product, "buyer-db-id", "procurement-org").is_none());
    }

    #[test]
    fn matching_owner_with_old_org_still_requires_handover() {
        let mut product = existing_product("buyer-db-id", "system-org");
        let first = product_handover_request(&product, "buyer-db-id", "procurement-org").unwrap();
        assert_eq!(first.target_org_unit_id.as_deref(), Some("procurement-org"));
        product.base.version += 1;
        let next = product_handover_request(&product, "buyer-db-id", "procurement-org").unwrap();
        assert_ne!(first.idempotency_key, next.idempotency_key);
    }

    /// 构造具有有效责任的旧演示商品，不依赖真实数据库。
    fn existing_product(owner: &str, org: &str) -> Product {
        let steps = plan::demo_steps().unwrap();
        let SeedRequest::Product(template) = &steps.last().unwrap().request else {
            panic!("missing product")
        };
        let mut product = Product::new(
            ProductId::new("demo-product"),
            ProductData {
                product_no: template.product_no.clone().unwrap(),
                product_kind: template.product_kind,
                status: EnableStatus::Active,
                maintainer_user_id: owner.into(),
                business_org_unit_id: org.into(),
            },
            "admin",
        )
        .unwrap();
        product.base = entity_core::BaseModel::fake();
        product
    }
}
