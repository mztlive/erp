use async_trait::async_trait;
use erp_finance::repository::authorization::FundsMapping;
use erp_identity::entity::authorization::{AccessContext, QueryOutput, RelatedObjects, RelationKey};
use erp_inventory::InventoryAction;
use erp_inventory::repository::inventory::authorization::InventoryMapping;
use erp_procurement::authorization::PurchaseMapping;
use erp_sales::repository::sales_order::authorization::SalesMapping;
use erp_warehouse::authorization::WarehouseMapping;
use erp_workflow::authorization::approval_instances;
use erp_workflow::ports::ApprovalSubjectFactsPort;
use mongodb::Client;
use persistence_core::Executor;

use super::{AccessMapping, ApprovalManagementMapping, Arc, BTreeMap, Result};

struct UnusedSubjects;
#[async_trait]
impl ApprovalSubjectFactsPort for UnusedSubjects {
    async fn load(
        &self,
        _: &AccessContext,
        _: &str,
        _: &str,
        _: &mut dyn Executor,
    ) -> Result<RelatedObjects> {
        panic!("构造静态Mapping不应读取业务事实")
    }
}

#[tokio::test]
async fn real_financial_sources_get_separate_complete_models_without_widening_existing_queries() {
    let client = Client::with_uri_str("mongodb://127.0.0.1:27017").await.unwrap();
    let db = client.database("management_mapping_construction");
    let (_, base) = approval_instances::bindings(db.clone(), Arc::new(UnusedSubjects)).unwrap();

    let mut roots: BTreeMap<String, Arc<dyn AccessMapping>> = BTreeMap::new();
    roots.insert(
        "sales_order".into(),
        Arc::new(
            SalesMapping::new(
                erp_workflow::repository::document_registry::history_participant_filter,
                "sales_order",
                "management_sales",
            )
            .unwrap(),
        ),
    );
    roots.insert("purchase_order".into(), Arc::new(PurchaseMapping::new("purchase_order").unwrap()));
    roots.insert(
        "stock_adjustment".into(),
        InventoryMapping::shared(
            InventoryAction::AdjustmentList,
            WarehouseMapping::shared("warehouse").unwrap(),
        )
        .unwrap(),
    );
    for resource in [
        "customer_receipt",
        "supplier_payment",
        "receivable_account",
        "payable_account",
        "purchase_payment_request",
        "sales_invoice_request",
    ] {
        roots.insert(
            resource.into(),
            Arc::new(
                FundsMapping::new(
                    resource,
                    roots["sales_order"].clone(),
                    roots["purchase_order"].clone(),
                    erp_supply::authorization::mapping("supplier_settlement_statement").unwrap(),
                    erp_workflow::repository::work_item::payment_request_assignee,
                )
                .unwrap(),
            ),
        );
    }

    let management = ApprovalManagementMapping::new(base, &roots, &super::source_fields()).unwrap();
    let relations = management.relations();
    assert_eq!(relations.len(), 17);
    for (kind, resource) in
        [("customer_receipt", "customer_receipt"), ("payment_reversal", "supplier_payment")]
    {
        let source = &relations[&RelationKey::parse(format!("management_{kind}_{resource}")).unwrap()];
        let original = &roots[resource];
        assert!(matches!(original.model().output, QueryOutput::Existence { .. }));
        assert_eq!(source.model().output, QueryOutput::Object);
        assert_ne!(source.model().key, original.model().key);
        assert_eq!(source.model().key.as_str(), format!("approval_complete_{resource}"));
        assert_eq!(source.model().collection, original.model().collection);
        for (key, nested) in source.relations() {
            assert_eq!(nested.model().output, QueryOutput::Object);
            assert!(Arc::ptr_eq(&nested, &original.relations()[&key]));
        }
    }

    let direct = &relations[&RelationKey::parse("management_customer_receipt_customer_receipt").unwrap()];
    let refund = &relations[&RelationKey::parse("management_customer_refund_customer_receipt").unwrap()];
    assert!(Arc::ptr_eq(direct, refund));
}
