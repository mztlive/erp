//! 采购、选品和库存的事实及静态查询实现绑定，不声明权限政策。
use std::sync::Arc;

use erp_approval_runtime::commerce_authorization::{inventory_objects, purchase_objects};
use erp_identity::Result;
use erp_identity::ports::{AccessFactsPort, AccessMapping};
use erp_inventory::InventoryAction;
use erp_inventory::repository::inventory::authorization::InventoryMapping;
use erp_permissions::{internal, inventory, purchase_order, sales_selection as selection};
use erp_procurement::authorization::PurchaseMapping;
use erp_sales::repository::sales_selection::authorization::{SelectionFacts, SelectionMapping};
use mongodb::Database;

use super::{FactsBindings, MappingBindings};

// 建立采购、选品与库存的全部实现绑定，供统一 Builder 校验。
// 按资源唯一的 Facts，以及按固定查询权限绑定的 Mapping。
// 固定模型标识或来源模型不匹配时拒绝；构造不执行 I/O。
pub(super) fn bindings(
    db: Database,
    customer_facts: Arc<dyn AccessFactsPort>,
    customer_mapping: Arc<dyn AccessMapping>,
    warehouse_facts: Arc<dyn AccessFactsPort>,
    warehouse_mapping: Arc<dyn AccessMapping>,
) -> Result<(FactsBindings, MappingBindings, Arc<dyn AccessMapping>)> {
    let purchase = purchase_mapping()?;
    let selections = Arc::new(SelectionFacts::new(db.clone(), customer_facts));
    let inventory = inventory_objects(db.clone(), warehouse_facts);
    let mut facts: FactsBindings = vec![
        ("purchase_order".into(), purchase_objects(db)),
        ("sales_selection_booklet".into(), selections.clone()),
        ("sales_selection_proposal".into(), selections),
    ];
    facts.extend(
        ["stock_balance", "stock_movement", "stock_reservation", "stock_adjustment"]
            .into_iter()
            .map(|resource| (resource.into(), inventory.clone())),
    );
    let mut mappings = vec![
        (purchase_order::LIST, purchase.clone()),
        (purchase_order::DETAIL, purchase.clone()),
        (internal::PURCHASE_DELIVERY_OPTIONS_READ, purchase.clone()),
        (internal::PAYMENT_REQUEST_CANDIDATES, purchase.clone()),
        (internal::PURCHASE_PORTAL_IMPACT_READ, purchase.clone()),
    ];
    selection_mappings(customer_mapping, &mut mappings)?;
    inventory_mappings(warehouse_mapping, &mut mappings)?;
    Ok((facts, mappings, purchase))
}

// 构造完整采购来源映射，供单次组合根装配共享。
// 可供采购入口与财务来源复用的共享静态 Mapping。
// 固定采购模型不满足接入合同时返回错误。
pub(super) fn purchase_mapping() -> Result<Arc<dyn AccessMapping>> {
    Ok(Arc::new(PurchaseMapping::with_history(
        erp_workflow::repository::document_registry::history_participant_filter,
    )?))
}

fn selection_mappings(customer: Arc<dyn AccessMapping>, mappings: &mut MappingBindings) -> Result<()> {
    let booklet = [selection::BOOKLET_LIST, selection::ADMIN_IMAGE, selection::BOOKLET_COPY_LINK];
    let proposal =
        [selection::PROPOSAL_LIST, selection::PROPOSAL_DETAIL, internal::SALES_SELECTION_ORDER_BASIS];
    for (resource, permissions) in
        [("sales_selection_booklet", booklet.as_slice()), ("sales_selection_proposal", proposal.as_slice())]
    {
        let mapping: Arc<dyn AccessMapping> =
            Arc::new(SelectionMapping::with_customer(resource, customer.clone())?);
        mappings.extend(permissions.iter().cloned().map(|permission| (permission, mapping.clone())));
    }
    Ok(())
}

fn inventory_mappings(warehouse: Arc<dyn AccessMapping>, mappings: &mut MappingBindings) -> Result<()> {
    for (action, permissions) in [
        (InventoryAction::BalanceList, vec![inventory::STOCK_BALANCE_LIST, inventory::STOCK_BALANCE_DETAIL]),
        (InventoryAction::MovementList, vec![inventory::STOCK_MOVEMENT_LIST]),
        (InventoryAction::ReservationList, vec![inventory::STOCK_RESERVATION_LIST]),
        (
            InventoryAction::AdjustmentList,
            vec![inventory::STOCK_ADJUSTMENT_LIST, inventory::STOCK_ADJUSTMENT_DETAIL],
        ),
    ] {
        let mapping = InventoryMapping::shared(action, warehouse.clone())?;
        mappings.extend(permissions.into_iter().map(|permission| (permission, mapping.clone())));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use application_core::AuditActor;
    use erp_core::AccountKind;
    use erp_core::common::time::Instant;
    use erp_identity::entity::authorization::{AccessContext, AccessFact};
    use erp_identity::ports::QueryFragment;
    use erp_workflow::DocumentRegistryExt;
    use mongodb::bson::doc;

    use super::*;

    fn context() -> AccessContext {
        AccessContext {
            actor: AuditActor::new("buyer".into(), "buyer".into(), AccountKind::Admin),
            permission: purchase_order::LIST,
            resource: "purchase_order".into(),
            model: None,
            as_of: Instant::from_unix_secs(1),
        }
    }

    #[test]
    fn purchase_history_is_static_and_correlates_the_actual_document_and_actor() {
        let mapping = purchase_mapping().unwrap();

        let QueryFragment::Exists { collection, bindings, pipeline } =
            mapping.predicate(&AccessFact::HistoryParticipant, &context()).unwrap()
        else {
            panic!("采购历史参与须为实际文档关联")
        };
        assert_eq!(collection, Database::DOCUMENT_PARTICIPANTS);
        assert_eq!(bindings, doc! { "document": "$id" });
        assert_eq!(
            pipeline[0].get_document("$match").unwrap().get_str("participant_user_id").unwrap(),
            "buyer"
        );
    }
}
