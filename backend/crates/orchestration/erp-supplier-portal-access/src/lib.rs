//! 门户申请的统一材料授权入口与真实来源事实。

mod errors;
mod material;
mod qualification;

pub use erp_query_error::{Error, Result};
pub use qualification::{
    request_readable, request_reviewable, require_internal_actor, require_request_review,
};

use application_core::AuditActor;
use erp_catalog::portal::{CatalogPortalExt, NewProductDraft};
use erp_identity::{AccessTarget, AuthorizationService};
use erp_permissions::internal::{PortalMaterialAction as RequestAction, PortalMaterialKind as RequestKind};
use erp_supplier::portal::{CooperationApplication, CooperationRepository};
use erp_supply::portal::{OfferingApplication, PortalSupplyExt};
use mongodb::Database;
use persistence_core::Executor;

pub use material::material_facts_port;

/// 从拥有领域读取的申请身份和来源。
pub struct RequestTarget {
    id: String,
    version: u64,
    supplier: String,
    offering: Option<String>,
    kind: RequestKind,
}

impl RequestTarget {
    /// 从供给申请提取供应商、供给和申请类型。
    pub fn offering(app: &OfferingApplication) -> Self {
        Self {
            id: app.base.id.clone(),
            version: app.base.version,
            supplier: app.supplier_id.clone(),
            offering: app.snapshot.target().map(|(id, _, _)| id.to_string()),
            kind: app.snapshot.material_kind(),
        }
    }

    /// 从新品草稿提取供应商和申请身份。
    pub fn new_product(draft: &NewProductDraft) -> Self {
        Self {
            id: draft.base.id.clone(),
            version: draft.base.version,
            supplier: draft.supplier_id.clone(),
            offering: None,
            kind: RequestKind::NewProduct,
        }
    }

    fn cooperation(app: &CooperationApplication) -> Self {
        Self {
            id: app.base.id.clone(),
            version: app.base.version,
            supplier: app.supplier_id.clone(),
            offering: None,
            kind: RequestKind::Cooperation,
        }
    }

    /// 返回当前供应商可处理的实际申请类型。
    pub fn kind_for_supplier(&self, supplier_id: Option<&str>) -> Option<RequestKind> {
        supplier_id.is_none_or(|id| id == self.supplier.as_str()).then_some(self.kind)
    }

    /// 按申请 ID 从拥有领域读取持久化的申请和来源。
    pub async fn load(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<Option<Self>> {
        if let Some(app) = db.portal_applications().find_by_id(id, executor).await? {
            Ok(Some(Self::offering(&app)))
        } else if let Some(draft) = db.new_product_drafts().find_by_id(id, executor).await? {
            Ok(Some(Self::new_product(&draft)))
        } else {
            Ok(CooperationRepository::new(db).find_any(id, executor).await?.as_ref().map(Self::cooperation))
        }
    }
}

// 按持久化申请种类执行固定材料授权。
//
// authorization 为共享服务，target 为同一执行器读取的真实申请。
//
// 完整来源和功能资格均成立时成功。
//
// 任一来源、真实申请种类或必要资格不符时拒绝。
async fn require_request(
    authorization: &AuthorizationService,
    actor: &AuditActor,
    target: RequestTarget,
    action: RequestAction,
    executor: &mut dyn Executor,
) -> Result<()> {
    authorization
        .require(actor, &action.permission(target.kind), AccessTarget::record(&target.id)?, executor)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dispatch_kind_respects_portal_supplier_scope_and_retains_offering_subtype() {
        let target = RequestTarget {
            id: "request".into(),
            version: 7,
            supplier: "supplier".into(),
            offering: Some("offering".into()),
            kind: RequestKind::OfferingUpdate,
        };
        assert!(target.kind_for_supplier(Some("other")).is_none());
        assert!(target.kind_for_supplier(Some("supplier")) == Some(RequestKind::OfferingUpdate));
        assert!(target.kind_for_supplier(None) == Some(RequestKind::OfferingUpdate));
    }
}
