//! 一行联合导入的事务步骤；所有领域读写和审计共用调用方执行器。

use application_core::AuditActor;
use async_trait::async_trait;
use erp_audit::AuditActorLogs;
use erp_audit::execution::persist_log;
use erp_catalog::CatalogExt;
use erp_catalog::repository::prelude::*;
use erp_core::ids::{ProductId, SkuId, SupplierAccountId};
use erp_permissions::catalog as catalog_permissions;
use erp_supplier_catalog::supply_governance::offering::MongoOfferingQualification;
use erp_supply::ports::offering_qualification::QualificationPort;
use erp_supply::repository::{SupplierOfferingExt, SupplierOfferingRepositoryExt};
use erp_supply::service::supplier_offering::CommandPreparation;
use persistence_core::Executor;

use super::ProductImportProcess;
use super::identity::NormalizedImportRow;
use super::joint::{PreparedProduct, ProductWrite};
use super::row::RowImportOutcome;
use super::supply_input::SupplyImportInput;
#[cfg(test)]
use crate::Error;
use crate::Result;
use crate::errors::messages::product_import as feedback;

pub(super) struct StoredProduct {
    id: String,
    sku_id: String,
    changed: bool,
}

#[async_trait]
pub(super) trait RowCommitPort: Send {
    async fn supplier(&mut self, executor: &mut dyn Executor) -> Result<SupplierAccountId>;
    async fn product(&mut self, executor: &mut dyn Executor) -> Result<StoredProduct>;
    async fn offering(
        &mut self,
        supplier: &SupplierAccountId,
        product: &StoredProduct,
        executor: &mut dyn Executor,
    ) -> Result<bool>;
}

// 商品与供给联合导入已准备好外部媒体后，在调用方的行事务先重验供应商，再写目录与供给；任一步失败由外层整体回滚。
// 供给和商品都未变更时，将该行标记为跳过。
pub(super) async fn commit_row<P: RowCommitPort>(
    port: &mut P,
    executor: &mut dyn Executor,
) -> Result<RowImportOutcome> {
    let supplier = port.supplier(executor).await?;
    let product = port.product(executor).await?;
    let created = port.offering(&supplier, &product, executor).await?;

    let message = if created {
        "商品及供应商供给已导入，可供数量初始为 999"
    } else {
        feedback::ROW_SUPPLY_ALREADY_EXISTS
    };
    Ok(RowImportOutcome::new(message.into())
        .with_product_id(Some(product.id))
        .with_skipped(!created && !product.changed))
}

pub(super) struct ImportCommit<'a> {
    pub process: &'a ProductImportProcess,
    pub input: &'a SupplyImportInput,
    pub row: &'a NormalizedImportRow,
    pub actor: &'a AuditActor,
    pub prepared: Option<PreparedProduct>,
}

#[async_trait]
impl RowCommitPort for ImportCommit<'_> {
    async fn supplier(&mut self, executor: &mut dyn Executor) -> Result<SupplierAccountId> {
        self.process.import_supplier(self.input, self.actor, executor).await
    }

    async fn product(&mut self, executor: &mut dyn Executor) -> Result<StoredProduct> {
        let prepared = self.prepared.take().expect("每个行计划只在本次事务中消费一次");
        let service = self.process.services.scoped_catalog.clone();
        let changed = !matches!(prepared.write, ProductWrite::Existing(_));
        let product = match prepared.write {
            ProductWrite::Create(draft) => {
                service.write_product_draft(draft, self.actor, prepared.pending, executor).await?
            },
            ProductWrite::Update(plan) => {
                service.write_spec_edit_plan(plan, self.actor, prepared.pending, executor).await?
            },
            ProductWrite::Existing(id) => {
                self.process
                    .services
                    .catalog_access
                    .clone()
                    .require_product(self.actor, &catalog_permissions::PRODUCT_PRODUCT_DETAIL, &id, executor)
                    .await?
            },
        };

        let skus = self
            .process
            .db
            .skus()
            .find_by_product_ids(&[ProductId::new(product.base.id.clone())], executor)
            .await?;
        let revisions = self.process.db.catalog().current_sku_revisions(&skus, executor).await?;
        let sku = self
            .row
            .matching_sku(&skus, &revisions)?
            .ok_or_else(crate::errors::messages::product_import::product_specification_changed)?;
        Ok(StoredProduct { id: product.base.id, sku_id: sku.base.id.clone(), changed })
    }

    async fn offering(
        &mut self,
        supplier: &SupplierAccountId,
        product: &StoredProduct,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        self.process.write_import_offering(self.input, supplier, &product.sku_id, self.actor, executor).await
    }
}

