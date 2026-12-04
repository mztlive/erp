//! 同一执行器下按 SKU 批量读取当前生效供给及其关联。
use std::collections::HashMap;

use entity_core::NOT_DELETED_TIMESTAMP_BSON;
use erp_core::ids::{SkuId, SupplierAccountId, SupplierOfferingId};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::{Executor, Result};

use crate::entity::supplier_offering::{
    OfferingSourceType, OfferingStatus, ResolvedDelivery, SupplierOffering, SupplierOfferingAvailability,
    SupplierOfferingRevision, resolve_offering_delivery,
};
use crate::repository::SupplierOfferingExt;
use crate::repository::prelude::*;

#[derive(Default)]
pub struct ActiveOfferings {
    pub offerings: Vec<SupplierOffering>,
    pub revisions: HashMap<String, SupplierOfferingRevision>,
    pub availabilities: HashMap<String, SupplierOfferingAvailability>,
    pub deliveries: HashMap<String, ResolvedDelivery>,
    pub supplier_ids: Vec<SupplierAccountId>,
}

impl ActiveOfferings {
    /// 按 SKU、供应商、供给 ID 排序。无关联行时保留缺键。
    pub async fn for_skus(db: &Database, sku_ids: &[SkuId], executor: &mut dyn Executor) -> Result<Self> {
        if sku_ids.is_empty() {
            return Ok(Self::default());
        }
        let sku_ids = application_core::dedup_ordered(sku_ids.iter().cloned());
        let offerings = db
            .supplier_offerings()
            .find_many_sorted(
                doc! {
                    "deleted_at": NOT_DELETED_TIMESTAMP_BSON,
                    "sku_id": { "$in": sku_ids.iter().map(ToString::to_string).collect::<Vec<_>>() },
                    "status": OfferingStatus::Active.as_str(),
                },
                doc! { "sku_id": 1, "supplier_id": 1, "id": 1 },
                executor,
            )
            .await?;
        let revision_ids = offerings
            .iter()
            .filter_map(|offering| offering.stable.current_revision_id.clone())
            .collect::<Vec<_>>();
        let revisions = db.supplier_offering_revisions().list_by_ids(&revision_ids, executor).await?;
        let offering_ids = offerings
            .iter()
            .map(|offering| SupplierOfferingId::new(offering.base.id.clone()))
            .collect::<Vec<_>>();
        let availabilities =
            db.supplier_offering_availabilities().find_by_offering_ids(&offering_ids, executor).await?;

        let supplier_ids =
            application_core::dedup_ordered(offerings.iter().map(|offering| offering.supplier_id.clone()));
        let templates = db.supplier_delivery_templates().list_by_suppliers(&supplier_ids, executor).await?;
        let deliveries = offerings
            .iter()
            .map(|offering| (offering.base.id.clone(), resolve_offering_delivery(offering, &templates)))
            .collect();
        Ok(Self {
            offerings,
            supplier_ids,
            deliveries,
            revisions: revisions.into_iter().map(|row| (row.base.id.clone(), row)).collect(),
            availabilities: availabilities
                .into_iter()
                .map(|row| (row.supplier_offering_id.to_string(), row))
                .collect(),
        })
    }
}

/// 以供应商与原订货码返回可人工维护的供给，供审核候选逐笔授权。
pub async fn existing_offerings(
    db: &Database,
    supplier_id: &str,
    ordering_code: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<SupplierOffering>> {
    db.supplier_offerings().find_many(existing_filter(supplier_id, ordering_code), executor).await
}

fn existing_filter(supplier_id: &str, ordering_code: &str) -> Document {
    doc! {
        "supplier_id": supplier_id,
        "supplier_sku_code": ordering_code,
        "source_type": {"$ne": OfferingSourceType::Api.as_str()},
        "status": {"$ne": OfferingStatus::Stopped.as_str()},
    }
}

#[cfg(test)]
mod review_candidates {
    use super::*;
    #[test]
    fn supplier_and_ordering_code_must_match_exactly() {
        let filter = existing_filter("supplier-a", "SKU.*001");
        assert_eq!(filter.get_str("supplier_id").unwrap(), "supplier-a");
        assert_eq!(filter.get_str("supplier_sku_code").unwrap(), "SKU.*001");
        assert!(!filter.contains_key("$or"));
        assert_eq!(filter.get_document("source_type").unwrap().get_str("$ne").unwrap(), "API");
        assert_eq!(filter.get_document("status").unwrap().get_str("$ne").unwrap(), "STOPPED");
    }
}
