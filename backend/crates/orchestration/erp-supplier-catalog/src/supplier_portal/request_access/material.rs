//! 内部材料事实适配；固定资格及来源规则由 identity 执行。
use std::sync::Arc;

use async_trait::async_trait;
use erp_identity::entity::authorization::{
    AccessContext, FactValue, ObjectFacts, RelatedObjects, RelationKey,
};
use erp_identity::service::authorization::materials::{check_kind, ensure_supplier_active};
use erp_identity::{AccessFactsPort, ResourceTargets, Result};
use erp_supplier::SupplierExt;
use erp_supply::SupplierOfferingExt;
use mongodb::Database;
use persistence_core::Executor;

use super::{RequestKind, RequestTarget};
use crate::errors::messages::supplier_portal::{material_offering_not_found, material_supplier_not_found};

const MATERIAL_RESOURCE: &str = "supplier_portal_material";

/// 构造从拥有领域读取真实申请和完整来源的事实适配器。
///
/// db 为各拥有领域所在数据库。
///
/// 不保存请求种类或临时目标的资源事实读取器。
///
/// 不执行 I/O。
pub fn material_facts_port(db: Database) -> Arc<dyn AccessFactsPort> {
    Arc::new(RequestFacts { db })
}
struct RequestFacts {
    db: Database,
}
#[async_trait]
impl AccessFactsPort for RequestFacts {
    async fn load(
        &self,
        context: &AccessContext,
        ids: &ResourceTargets,
        executor: &mut dyn Executor,
    ) -> Result<Vec<ObjectFacts>> {
        let mut objects = Vec::new();
        for id in ids.ids() {
            let Some(target) = RequestTarget::load(&self.db, id, executor).await? else {
                continue;
            };
            check_kind(&context.permission, target.kind)?;
            objects.push(self.object(context, target, executor).await?);
        }
        Ok(objects)
    }
}
impl RequestFacts {
    async fn object(
        &self,
        context: &AccessContext,
        target: RequestTarget,
        executor: &mut dyn Executor,
    ) -> Result<ObjectFacts> {
        let supplier = self
            .db
            .supplier_accounts()
            .find_by_id(&target.supplier, executor)
            .await?
            .ok_or_else(material_supplier_not_found)?;
        ensure_supplier_active(&context.permission, supplier.is_active())?;
        let supplier_facts = source_facts(
            "supplier",
            supplier.base.id,
            supplier.base.version,
            supplier.maintainer_user_id,
            supplier.business_org_unit_id,
        );
        let mut root = request_root(&target, supplier_facts)?;

        if let Some(id) = target.offering {
            let offering = self
                .db
                .supplier_offerings()
                .find_by_id(&id, executor)
                .await?
                .ok_or_else(material_offering_not_found)?;
            root.relations.insert(
                RelationKey::parse("offering")?,
                RelatedObjects {
                    expected_ids: [id].into(),
                    objects: vec![source_facts(
                        "supplier_offering",
                        offering.base.id,
                        offering.base.version,
                        offering.maintainer_user_id,
                        offering.business_org_unit_id,
                    )],
                },
            );
        }
        Ok(root)
    }
}
// 原申请身份、种类及供应商引用均来自同次持久化读取。
fn request_root(target: &RequestTarget, supplier: ObjectFacts) -> Result<ObjectFacts> {
    let mut root = ObjectFacts {
        resource: MATERIAL_RESOURCE.into(),
        id: target.id.clone(),
        version: target.version.to_string(),
        subject_type: FactValue::Known(
            match target.kind {
                RequestKind::OfferingCreate => "offering_create",
                RequestKind::OfferingUpdate => "offering_update",
                RequestKind::NewProduct => "new_product",
                RequestKind::Cooperation => "cooperation",
            }
            .into(),
        ),
        ..Default::default()
    };
    root.relations.insert(
        RelationKey::parse("supplier")?,
        RelatedObjects { expected_ids: [target.supplier.clone()].into(), objects: vec![supplier] },
    );
    Ok(root)
}
fn source_facts(resource: &str, id: String, version: u64, owner: String, org: String) -> ObjectFacts {
    ObjectFacts {
        resource: resource.into(),
        id,
        version: version.to_string(),
        owner_id: FactValue::Known(Some(owner)),
        org_unit_id: FactValue::Known(Some(org)),
        ..Default::default()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_sources_keep_current_ownership_and_version() {
        let facts = source_facts("supplier", "supplier".into(), 7, "owner".into(), "org".into());
        assert_eq!(facts.version, "7");
        assert_eq!(facts.owner_id, FactValue::Known(Some("owner".into())));
        assert_eq!(facts.org_unit_id, FactValue::Known(Some("org".into())));
    }
}