impl ProductImportProcess {
    // 商品行已定位最终 SKU 后，按当前供应商资格建立缺失的供给；已有供给只复用身份，不重置原成本或可供数量。
    async fn write_import_offering(
        &self,
        input: &SupplyImportInput,
        supplier: &SupplierAccountId,
        sku_id: &str,
        actor: &AuditActor,
        executor: &mut dyn Executor,
    ) -> Result<bool> {
        let qualification = MongoOfferingQualification::new(self.db.clone());
        qualification
            .ensure_qualified(supplier, &SkuId::new(sku_id), input.terms.valid_from.parse()?, executor)
            .await?;

        if let Some(existing) = self
            .db
            .supplier_offerings()
            .find_by_supplier_identity(supplier, &input.supplier_sku_code, executor)
            .await?
        {
            self.services.offering_access.clone().require_create(actor, &existing, executor).await?;
            if existing.sku_id.as_ref() != sku_id {
                return Err(crate::errors::messages::product_import::sku_supplier_conflict());
            }
            return Ok(false);
        }

        let request = input.request(supplier.as_ref(), sku_id);
        let service = self.services.offerings.clone();
        let prepared = service.prepare_create(&request, actor, &qualification, executor).await?;
        let CommandPreparation::Apply(prepared) = prepared else {
            return Err(crate::errors::messages::product_import::import_record_unavailable());
        };

        let audit = actor.clone().resource_log_with_message(
            "supplier_offering.create",
            "supplier_offering",
            prepared.offering.base.id.clone(),
            Some(request.change_reason),
        )?;
        service.persist_created(&prepared, executor).await?;
        persist_log(&self.db, &audit, executor).await?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use persistence_core::ReadExecutor;

    use super::*;

    type Marker = ReadExecutor;
    struct Recorder {
        calls: Vec<&'static str>,
        pointer: usize,
        fail: Option<&'static str>,
        new_supply: bool,
    }
    impl Recorder {
        fn record(&mut self, call: &'static str, executor: &mut dyn Executor) -> Result<()> {
            assert_eq!(executor as *mut dyn Executor as *mut () as usize, self.pointer);
            self.calls.push(call);
            if self.fail == Some(call) {
                return Err(Error::ValidationError(call.into()));
            }
            Ok(())
        }
    }
    #[async_trait]
    impl RowCommitPort for Recorder {
        async fn supplier(&mut self, executor: &mut dyn Executor) -> Result<SupplierAccountId> {
            self.record("supplier", executor)?;
            Ok(SupplierAccountId::new("supplier-1"))
        }
        async fn product(&mut self, executor: &mut dyn Executor) -> Result<StoredProduct> {
            self.record("product", executor)?;
            Ok(StoredProduct { id: "product-1".into(), sku_id: "sku-1".into(), changed: false })
        }
        async fn offering(
            &mut self,
            supplier: &SupplierAccountId,
            product: &StoredProduct,
            executor: &mut dyn Executor,
        ) -> Result<bool> {
            assert_eq!(supplier.as_ref(), "supplier-1");
            assert_eq!(product.sku_id, "sku-1");
            self.record("offering", executor)?;
            Ok(self.new_supply)
        }
    }

    #[tokio::test]
    async fn supplier_failure_stops_writes_and_existing_sku_still_gets_offering() {
        for fail in [Some("supplier"), Some("product"), Some("offering"), None] {
            let mut executor = Marker::default();
            let mut port = Recorder {
                calls: vec![],
                pointer: &mut executor as *mut Marker as usize,
                fail,
                new_supply: true,
            };
            let result = commit_row(&mut port, &mut executor).await;
            let order = ["supplier", "product", "offering"];
            if let Some(fail) = fail {
                assert!(matches!(result, Err(Error::ValidationError(message)) if message == fail));
                assert_eq!(port.calls, order[..=order.iter().position(|call| *call == fail).unwrap()]);
            } else {
                assert!(!result.unwrap().skipped);
                assert_eq!(port.calls, order);
                port.new_supply = false;
                assert!(commit_row(&mut port, &mut executor).await.unwrap().skipped);
            }
        }
    }
}
