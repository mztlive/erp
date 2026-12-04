//! 门户申请的统一材料授权入口与真实来源事实。

mod material;

use application_core::AuditActor;
use erp_catalog::portal::{CatalogPortalExt, NewProductDraft};
use erp_identity::{AccessTarget, AuthorizationService};
pub(super) use erp_permissions::internal::{
    PortalMaterialAction as RequestAction, PortalMaterialKind as RequestKind,
};
use erp_supplier::portal::{CooperationApplication, CooperationRepository};
use erp_supply::portal::{OfferingApplication, PortalSupplyExt};
use mongodb::Database;
use persistence_core::Executor;

use crate::Result;
pub use material::material_facts_port;

pub(super) struct RequestTarget {
    id: String,
    version: u64,
    supplier: String,
    offering: Option<String>,
    kind: RequestKind,
}

impl RequestTarget {
    // 从原执行器读取的供给申请提取完整来源身份。
    //
    // app 为拥有领域返回的真实申请。
    //
    // 固定申请类型及当前供应商、供给来源。
    //
    // 不执行 I/O。
    pub(super) fn offering(app: &OfferingApplication) -> Self {
        Self {
            id: app.base.id.clone(),
            version: app.base.version,
            supplier: app.supplier_id.clone(),
            offering: app.snapshot.target().map(|(id, _, _)| id.to_string()),
            kind: app.snapshot.material_kind(),
        }
    }

    // 从真实新品草稿提取其供应商来源。
    //
    // draft 为拥有领域返回的草稿。
    //
    // 新品申请固定身份。
    //
    // 不执行 I/O。
    pub(super) fn new_product(draft: &NewProductDraft) -> Self {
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

    pub(super) fn kind_for_supplier(&self, supplier_id: Option<&str>) -> Option<RequestKind> {
        supplier_id.is_none_or(|id| id == self.supplier.as_str()).then_some(self.kind)
    }

    // 按拥有领域加载精确申请，不由客户端选择来源类型。
    //
    // db、id、executor 为原数据库、申请身份及读取执行器。
    //
    // 真实申请及其完整来源；不存在时返回 None。
    //
    // 拥有领域读取失败保留原分类。
    pub(super) async fn load(db: &Database, id: &str, executor: &mut dyn Executor) -> Result<Option<Self>> {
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
pub(super) async fn require_request(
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
