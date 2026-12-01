//! 阶段 3 真实 MongoDB 副本集事务集成测试（T12-T15）：
//! 验证无实物退回采购追偿与 `waive-supplier-recovery`、自有库存直通财务/结案、
//! 兜底/跨组审批人 `DocumentApproval` 只读授权与简报快照、以及执行态 `procurement-return` 退回与站内通知。

use std::collections::HashSet;
use std::sync::Arc;

use application_core::AuditActor;
use config::{Config, SafeConfig};
use erp_catalog::CatalogExt;
use erp_catalog::entity::catalog::{EnableStatus as CatalogEnableStatus, ListingStatus, Product, ProductKind, Sku};
use erp_catalog::entity::product::ProductData;
use erp_catalog::entity::sku::SkuData;
use erp_core::AccountKind;
use erp_core::assignment::AssignmentStrategy;
use erp_core::common::time::Instant;
use erp_core::ids::{
    CustomerAccountId, DeliveryId, DeliveryLineId, PartyId, PartyRevisionId, PayableAccountId,
    ProcurementConfirmationLineId, ProductId, PurchaseLineSalesAllocationId, PurchaseOrderId,
    PurchaseOrderRevisionId, PurchaseOrderRevisionLineId, PurchaseReturnOrderId, ReceivableAccountId,
    SalesOrderGoodsServiceLineRevisionId, SalesOrderId, SalesOrderLineId, SalesOrderRevisionId,
    SalesOrderRevisionLineId, SalesReturnCaseId, SalesReturnLineId, SkuId, SkuRevisionId, StockReservationId,
    SupplierAccountId, SupplierCommercialProfileRevisionId, UnitOfMeasureId, WarehouseId, WorkItemId,
};
use erp_core::money::{Amount, Quantity, Rate, UnitPrice};
use erp_customer::CustomerExt;
use erp_customer::entity::customer::{CustomerAccount, CustomerAccountData, CustomerAccountStatus};
use erp_finance::entity::payable::{PayableAccount, PayableAccountData, PayableSourceType};
use erp_finance::entity::receivable::{AccountReviewStatus, ReceivableAccount, ReceivableAccountData};
use erp_finance::repository::{PayableExt, ReceivableExt};
use erp_fulfillment::entity::fulfillment::{Delivery, DeliveryData, DeliveryLine, DeliveryLineData, DeliveryType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::{AccessControlExt, Role, RoleData, RoleId};
use erp_inventory::entity::inventory::{
    ReservationStatus, StockReservation, StockReservationData, StockReservationSourceType,
};
use erp_inventory::repository::InventoryExt;
use erp_party::PartyExt;
use erp_party::entity::party::{Party, PartyData, PartyKind, PartyRevision, PartyRevisionData, PartyStatus};
use erp_permissions::{approval_instance, fulfillment, internal, purchase_order, returns, sales_order, work_item};
use erp_procurement::PurchaseDataScope;
use erp_procurement::entity::facts::PaymentTermFact;
use erp_procurement::entity::purchase_order::{
    FulfillmentResponsibility, PaymentSubjectSnapshot, PaymentTermSnapshot, PurchaseLineSalesAllocation,
    PurchaseLineSalesAllocationData, PurchaseLineType, PurchaseOrder, PurchaseOrderData, PurchaseOrderRevision,
    PurchaseOrderRevisionData, PurchaseOrderRevisionLine, PurchaseOrderRevisionLineData, PurchaseOrderStatus,
    PurchaseType, SupplierSnapshot,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_read_models::fulfillment_center::FulfillmentReadService;
use erp_read_models::returns_center::ReturnsReadService;
use erp_returns::dto::{
    BatchCreateSalesReturnCasesRequest, CreatePurchaseReturnLineRequest, CreatePurchaseReturnOrderRequest,
    CreateSalesReturnGroupRequest, CreateSalesReturnLineRequest, ProcurementReturnSalesReturnCaseRequest,
    SalesReturnCaseListParams, SubmitPurchaseReturnOrderRequest, SubmitSalesReturnCaseRequest,
    WaiveSupplierRecoveryRequest,
};
use erp_returns::entity::returns::{
    CaseType, PurchaseReturnOrder, PurchaseReturnOrderData, ResolutionMode, ReturnMode, ReturnRoute,
    SalesReturnCaseStatus, SalesReturnLine, SalesReturnLineData,
};
use erp_returns::repository::ReturnsExt;
use erp_reverse_flow::Error as ReverseFlowError;
use erp_reverse_flow::reverse_flow::ReturnsProcess;
use erp_sales::entity::sales_order::{
    BusinessType, CommercialStatus, HeaderSnapshotData, LineType, OriginSystem, ReviewStatus, RevisionSource,
    SalesOrder, SalesOrderData, SalesOrderGoodsServiceLineRevision, SalesOrderGoodsServiceLineRevisionData,
    SalesOrderRevision, SalesOrderRevisionData, SalesOrderRevisionLine, SalesOrderRevisionLineData, SalesPricingMode,
};
use erp_sales::repository::SalesOrderExt;
use erp_supplier::entity::supplier::{SupplierAccount, SupplierAccountData, SupplierAccountStatus};
use erp_supplier::repository::SupplierExt;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::entity::work_item::{
    AssignmentSource, EnableStatus, FinanceResponsibilityOperation, FinanceResponsibilityRule,
    FinanceResponsibilityRuleData, FinanceResponsibilityScope, WorkItem, WorkItemData, WorkItemPriority,
    WorkItemStatus, WorkItemType,
};
use erp_workflow::repository::WorkItemExt;
use erp_workflow::repository::prelude::*;
use erp_workflow::service::approval::assignee_source::{AssigneeSource, MissingAssigneePolicy};
use erp_workflow::service::approval::definition_dto::{
    CreateDefinitionDraftRequest, DefinitionNodeRequest, DraftSource, PublishDefinitionRequest,
    ReplaceDefinitionNodesRequest,
};
use erp_workflow::{ApprovalDefinitionService, ApprovalRuntimeService};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::NoTransaction;
use storage::{S3Storage, S3StorageConfig};
use test_support::{TestDb, require_mongo};

use crate::wiring::Application;
use crate::wiring::notification::notify_sales_return_procurement_return;
use crate::wiring::workflow::WorkflowAuth;

const SELLER: &str = "seller";
const SALES_OWNER: &str = "sales-owner";
const BUYER_A: &str = "buyer-a";
const BUYER_B: &str = "buyer-b";
const REVIEWER: &str = "reviewer";
const FALLBACK_APPROVER: &str = "fallback-approver";
const SALES_VIEWER: &str = "sales-viewer";

struct Stage3Harness {
    db: Database,
    app: Application,
    returns_process: ReturnsProcess,
    returns_read: ReturnsReadService,
    fulfillment_read: FulfillmentReadService,
    approval_runtime: Arc<ApprovalRuntimeService<WorkflowAuth>>,
    seller: AuditActor,
    buyer_a: AuditActor,
    reviewer: AuditActor,
    fallback_approver: AuditActor,
    sales_viewer: AuditActor,
}

fn admin_actor(id: &str, name: &str) -> AuditActor {
    AuditActor::new(id.to_owned(), id.to_owned(), AccountKind::Admin)
        .with_actor_name_snapshot(Some(name.to_owned()))
        .expect("测试操作人名称有效")
}

fn test_config() -> Config {
    Config::from_toml_str(
        r#"
[xxl_job]
admin_url = "http://admin.invalid/xxl-job-admin"
executor_url = "http://worker.invalid:10002"
app_name = "erp-test"
access_token = "test-token-123456"

[app]
port = 10001
secret = "test-secret-that-is-at-least-32-bytes"

[database]
uri = "mongodb://localhost:27017"
db_name = "test"

[s3]
bucket = "erp-assets"
region = "cn-south-1"
endpoint = "https://s3.example.com"
access_key_id = "test-access-key"
secret_access_key = "test-secret-key"
key_prefix = "erp/uploads"
public_base_url = "https://cdn.example.com"
"#,
    )
    .unwrap()
}

fn test_storage() -> S3Storage {
    S3Storage::new(S3StorageConfig::new(
        "test",
        "cn-south-1",
        "test-key",
        "test-secret",
        "https://cdn.example.com",
    ))
    .unwrap()
}

fn casbin_doc(kind: &str, values: &[&str]) -> Document {
    let id = format!("{kind}\u{1f}{kind}\u{1f}{}", values.join("\u{1f}"));
    let bson_values: Vec<String> = values.iter().map(|v| (*v).to_owned()).collect();
    doc! { "_id": id, "sec": kind, "ptype": kind, "values": bson_values }
}

async fn insert_account(db: &Database, id: &str, name: &str, now: Instant) {
    db.collection::<Document>("accounts")
        .insert_one(doc! {
            "_id": id,
            "id": id,
            "version": 1_i64,
            "created_at": now.unix_secs(),
            "updated_at": now.unix_secs(),
            "deleted_at": 0_i64,
            "account": id,
            "password": "fixture-not-a-real-hash",
            "name": name,
            "kind": "admin",
            "status": "active",
        })
        .await
        .unwrap();
}

async fn seed_roles_and_accounts(db: &Database, now: Instant) {
    let rbac = crate::wiring::identity::shared_rbac_service(db.clone());
    erp_identity::ensure_root_role(&rbac).await.unwrap();
    for (id, name) in [
        (SELLER, "销售建单人"),
        (SALES_OWNER, "销售单负责人"),
        (BUYER_A, "采购甲"),
        (BUYER_B, "采购乙"),
        (REVIEWER, "售后复核人"),
        (FALLBACK_APPROVER, "跨组兜底审批人"),
        (SALES_VIEWER, "只读销售"),
    ] {
        insert_account(db, id, name, now).await;
    }

    for (role_id, role_name) in [
        ("role-buyer", "采购角色"),
        ("role-reviewer", "复核角色"),
        ("role-fallback", "兜底审批角色"),
        ("role-sales-viewer", "只读销售角色"),
    ] {
        let role = Role::new(RoleId::parse(role_id).unwrap(), RoleData::new(role_name).with_system(false))
            .unwrap();
        db.roles().create(&role, &mut NoTransaction).await.unwrap();
    }

    let buyer_perms = [
        approval_instance::INSTANCE_LIST,
        approval_instance::SUBMIT_DECISION,
        internal::APPROVAL_INSTANCE_READ,
        purchase_order::LIST,
        purchase_order::DETAIL,
        purchase_order::SAVE_DRAFT,
        returns::SALES_RETURN_SALES_RETURN_CASE_LIST,
        returns::SALES_RETURN_SALES_RETURN_CASE_DETAIL,
        returns::SALES_RETURN_SALES_RETURN_CASE_WAIVE_SUPPLIER_RECOVERY,
        returns::SALES_RETURN_SALES_RETURN_CASE_PROCUREMENT_RETURN,
        returns::SALES_RETURN_SALES_RETURN_CASE_RESHIP,
        returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_LIST,
        returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_CREATE,
        returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_SUBMIT,
        returns::PURCHASE_RETURN_PURCHASE_RETURN_ORDER_DETAIL,
    ];
    let sales_viewer_perms = [
        returns::SALES_RETURN_SALES_RETURN_CASE_LIST,
        returns::SALES_RETURN_SALES_RETURN_CASE_DETAIL,
        sales_order::LIST,
        sales_order::DETAIL,
        fulfillment::CUSTOMER_ACCEPTANCE_CUSTOMER_ACCEPTANCE_LIST,
        fulfillment::CUSTOMER_ACCEPTANCE_CUSTOMER_ACCEPTANCE_DETAIL,
        fulfillment::CUSTOMER_ACCEPTANCE_CUSTOMER_ACCEPTANCE_CREATE,
        fulfillment::CUSTOMER_ACCEPTANCE_CUSTOMER_ACCEPTANCE_POST,
        work_item::LIST,
        work_item::DETAIL,
    ];
    let mut rules = vec![
        casbin_doc("g", &["user:admin:seller", "role:role-root"]),
        casbin_doc("g", &["user:admin:sales-owner", "role:role-root"]),
        casbin_doc("g", &["user:admin:buyer-a", "role:role-buyer"]),
        casbin_doc("g", &["user:admin:buyer-b", "role:role-buyer"]),
        casbin_doc("g", &["user:admin:reviewer", "role:role-reviewer"]),
        casbin_doc("g", &["user:admin:fallback-approver", "role:role-fallback"]),
        casbin_doc("g", &["user:admin:sales-viewer", "role:role-sales-viewer"]),
        casbin_doc("p", &["role:role-reviewer", approval_instance::INSTANCE_LIST.resource(), approval_instance::INSTANCE_LIST.action()]),
        casbin_doc("p", &["role:role-reviewer", approval_instance::SUBMIT_DECISION.resource(), approval_instance::SUBMIT_DECISION.action()]),
        casbin_doc("p", &["role:role-fallback", approval_instance::INSTANCE_LIST.resource(), approval_instance::INSTANCE_LIST.action()]),
        casbin_doc("p", &["role:role-fallback", approval_instance::SUBMIT_DECISION.resource(), approval_instance::SUBMIT_DECISION.action()]),
        casbin_doc("p", &["role:role-fallback", internal::APPROVAL_INSTANCE_READ.resource(), internal::APPROVAL_INSTANCE_READ.action()]),
        casbin_doc("p", &["role:role-fallback", returns::SALES_RETURN_SALES_RETURN_CASE_LIST.resource(), returns::SALES_RETURN_SALES_RETURN_CASE_LIST.action()]),
        casbin_doc("p", &["role:role-fallback", returns::SALES_RETURN_SALES_RETURN_CASE_DETAIL.resource(), returns::SALES_RETURN_SALES_RETURN_CASE_DETAIL.action()]),
    ];
    for perm in sales_viewer_perms {
        rules.push(casbin_doc("p", &["role:role-sales-viewer", perm.resource(), perm.action()]));
    }
    for perm in buyer_perms {
        rules.push(casbin_doc("p", &["role:role-buyer", perm.resource(), perm.action()]));
    }
    db.collection::<Document>("casbin_rules").insert_many(rules).await.unwrap();
}

async fn seed_finance_rules(db: &Database) {
    for (id, op) in [
        ("rule-pay-default", FinanceResponsibilityOperation::SupplierPayment),
        ("rule-inv-default", FinanceResponsibilityOperation::SalesInvoice),
    ] {
        let rule = FinanceResponsibilityRule::new(
            id,
            FinanceResponsibilityRuleData {
                operation: op,
                scope: FinanceResponsibilityScope::Default,
                counterparty_id: None,
                owner_user_ids: vec![SELLER.to_owned()],
                strategy: AssignmentStrategy::RoundRobin,
                status: EnableStatus::Active,
            },
            SELLER,
        )
        .unwrap();
        db.finance_responsibility_rules().create(&rule, &mut NoTransaction).await.unwrap();
    }
}

async fn seed_party_and_supplier(db: &Database) {
    let party = Party::new(
        PartyId::new("party-sup-1"),
        PartyData {
            party_no: "P-SUP-1".to_owned(),
            party_kind: PartyKind::Enterprise,
            unified_credit_code: None,
            status: PartyStatus::Active,
        },
        SELLER,
    )
    .unwrap();
    let mut party_with_rev = party;
    let rev = PartyRevision::new(
        PartyRevisionId::new("party-sup-1-rev-1"),
        PartyRevisionData {
            party_id: PartyId::new("party-sup-1"),
            revision_no: 1,
            legal_name: "华东供应商有限公司".to_owned(),
            short_name: Some("华东供应".to_owned()),
            change_reason: "初始化".to_owned(),
        },
    )
    .unwrap();
    party_with_rev.stable.current_revision_id = Some(rev.base.id.clone());
    db.parties().create(&party_with_rev, &mut NoTransaction).await.unwrap();
    db.party_revisions().create(&rev, &mut NoTransaction).await.unwrap();

    let supplier = SupplierAccount::new(
        SupplierAccountId::new("sup-1"),
        SupplierAccountData {
            party_id: PartyId::new("party-sup-1"),
            supplier_no: "SUP-001".to_owned(),
            default_payment_term_id: Some("NET30".to_owned()),
            current_commercial_profile_revision_id: None,
            maintainer_user_id: BUYER_A.to_owned(),
            business_org_unit_id: "org-purchase".to_owned(),
            status: SupplierAccountStatus::Active,
        },
        SELLER,
    )
    .unwrap();
    db.supplier_accounts().create(&supplier, &mut NoTransaction).await.unwrap();

    let customer = CustomerAccount::new(
        CustomerAccountId::new("cust-1"),
        CustomerAccountData {
            party_id: PartyId::new("party-1"),
            customer_no: "CUST-001".to_owned(),
            default_payment_term_id: Some("NET30".to_owned()),
            status: CustomerAccountStatus::Active,
        },
        SELLER,
    )
    .unwrap();
    db.customer_accounts().create(&customer, &mut NoTransaction).await.unwrap();

    let product = Product::new(
        ProductId::new("prod-1"),
        ProductData {
            product_no: "P-STAGE3-1".to_owned(),
            product_kind: ProductKind::Physical,
            status: CatalogEnableStatus::Active,
            maintainer_user_id: BUYER_A.to_owned(),
            business_org_unit_id: "org-purchase".to_owned(),
        },
        SELLER,
    )
    .unwrap();
    db.products().create(&product, &mut NoTransaction).await.unwrap();

    for idx in 1..=2_u32 {
        let sku = Sku::new(
            SkuId::new(format!("sku-{idx}")),
            SkuData {
                sku_no: format!("SKU-STAGE3-{idx}"),
                product_id: ProductId::new("prod-1"),
                base_unit_id: UnitOfMeasureId::new("uom-ea"),
                specification_signature: format!("spec={idx}"),
                status: CatalogEnableStatus::Active,
                listing_status: ListingStatus::Listed,
            },
            SELLER,
        )
        .unwrap();
        db.skus().create(&sku, &mut NoTransaction).await.unwrap();
    }
}

async fn publish_definitions(
    db: &Database,
    seller: &AuditActor,
    missing_policy: MissingAssigneePolicy,
    fallback_user: Option<&str>,
) {
    let rbac = crate::wiring::identity::shared_rbac_service(db.clone());
    let authorization = crate::wiring::authorization::build(db.clone(), rbac.clone()).unwrap();
    let service = ApprovalDefinitionService::with_audit(
        db.clone(),
        rbac,
        authorization,
        crate::wiring::workflow::workflow_audit(db.clone()),
    );

    let sr_draft = service
        .create_definition_draft(
            CreateDefinitionDraftRequest {
                document_type: DocumentType::SalesReturnCase,
                name: "售后阶段3审批".to_owned(),
                draft_source: DraftSource::Empty,
                idempotency_key: "stage3-sr-def-create".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();
    let sr_nodes = service
        .replace_definition_nodes(
            ReplaceDefinitionNodesRequest {
                copy_rules: None,
                definition_id: sr_draft.definition_id.clone(),
                expected_definition_lock_version: sr_draft.definition_lock_version,
                nodes: vec![
                    DefinitionNodeRequest {
                        node_id: None,
                        node_name: "原采购审批".to_owned(),
                        display_order: 1,
                        assignee_user_id: String::new(),
                        assignee_source: AssigneeSource::DocumentProcurementOwner,
                        additional_assignee_user_ids: Vec::new(),
                        missing_assignee_policy: Some(missing_policy),
                        fallback_assignee_user_id: fallback_user.map(str::to_owned),
                    },
                    DefinitionNodeRequest {
                        node_id: None,
                        node_name: "终审复核".to_owned(),
                        display_order: 2,
                        assignee_user_id: REVIEWER.to_owned(),
                        assignee_source: AssigneeSource::Specified,
                        additional_assignee_user_ids: Vec::new(),
                        missing_assignee_policy: None,
                        fallback_assignee_user_id: None,
                    },
                ],
                idempotency_key: "stage3-sr-def-nodes".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();
    service
        .publish_definition(
            PublishDefinitionRequest {
                definition_id: sr_nodes.definition_id,
                expected_definition_lock_version: sr_nodes.definition_lock_version,
                idempotency_key: "stage3-sr-def-publish".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();

    let pr_draft = service
        .create_definition_draft(
            CreateDefinitionDraftRequest {
                document_type: DocumentType::PurchaseReturnOrder,
                name: "采购退货阶段3审批".to_owned(),
                draft_source: DraftSource::Empty,
                idempotency_key: "stage3-pr-def-create".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();
    let pr_nodes = service
        .replace_definition_nodes(
            ReplaceDefinitionNodesRequest {
                copy_rules: None,
                definition_id: pr_draft.definition_id.clone(),
                expected_definition_lock_version: pr_draft.definition_lock_version,
                nodes: vec![DefinitionNodeRequest {
                    node_id: None,
                    node_name: "采购退货终审".to_owned(),
                    display_order: 1,
                    assignee_user_id: REVIEWER.to_owned(),
                    assignee_source: AssigneeSource::Specified,
                    additional_assignee_user_ids: Vec::new(),
                    missing_assignee_policy: None,
                    fallback_assignee_user_id: None,
                }],
                idempotency_key: "stage3-pr-def-nodes".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();
    service
        .publish_definition(
            PublishDefinitionRequest {
                definition_id: pr_nodes.definition_id,
                expected_definition_lock_version: pr_nodes.definition_lock_version,
                idempotency_key: "stage3-pr-def-publish".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();
}

async fn setup_harness(
    name: &str,
    missing_policy: MissingAssigneePolicy,
    fallback_user: Option<&str>,
) -> (TestDb, Stage3Harness) {
    let fixture = TestDb::new(name).await.expect("测试 MongoDB 副本集可用");
    crate::indexes::ensure_indexes(fixture.db()).await.unwrap();
    let db = fixture.db().clone();
    let now = Instant::now();
    seed_roles_and_accounts(&db, now).await;
    seed_finance_rules(&db).await;
    seed_party_and_supplier(&db).await;

    let seller = admin_actor(SELLER, "销售建单人");
    publish_definitions(&db, &seller, missing_policy, fallback_user).await;

    let app = Application::new(db.clone(), SafeConfig::new(test_config()), test_storage());
    let authorization = app.authorization();
    let ports = crate::wiring::local_reverse_flow_ports(db.clone(), authorization.clone());
    let returns_read = ReturnsReadService::new(db.clone(), authorization.clone())
        .with_purchase_scope(PurchaseDataScope::shared(db.clone(), authorization));
    let harness = Stage3Harness {
        returns_process: ReturnsProcess::new(db.clone(), ports),
        returns_read,
        fulfillment_read: FulfillmentReadService::new(db.clone()),
        approval_runtime: app.approval_runtime_service(),
        db,
        app,
        seller,
        buyer_a: admin_actor(BUYER_A, "采购甲"),
        reviewer: admin_actor(REVIEWER, "售后复核人"),
        fallback_approver: admin_actor(FALLBACK_APPROVER, "跨组兜底审批人"),
        sales_viewer: admin_actor(SALES_VIEWER, "只读销售"),
    };
    (fixture, harness)
}

async fn seed_sales_order_and_accounts(
    db: &Database,
    prefix: &str,
    sales_owner_user_id: &str,
    settled_total: &str,
    now: Instant,
) {
    let so_id = SalesOrderId::new(format!("{prefix}-so"));
    let rev_id = SalesOrderRevisionId::new(format!("{prefix}-so-rev"));
    let mut so = SalesOrder::new(
        so_id.clone(),
        SalesOrderData {
            business_org_unit_id: "org-sales".to_owned(),
            sales_owner_user_id: sales_owner_user_id.to_owned(),
            order_no: format!("SO-{prefix}"),
            business_type: BusinessType::GoodsService,
            origin_system: OriginSystem::Erp,
            source_identity_id: None,
            customer_id: CustomerAccountId::new("cust-1"),
            contract_id: None,
            settlement_party_id: PartyId::new("party-1"),
            source_status_code: None,
        },
        SELLER,
    )
    .unwrap();
    so.commercial_status = CommercialStatus::Effective;
    so.review_status = ReviewStatus::Approved;
    so.stable.status = CommercialStatus::Effective;
    so.stable.current_revision_id = Some(rev_id.to_string());
    so.effective_at = Some(now);
    db.sales_orders().create(&so, &mut NoTransaction).await.unwrap();

    let gross_total: Amount = "2000".parse().unwrap();
    let zero_amount: Amount = "0".parse().unwrap();
    let rev = SalesOrderRevision::new(
        rev_id.clone(),
        SalesOrderRevisionData {
            sales_order_id: so_id.clone(),
            settlement_party_id: PartyId::new("party-1"),
            revision_no: 1,
            revision_source: RevisionSource::ErpApproval,
            previous_revision_id: None,
            content_hash: format!("{prefix}-hash"),
            customer_revision_id: None,
            contract_revision_id: None,
            snapshot: HeaderSnapshotData {
                customer_name: "测试客户".to_owned(),
                contract_no: None,
                settlement_party_name: Some("测试主体".to_owned()),
                payment_term_code: "NET30".to_owned(),
                payment_term_name: "月结30天".to_owned(),
                invoice_type: "VAT".to_owned(),
                tax_point: "0".to_owned(),
            },
            project_name: None,
            business_remark: None,
            voucher_category_sku_id: None,
            voucher_expiry_at: None,
            gross_amount: gross_total,
            net_amount: gross_total,
            tax_amount: zero_amount,
            effective_at: now,
            recorded_at: now,
        },
    )
    .unwrap();
    db.sales_order_revisions().create(&rev, &mut NoTransaction).await.unwrap();

    let line_gross: Amount = "1000".parse().unwrap();
    let zero_rate: Rate = "0".parse().unwrap();
    let qty: Quantity = "10".parse().unwrap();
    let price: UnitPrice = "100".parse().unwrap();
    for idx in 1..=2_u32 {
        let rev_line_id = SalesOrderRevisionLineId::new(format!("{prefix}-sol-rev-{idx}"));
        let rev_line = SalesOrderRevisionLine::new(
            rev_line_id.clone(),
            SalesOrderRevisionLineData {
                sales_order_revision_id: rev_id.clone(),
                sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{idx}")),
                line_no: idx,
                line_type: LineType::GoodsService,
                gross_amount: line_gross,
                net_amount: line_gross,
                tax_amount: zero_amount,
                sales_tax_rate: zero_rate,
                item_name_snapshot: format!("测试商品{idx}"),
                spec_snapshot: None,
                unit_snapshot: Some("EA".to_owned()),
            },
        )
        .unwrap();
        db.sales_order_revision_lines().create(&rev_line, &mut NoTransaction).await.unwrap();

        let gs = SalesOrderGoodsServiceLineRevision::new(
            SalesOrderGoodsServiceLineRevisionId::new(format!("{prefix}-gs-{idx}")),
            SalesOrderGoodsServiceLineRevisionData {
                revision_line_id: rev_line_id,
                sku_id: SkuId::new(format!("sku-{idx}")),
                sku_revision_id: SkuRevisionId::new(format!("sku-rev-{idx}")),
                welfare_scenario: None,
                procurement_supply_price_gross: Some(price),
                procurement_price_basis: None,
                fulfillment_due_at: now,
                quantity: qty,
                base_unit_code: "EA".to_owned(),
                unit_price_gross: price,
                pricing_mode: SalesPricingMode::Manual,
                delivery_allocations: Vec::new(),
            },
        )
        .unwrap();
        db.sales_order_goods_service_line_revisions().create(&gs, &mut NoTransaction).await.unwrap();
    }

    let invoiced: Amount = settled_total.parse().unwrap();
    let rec = ReceivableAccount::new(
        ReceivableAccountId::new(format!("{prefix}-rec")),
        ReceivableAccountData {
            sales_order_id: so_id,
            account_seq: 1,
            customer_id: CustomerAccountId::new("cust-1"),
            counterparty_party_id: PartyId::new("party-1"),
            source_sales_order_revision_id: rev_id,
            review_status: AccountReviewStatus::NotApplicable,
            reviewed_by: None,
            reviewed_at: None,
            review_evidence_reference: None,
            gross_total,
            settled_total: zero_amount,
            invoiceable_total: gross_total,
            invoiced_total: invoiced,
        },
        SELLER,
    )
    .unwrap();
    db.receivable_accounts().create(&rec, &mut NoTransaction).await.unwrap();
}

async fn seed_po_with_delivery(
    db: &Database,
    prefix: &str,
    suffix: &str,
    line_idx: u32,
    owner: &str,
    now: Instant,
) {
    let so_id = SalesOrderId::new(format!("{prefix}-so"));
    let so_rev_id = SalesOrderRevisionId::new(format!("{prefix}-so-rev"));
    let po_id = PurchaseOrderId::new(format!("{prefix}-po-{suffix}"));
    let po_rev_id = PurchaseOrderRevisionId::new(format!("{prefix}-po-rev-{suffix}"));
    let resolve_term = |_code: &str| Ok(PaymentTermFact::new("NET30").with_days_after_delivery(30));

    let mut po = PurchaseOrder::new(
        po_id.clone(),
        PurchaseOrderData {
            business_org_unit_id: "org-purchase".to_owned(),
            purchase_no: format!("PO-{prefix}-{suffix}"),
            sales_order_id: so_id.clone(),
            sales_order_revision_id: so_rev_id.clone(),
            creation_basis_id: format!("basis:{prefix}:{suffix}"),
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            payment_term_code: "NET30".to_owned(),
            fulfillment_responsibility: FulfillmentResponsibility::SupplierDirect,
            owner_user_id: owner.to_owned(),
            target_warehouse_id: None,
        },
        SELLER,
        resolve_term,
    )
    .unwrap();
    po.owner_user_id = Some(owner.to_owned());
    po.stable.status = PurchaseOrderStatus::Effective;
    po.stable.current_revision_id = Some(po_rev_id.to_string());
    db.purchase_orders().create(&po, &mut NoTransaction).await.unwrap();

    let amount: Amount = "800".parse().unwrap();
    let po_rev = PurchaseOrderRevision::new(
        po_rev_id.clone(),
        PurchaseOrderRevisionData {
            purchase_order_id: po_id.clone(),
            revision_no: 1,
            supplier_revision_id: SupplierCommercialProfileRevisionId::new("sup-rev-1"),
            supplier_snapshot: SupplierSnapshot::new("华东供应商有限公司".to_owned()).unwrap(),
            payment_subject: PaymentSubjectSnapshot::new(
                PartyId::new("party-1"),
                "测试主体".to_owned(),
                so_id.clone(),
                so_rev_id,
            )
            .unwrap(),
            payment_term_snapshot: PaymentTermSnapshot::new("NET30".to_owned(), false, None, None, resolve_term)
                .unwrap(),
            gross_amount: amount,
            net_amount: amount,
            tax_amount: "0".parse().unwrap(),
            effective_at: now,
        },
    )
    .unwrap();
    db.purchase_order_revisions().create(&po_rev, &mut NoTransaction).await.unwrap();

    let po_rev_line_id = PurchaseOrderRevisionLineId::new(format!("{prefix}-po-line-{suffix}"));
    let po_line = PurchaseOrderRevisionLine::new(
        po_rev_line_id.clone(),
        PurchaseOrderRevisionLineData {
            purchase_order_revision_id: po_rev_id,
            line_no: 1,
            line_type: PurchaseLineType::ItemService,
            procurement_confirmation_line_id: Some(ProcurementConfirmationLineId::new(format!(
                "{prefix}-pcl-{suffix}"
            ))),
            sku_id: Some(SkuId::new(format!("sku-{line_idx}"))),
            sku_revision_id: Some(SkuRevisionId::new(format!("sku-rev-{line_idx}"))),
            supplier_offering_source: None,
            delivery_allocations: Vec::new(),
            product_name_snapshot: Some(format!("测试商品{line_idx}")),
            specification_snapshot: None,
            quantity: Some("10".parse().unwrap()),
            base_unit_code: Some("EA".to_owned()),
            unit_cost_gross: Some("80".parse().unwrap()),
            gross_amount: amount,
            net_amount: amount,
            tax_amount: "0".parse().unwrap(),
            input_tax_rate: Some("0".parse().unwrap()),
            expected_delivery_date: None,
            sales_order_line_id: Some(SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}"))),
            sales_order_revision_line_id: Some(SalesOrderRevisionLineId::new(format!("{prefix}-sol-rev-{line_idx}"))),
            allocated_quantity: Some("10".parse().unwrap()),
            expense: None,
        },
    )
    .unwrap();
    db.purchase_order_revision_lines().create(&po_line, &mut NoTransaction).await.unwrap();

    let alloc_id = PurchaseLineSalesAllocationId::new(format!("{prefix}-alloc-{suffix}"));
    let alloc = PurchaseLineSalesAllocation::new(
        alloc_id.clone(),
        PurchaseLineSalesAllocationData {
            purchase_order_revision_line_id: po_rev_line_id,
            sales_order_revision_line_id: SalesOrderRevisionLineId::new(format!("{prefix}-sol-rev-{line_idx}")),
            allocated_quantity: "10".parse().unwrap(),
            allocated_cost_gross: amount,
            allocated_cost_net: amount,
        },
    )
    .unwrap();
    db.purchase_line_sales_allocations().create(&alloc, &mut NoTransaction).await.unwrap();

    let payable = PayableAccount::new(
        PayableAccountId::new(format!("{prefix}-pay-{suffix}")),
        PayableAccountData {
            source_document_id: po_id.to_string(),
            supplier_id: SupplierAccountId::new("sup-1"),
            source_type: PayableSourceType::PurchaseOrder,
            gross_total: amount,
            settled_total: "0".parse().unwrap(),
            invoiceable_total: amount,
            invoiced_total: "0".parse().unwrap(),
        },
        SELLER,
    )
    .unwrap();
    db.payable_accounts().create(&payable, &mut NoTransaction).await.unwrap();

    let dlv_id = DeliveryId::new(format!("{prefix}-dlv-{suffix}"));
    let mut dlv = Delivery::new(
        dlv_id.clone(),
        DeliveryData {
            delivery_no: format!("DLV-{prefix}-{suffix}"),
            delivery_type: DeliveryType::SupplierDirect,
            sales_order_id: so_id,
            purchase_order_id: Some(po_id),
            warehouse_id: None,
            tracking_entries: Vec::new(),
            address_snapshot_encrypted: None,
            address_snapshot_fingerprint: None,
        },
    )
    .unwrap();
    dlv.mark_shipped(now).unwrap();
    db.deliveries().create(&dlv, &mut NoTransaction).await.unwrap();

    let dl = DeliveryLine::new(
        DeliveryLineId::new(format!("{prefix}-dl-{suffix}")),
        DeliveryLineData {
            delivery_id: dlv_id,
            line_no: 1,
            sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
            quantity: "10".parse().unwrap(),
            stock_reservation_id: None,
            purchase_line_sales_allocation_id: Some(alloc_id),
        },
        DeliveryType::SupplierDirect,
    )
    .unwrap();
    db.delivery_lines().create(&dl, &mut NoTransaction).await.unwrap();
}

async fn seed_own_stock_delivery(db: &Database, prefix: &str, suffix: &str, line_idx: u32, now: Instant) {
    let res_id = StockReservationId::new(format!("{prefix}-res-{suffix}"));
    let res = StockReservation::new(
        res_id.clone(),
        StockReservationData {
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new(format!("sku-{line_idx}")),
            sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
            source_type: StockReservationSourceType::ExistingStock,
            purchase_line_sales_allocation_id: None,
            source_receipt_line_id: None,
            source_allocation_id: Some(format!("{prefix}-own-{suffix}")),
            reserved_quantity: "0".parse().unwrap(),
            consumed_quantity: "10".parse().unwrap(),
            released_quantity: "0".parse().unwrap(),
            status: ReservationStatus::Consumed,
        },
    )
    .unwrap();
    db.stock_reservations().create(&res, &mut NoTransaction).await.unwrap();

    let dlv_id = DeliveryId::new(format!("{prefix}-dlv-{suffix}"));
    let mut dlv = Delivery::new(
        dlv_id.clone(),
        DeliveryData {
            delivery_no: format!("DLV-{prefix}-{suffix}"),
            delivery_type: DeliveryType::WarehouseShip,
            sales_order_id: SalesOrderId::new(format!("{prefix}-so")),
            purchase_order_id: None,
            warehouse_id: Some(WarehouseId::new("wh-1")),
            tracking_entries: Vec::new(),
            address_snapshot_encrypted: None,
            address_snapshot_fingerprint: None,
        },
    )
    .unwrap();
    dlv.mark_shipped(now).unwrap();
    db.deliveries().create(&dlv, &mut NoTransaction).await.unwrap();

    let dl = DeliveryLine::new(
        DeliveryLineId::new(format!("{prefix}-dl-{suffix}")),
        DeliveryLineData {
            delivery_id: dlv_id,
            line_no: 1,
            sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
            quantity: "10".parse().unwrap(),
            stock_reservation_id: Some(res_id),
            purchase_line_sales_allocation_id: None,
        },
        DeliveryType::WarehouseShip,
    )
    .unwrap();
    db.delivery_lines().create(&dl, &mut NoTransaction).await.unwrap();
}

async fn seed_standard_scenario_with_owner(
    db: &Database,
    prefix: &str,
    sales_owner_user_id: &str,
    settled_total: &str,
    now: Instant,
) {
    seed_sales_order_and_accounts(db, prefix, sales_owner_user_id, settled_total, now).await;
    seed_po_with_delivery(db, prefix, "a", 1, BUYER_A, now).await;
    seed_own_stock_delivery(db, prefix, "own", 2, now).await;
}

async fn seed_standard_scenario(db: &Database, prefix: &str, settled_total: &str, now: Instant) {
    seed_standard_scenario_with_owner(db, prefix, SALES_OWNER, settled_total, now).await;
}

async fn approve_open_task_for_subject(
    harness: &Stage3Harness,
    object_type: &str,
    subject_id: &str,
    approver: &AuditActor,
    key: &str,
) {
    let tasks = harness
        .db
        .work_items()
        .list_active_by_object(object_type, subject_id, &mut NoTransaction)
        .await
        .unwrap();
    let task = tasks
        .into_iter()
        .find(|t| t.work_item_type == WorkItemType::DocumentApproval && t.owner_user_id.as_deref() == Some(approver.id()))
        .expect("存在当前审批人的开放 DocumentApproval 任务");
    harness
        .approval_runtime
        .submit_decision(approver, &task.base.id, "APPROVE", Some("同意"), task.base.version, key)
        .await
        .unwrap();
}

async fn create_and_approve_sales_return_case(
    harness: &Stage3Harness,
    prefix: &str,
    suffix: &str,
    line_idx: u32,
    po_id: Option<String>,
    resolution_mode: ResolutionMode,
    return_route: ReturnRoute,
    qty: &str,
    key_prefix: &str,
) -> String {
    let batch = harness
        .returns_process
        .create_sales_return_cases_batch(
            BatchCreateSalesReturnCasesRequest {
                sales_order_id: SalesOrderId::new(format!("{prefix}-so")),
                acceptance_id: None,
                case_type: CaseType::Reject,
                resolution_mode,
                reason: format!("阶段3测试-{key_prefix}"),
                discovered_at: Instant::now(),
                return_route,
                evidence_attachment_ids: Vec::new(),
                submit_for_approval: true,
                idempotency_key: format!("{key_prefix}-create"),
                groups: vec![CreateSalesReturnGroupRequest {
                    source_purchase_order_id: po_id.clone().map(PurchaseOrderId::new),
                    return_no: None,
                    lines: vec![CreateSalesReturnLineRequest {
                        sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
                        source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                        source_fulfillment_line_id: Some(format!("{prefix}-dl-{suffix}")),
                        source_delivery_id: Some(format!("{prefix}-dlv-{suffix}")),
                        requested_quantity: qty.parse().unwrap(),
                        line_credit_amount: None,
                    }],
                    credit_amount: None,
                    amount_adjustment_reason: None,
                }],
            },
            &harness.seller,
        )
        .await
        .unwrap();
    let case_id = batch.cases[0].inner.id.clone();
    if po_id.is_some() {
        approve_open_task_for_subject(
            harness,
            "sales_return_case",
            &case_id,
            &harness.buyer_a,
            &format!("{key_prefix}-app-1"),
        )
        .await;
    }
    approve_open_task_for_subject(
        harness,
        "sales_return_case",
        &case_id,
        &harness.reviewer,
        &format!("{key_prefix}-app-2"),
    )
    .await;
    case_id
}

async fn create_and_approve_no_physical_pr(
    harness: &Stage3Harness,
    prefix: &str,
    case_id: &str,
    key_prefix: &str,
) -> String {
    let order = harness
        .returns_process
        .create_purchase_return_order(
            CreatePurchaseReturnOrderRequest {
                purchase_return_no: None,
                purchase_order_id: PurchaseOrderId::new(format!("{prefix}-po-a")),
                sales_return_case_id: Some(SalesReturnCaseId::new(case_id)),
                sales_return_no: None,
                return_mode: ReturnMode::NoPhysicalReturn,
                lines: vec![CreatePurchaseReturnLineRequest {
                    purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new(format!("{prefix}-po-line-a")),
                    return_quantity: "2".parse().unwrap(),
                    warehouse_id: None,
                    line_debit_amount: None,
                }],
                submit_for_approval: true,
                debit_amount: None,
                amount_adjustment_reason: None,
                supplier_confirmation: Some("供应商确认无实物折让退回".to_owned()),
                idempotency_key: Some(format!("{key_prefix}-pr-create")),
            },
            &harness.buyer_a,
        )
        .await
        .unwrap();
    approve_open_task_for_subject(
        harness,
        "purchase_return_order",
        &order.id,
        &harness.reviewer,
        &format!("{key_prefix}-pr-app"),
    )
    .await;
    order.id
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t12a_no_physical_po_dispatches_arrange_and_converges_via_purchase_return() {
    require_mongo!(async {
        let (fixture, harness) =
            setup_harness("t12a-stage3", MissingAssigneePolicy::AutoSkip, None).await;
        let now = Instant::now();
        seed_standard_scenario_with_owner(&harness.db, "t12o", SALES_VIEWER, "2000", now).await;
        seed_standard_scenario(&harness.db, "t12z", "0", now).await;

        let over_case_id = create_and_approve_sales_return_case(
            &harness,
            "t12o",
            "a",
            1,
            Some("t12o-po-a".to_owned()),
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t12o",
        )
        .await;

        let over_detail = harness
            .returns_read
            .sales_return_case_detail(&over_case_id, &harness.buyer_a)
            .await
            .unwrap();
        assert_eq!(over_detail.inner.status, SalesReturnCaseStatus::PendingProcurement);
        assert!(over_detail.inner.credit_posted_at.is_some());
        assert_eq!(over_detail.disposition.as_ref().map(|d| d.can_waive_supplier_recovery), Some(true));

        let viewer_detail = harness
            .returns_read
            .sales_return_case_detail(&over_case_id, &harness.sales_viewer)
            .await
            .unwrap();
        assert_eq!(viewer_detail.disposition.as_ref().map(|d| d.can_waive_supplier_recovery), Some(false));

        let arrange_tasks = harness
            .db
            .work_items()
            .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", &over_case_id, &mut NoTransaction)
            .await
            .unwrap();
        assert_eq!(arrange_tasks.len(), 1);
        assert_eq!(arrange_tasks[0].owner_user_id.as_deref(), Some(BUYER_A));
        assert!(
            arrange_tasks[0]
                .impact_summary
                .as_deref()
                .is_some_and(|s| s.contains("无实物售后单") && s.contains("请发起采购无实物退回追偿或确认内部承担"))
        );

        let finance_tasks = harness
            .db
            .work_items()
            .list_open_by_link(WorkItemType::SalesReturnRedInvoice, "sales_return_case", &over_case_id, &mut NoTransaction)
            .await
            .unwrap();
        assert_eq!(finance_tasks.len(), 1);

        create_and_approve_no_physical_pr(&harness, "t12o", &over_case_id, "t12o").await;
        let arrange_after = harness
            .db
            .work_items()
            .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", &over_case_id, &mut NoTransaction)
            .await
            .unwrap();
        assert!(arrange_after.is_empty());
        let over_after = harness
            .db
            .sales_return_cases()
            .find_by_id(&over_case_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(over_after.stable.status(), SalesReturnCaseStatus::PendingFinance);

        let zero_case_id = create_and_approve_sales_return_case(
            &harness,
            "t12z",
            "a",
            1,
            Some("t12z-po-a".to_owned()),
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t12z",
        )
        .await;
        create_and_approve_no_physical_pr(&harness, "t12z", &zero_case_id, "t12z").await;
        let zero_after = harness
            .db
            .sales_return_cases()
            .find_by_id(&zero_case_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(zero_after.stable.status(), SalesReturnCaseStatus::Completed);

        fixture.cleanup().await.unwrap();
    });
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t12b_waive_supplier_recovery_converges_replays_and_blocks_purchase_return() {
    require_mongo!(async {
        let (fixture, harness) =
            setup_harness("t12b-stage3", MissingAssigneePolicy::AutoSkip, None).await;
        let now = Instant::now();
        seed_standard_scenario(&harness.db, "t12wo", "2000", now).await;
        seed_standard_scenario(&harness.db, "t12wz", "0", now).await;
        seed_standard_scenario(&harness.db, "t12wa", "0", now).await;

        let over_id = create_and_approve_sales_return_case(
            &harness,
            "t12wo",
            "a",
            1,
            Some("t12wo-po-a".to_owned()),
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t12wo",
        )
        .await;
        let over_case = harness
            .db
            .sales_return_cases()
            .find_by_id(&over_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();

        let stale = harness
            .returns_process
            .waive_supplier_recovery(
                &over_id,
                WaiveSupplierRecoveryRequest {
                    expected_version: over_case.base.version + 99,
                    note: Some("旧版本".to_owned()),
                    idempotency_key: "t12wo-stale".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(stale, Err(ReverseFlowError::ConflictError(_))));

        let waive_req = WaiveSupplierRecoveryRequest {
            expected_version: over_case.base.version,
            note: Some("供应商拒赔，内部承担".to_owned()),
            idempotency_key: "t12wo-waive-1".to_owned(),
        };
        let waived = harness
            .returns_process
            .waive_supplier_recovery(&over_id, waive_req.clone(), &harness.buyer_a)
            .await
            .unwrap();
        assert_eq!(waived.status, SalesReturnCaseStatus::PendingFinance);
        assert!(waived.supplier_recovery_waived_at.is_some());
        assert_eq!(waived.supplier_recovery_waived_by.as_deref(), Some(BUYER_A));
        assert_eq!(waived.supplier_recovery_waived_note.as_deref(), Some("供应商拒赔，内部承担"));

        let replayed = harness
            .returns_process
            .waive_supplier_recovery(&over_id, waive_req.clone(), &harness.buyer_a)
            .await
            .unwrap();
        assert_eq!(replayed, waived);

        let conflict = harness
            .returns_process
            .waive_supplier_recovery(
                &over_id,
                WaiveSupplierRecoveryRequest { note: Some("篡改备注".to_owned()), ..waive_req },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(conflict, Err(ReverseFlowError::ConflictError(_))));

        let zero_id = create_and_approve_sales_return_case(
            &harness,
            "t12wz",
            "a",
            1,
            Some("t12wz-po-a".to_owned()),
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t12wz",
        )
        .await;
        let zero_case = harness
            .db
            .sales_return_cases()
            .find_by_id(&zero_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();
        let zero_waived = harness
            .returns_process
            .waive_supplier_recovery(
                &zero_id,
                WaiveSupplierRecoveryRequest {
                    expected_version: zero_case.base.version,
                    note: None,
                    idempotency_key: "t12wz-waive-1".to_owned(),
                },
                &harness.buyer_a,
            )
            .await
            .unwrap();
        assert_eq!(zero_waived.status, SalesReturnCaseStatus::Completed);
        assert!(
            harness
                .db
                .work_items()
                .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", &zero_id, &mut NoTransaction)
                .await
                .unwrap()
                .is_empty()
        );

        let blocked_pr_create = harness
            .returns_process
            .create_purchase_return_order(
                CreatePurchaseReturnOrderRequest {
                    purchase_return_no: None,
                    purchase_order_id: PurchaseOrderId::new("t12wz-po-a"),
                    sales_return_case_id: Some(SalesReturnCaseId::new(&zero_id)),
                    sales_return_no: None,
                    return_mode: ReturnMode::NoPhysicalReturn,
                    lines: vec![CreatePurchaseReturnLineRequest {
                        purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("t12wz-po-line-a"),
                        return_quantity: "2".parse().unwrap(),
                        warehouse_id: None,
                        line_debit_amount: None,
                    }],
                    submit_for_approval: false,
                    debit_amount: None,
                    amount_adjustment_reason: None,
                    supplier_confirmation: Some("确认".to_owned()),
                    idempotency_key: Some("t12wz-pr-blocked".to_owned()),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(blocked_pr_create, Err(ReverseFlowError::BusinessLogicError(_))));

        // 先创建未提交草稿 PR -> 再测试：1) 存在活跃 PR 时 waive 被拒绝；2) 模拟先 waive 后 submit 草稿 PR 亦被拒绝。
        let active_id = create_and_approve_sales_return_case(
            &harness,
            "t12wa",
            "a",
            1,
            Some("t12wa-po-a".to_owned()),
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t12wa",
        )
        .await;
        let draft_pr = harness
            .returns_process
            .create_purchase_return_order(
                CreatePurchaseReturnOrderRequest {
                    purchase_return_no: None,
                    purchase_order_id: PurchaseOrderId::new("t12wa-po-a"),
                    sales_return_case_id: Some(SalesReturnCaseId::new(&active_id)),
                    sales_return_no: None,
                    return_mode: ReturnMode::NoPhysicalReturn,
                    lines: vec![CreatePurchaseReturnLineRequest {
                        purchase_order_revision_line_id: PurchaseOrderRevisionLineId::new("t12wa-po-line-a"),
                        return_quantity: "2".parse().unwrap(),
                        warehouse_id: None,
                        line_debit_amount: None,
                    }],
                    submit_for_approval: false,
                    debit_amount: None,
                    amount_adjustment_reason: None,
                    supplier_confirmation: Some("确认".to_owned()),
                    idempotency_key: Some("t12wa-pr-draft".to_owned()),
                },
                &harness.buyer_a,
            )
            .await
            .unwrap();
        let active_case = harness
            .db
            .sales_return_cases()
            .find_by_id(&active_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();
        let waive_blocked = harness
            .returns_process
            .waive_supplier_recovery(
                &active_id,
                WaiveSupplierRecoveryRequest {
                    expected_version: active_case.base.version,
                    note: None,
                    idempotency_key: "t12wa-waive-blocked".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(waive_blocked, Err(ReverseFlowError::BusinessLogicError(_))));

        harness
            .db
            .collection::<Document>("sales_return_cases")
            .update_one(
                doc! { "id": &active_id },
                doc! { "$set": { "supplier_recovery_waived_at": now.unix_secs() } },
            )
            .await
            .unwrap();
        let submit_blocked = harness
            .returns_process
            .submit_purchase_return_order(
                &draft_pr.id,
                SubmitPurchaseReturnOrderRequest {
                    resubmission_reason: None,
                    expected_version: draft_pr.version,
                    idempotency_key: "t12wa-pr-sub-blocked".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(submit_blocked, Err(ReverseFlowError::BusinessLogicError(_))));

        fixture.cleanup().await.unwrap();
    });
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t13_no_physical_own_stock_skips_procurement_and_closes_directly() {
    require_mongo!(async {
        let (fixture, harness) =
            setup_harness("t13-stage3", MissingAssigneePolicy::AutoSkip, None).await;
        let now = Instant::now();
        seed_standard_scenario(&harness.db, "t13o", "2000", now).await;
        seed_standard_scenario(&harness.db, "t13z", "0", now).await;

        let over_id = create_and_approve_sales_return_case(
            &harness,
            "t13o",
            "own",
            2,
            None,
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t13o",
        )
        .await;
        let over_detail = harness
            .returns_read
            .sales_return_case_detail(&over_id, &harness.seller)
            .await
            .unwrap();
        assert_eq!(over_detail.inner.status, SalesReturnCaseStatus::PendingFinance);
        assert_eq!(over_detail.disposition.as_ref().map(|d| d.can_waive_supplier_recovery), Some(false));
        assert!(
            harness
                .db
                .work_items()
                .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", &over_id, &mut NoTransaction)
                .await
                .unwrap()
                .is_empty()
        );

        let zero_id = create_and_approve_sales_return_case(
            &harness,
            "t13z",
            "own",
            2,
            None,
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "t13z",
        )
        .await;
        let zero_detail = harness
            .returns_read
            .sales_return_case_detail(&zero_id, &harness.seller)
            .await
            .unwrap();
        assert_eq!(zero_detail.inner.status, SalesReturnCaseStatus::Completed);
        assert_eq!(zero_detail.disposition.as_ref().map(|d| d.can_waive_supplier_recovery), Some(false));
        assert!(
            harness
                .db
                .work_items()
                .list_open_by_link(WorkItemType::PurchaseReturnArrange, "sales_return_case", &zero_id, &mut NoTransaction)
                .await
                .unwrap()
                .is_empty()
        );

        fixture.cleanup().await.unwrap();
    });
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t14_document_approval_grants_isolated_case_read_and_freezes_brief_sections() {
    require_mongo!(async {
        let (fixture, harness) = setup_harness(
            "t14-stage3",
            MissingAssigneePolicy::FallbackUser,
            Some(FALLBACK_APPROVER),
        )
        .await;
        let now = Instant::now();
        seed_standard_scenario(&harness.db, "t14a", "0", now).await;
        seed_standard_scenario(&harness.db, "t14u", "0", now).await;

        let batch = harness
            .returns_process
            .create_sales_return_cases_batch(
                BatchCreateSalesReturnCasesRequest {
                    sales_order_id: SalesOrderId::new("t14a-so"),
                    acceptance_id: None,
                    case_type: CaseType::Reject,
                    resolution_mode: ResolutionMode::ReturnRefund,
                    reason: "阶段3审批简报与权限隔离".to_owned(),
                    discovered_at: now,
                    return_route: ReturnRoute::NoPhysicalReturn,
                    evidence_attachment_ids: Vec::new(),
                    submit_for_approval: true,
                    idempotency_key: "t14a-batch".to_owned(),
                    groups: vec![
                        CreateSalesReturnGroupRequest {
                            source_purchase_order_id: Some(PurchaseOrderId::new("t14a-po-a")),
                            return_no: None,
                            lines: vec![CreateSalesReturnLineRequest {
                                sales_order_line_id: SalesOrderLineId::new("t14a-sol-1"),
                                source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                                source_fulfillment_line_id: Some("t14a-dl-a".to_owned()),
                                source_delivery_id: Some("t14a-dlv-a".to_owned()),
                                requested_quantity: "2".parse().unwrap(),
                                line_credit_amount: None,
                            }],
                            credit_amount: None,
                            amount_adjustment_reason: None,
                        },
                        CreateSalesReturnGroupRequest {
                            source_purchase_order_id: None,
                            return_no: None,
                            lines: vec![CreateSalesReturnLineRequest {
                                sales_order_line_id: SalesOrderLineId::new("t14a-sol-2"),
                                source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                                source_fulfillment_line_id: Some("t14a-dl-own".to_owned()),
                                source_delivery_id: Some("t14a-dlv-own".to_owned()),
                                requested_quantity: "2".parse().unwrap(),
                                line_credit_amount: None,
                            }],
                            credit_amount: None,
                            amount_adjustment_reason: None,
                        },
                    ],
                },
                &harness.seller,
            )
            .await
            .unwrap();
        assert_eq!(batch.cases.len(), 2);
        let po_case = &batch.cases[0];
        let own_case = &batch.cases[1];
        let batch_id = batch.application_batch_id.as_deref().expect("存在同批拆分批号");

        // 清空 links 模拟历史/无链路 DocumentApproval 任务，验证仅凭 business_object_type/id 仍可授权只读。
        let fallback_tasks = harness
            .db
            .work_items()
            .list_active_by_object("sales_return_case", &own_case.inner.id, &mut NoTransaction)
            .await
            .unwrap();
        assert_eq!(fallback_tasks.len(), 1);
        assert_eq!(fallback_tasks[0].work_item_type, WorkItemType::DocumentApproval);
        assert_eq!(fallback_tasks[0].owner_user_id.as_deref(), Some(FALLBACK_APPROVER));
        harness
            .db
            .collection::<Document>("work_items")
            .update_one(
                doc! { "id": &fallback_tasks[0].base.id },
                doc! { "$set": { "links": [] } },
            )
            .await
            .unwrap();

        let unrelated = harness
            .returns_process
            .create_sales_return_cases_batch(
                BatchCreateSalesReturnCasesRequest {
                    sales_order_id: SalesOrderId::new("t14u-so"),
                    acceptance_id: None,
                    case_type: CaseType::Reject,
                    resolution_mode: ResolutionMode::ReturnRefund,
                    reason: "无关销售单售后".to_owned(),
                    discovered_at: now,
                    return_route: ReturnRoute::NoPhysicalReturn,
                    evidence_attachment_ids: Vec::new(),
                    submit_for_approval: false,
                    idempotency_key: "t14u-unrelated".to_owned(),
                    groups: vec![CreateSalesReturnGroupRequest {
                        source_purchase_order_id: None,
                        return_no: None,
                        lines: vec![CreateSalesReturnLineRequest {
                            sales_order_line_id: SalesOrderLineId::new("t14u-sol-2"),
                            source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                            source_fulfillment_line_id: Some("t14u-dl-own".to_owned()),
                            source_delivery_id: Some("t14u-dlv-own".to_owned()),
                            requested_quantity: "1".parse().unwrap(),
                            line_credit_amount: None,
                        }],
                        credit_amount: None,
                        amount_adjustment_reason: None,
                    }],
                },
                &harness.seller,
            )
            .await
            .unwrap();
        let unrelated_id = &unrelated.cases[0].inner.id;

        let own_detail = harness
            .returns_read
            .sales_return_case_detail(&own_case.inner.id, &harness.fallback_approver)
            .await
            .unwrap();
        assert!(!own_detail.inner.can_view_sales_order);

        let fallback_list = harness
            .returns_read
            .sales_return_case_list(&SalesReturnCaseListParams::default(), &harness.fallback_approver)
            .await
            .unwrap();
        let listed_ids: HashSet<&str> = fallback_list.items.iter().map(|i| i.inner.id.as_str()).collect();
        assert!(listed_ids.contains(own_case.inner.id.as_str()));
        assert!(!listed_ids.contains(unrelated_id.as_str()));
        assert!(fallback_list.items.iter().all(|i| !i.inner.can_view_sales_order));

        let denied = harness
            .returns_read
            .sales_return_case_detail(unrelated_id, &harness.fallback_approver)
            .await;
        assert!(denied.is_err());

        let po_inst_id = po_case.approval.instance.as_ref().unwrap().id.as_str();
        let po_materials = harness
            .approval_runtime
            .materials(&harness.buyer_a, po_inst_id)
            .await
            .unwrap();
        let sections = &po_materials.display.source.extra_sections;
        let po_section = sections.iter().find(|s| s.label == "来源采购单").expect("存在来源采购单");
        assert_eq!(po_section.object_id.as_deref(), Some("t14a-po-a"));
        assert_eq!(
            sections.iter().find(|s| s.label == "供应商").map(|s| s.value.as_str()),
            Some("华东供应商有限公司")
        );
        assert_eq!(
            sections.iter().find(|s| s.label == "原采购负责人").map(|s| s.value.as_str()),
            Some("采购甲")
        );
        let batch_section = sections.iter().find(|s| s.label == "同批拆分单").expect("存在同批拆分单");
        assert!(batch_section.value.contains(batch_id));

        let own_inst_id = own_case.approval.instance.as_ref().unwrap().id.as_str();
        let own_materials = harness
            .approval_runtime
            .materials(&harness.fallback_approver, own_inst_id)
            .await
            .unwrap();
        assert!(own_materials.display.source.extra_sections.iter().any(|s| {
            s.label == "同批拆分单" && s.value.contains(batch_id)
        }));

        fixture.cleanup().await.unwrap();
    });
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t15_procurement_return_direct_and_reship_guards_rollback_and_notify() {
    require_mongo!(async {
        let (fixture, harness) =
            setup_harness("t15-stage3", MissingAssigneePolicy::AutoSkip, None).await;
        let now = Instant::now();
        seed_standard_scenario(&harness.db, "t15d", "0", now).await;
        seed_standard_scenario(&harness.db, "t15r", "0", now).await;

        // 1) DirectToSupplier 退回 + 验收额度回滚 + 站内信幂等投递 + 幂等重放
        let direct_id = create_and_approve_sales_return_case(
            &harness,
            "t15d",
            "a",
            1,
            Some("t15d-po-a".to_owned()),
            ResolutionMode::ReturnRefund,
            ReturnRoute::DirectToSupplier,
            "10",
            "t15d",
        )
        .await;

        let before_elig = harness.fulfillment_read.acceptance_eligibility("t15d-so").await.unwrap();
        assert_eq!(before_elig.sales_lines[0].fulfillment_facts[0].eligible_quantity, "0".parse().unwrap());

        let direct_case = harness
            .db
            .sales_return_cases()
            .find_by_id(&direct_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();

        let wrong_owner = harness
            .returns_process
            .procurement_return_sales_return_case(
                &direct_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: direct_case.base.version,
                    reason: "越权退回".to_owned(),
                    idempotency_key: "t15d-wrong-owner".to_owned(),
                },
                &harness.seller,
            )
            .await;
        assert!(matches!(wrong_owner, Err(ReverseFlowError::Forbidden(_))));

        let stale = harness
            .returns_process
            .procurement_return_sales_return_case(
                &direct_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: direct_case.base.version + 9,
                    reason: "旧版本".to_owned(),
                    idempotency_key: "t15d-stale".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(stale, Err(ReverseFlowError::ConflictError(_))));

        let ret_req = ProcurementReturnSalesReturnCaseRequest {
            expected_version: direct_case.base.version,
            reason: "供应商拒绝直退".to_owned(),
            idempotency_key: "t15d-ret-1".to_owned(),
        };
        let returned = harness
            .returns_process
            .procurement_return_sales_return_case(&direct_id, ret_req.clone(), &harness.buyer_a)
            .await
            .unwrap();
        assert_eq!(returned.status, SalesReturnCaseStatus::Rejected);
        assert_eq!(returned.procurement_return_reason.as_deref(), Some("供应商拒绝直退"));

        let replayed = harness
            .returns_process
            .procurement_return_sales_return_case(&direct_id, ret_req, &harness.buyer_a)
            .await
            .unwrap();
        assert_eq!(replayed, returned);

        let open_direct = harness
            .db
            .work_items()
            .list_open_by_link(WorkItemType::PurchaseDirectReturn, "sales_return_case", &direct_id, &mut NoTransaction)
            .await
            .unwrap();
        assert!(open_direct.is_empty());

        let after_elig = harness.fulfillment_read.acceptance_eligibility("t15d-so").await.unwrap();
        assert_eq!(after_elig.sales_lines[0].fulfillment_facts[0].eligible_quantity, "10".parse().unwrap());
        let acceptance_tasks = harness
            .db
            .work_items()
            .list_active_by_object("sales_order", "t15d-so", &mut NoTransaction)
            .await
            .unwrap()
            .into_iter()
            .filter(|w| w.work_item_type == WorkItemType::CustomerAcceptanceRegistration)
            .collect::<Vec<_>>();
        assert_eq!(acceptance_tasks.len(), 1);

        notify_sales_return_procurement_return(&harness.app, &returned, &harness.buyer_a).await;
        notify_sales_return_procurement_return(&harness.app, &returned, &harness.buyer_a).await;
        let mut notif_cursor = harness
            .db
            .collection::<Document>("notifications")
            .find(doc! { "dedup_key": { "$regex": format!("^sales_return_procurement_return:{direct_id}:") } })
            .await
            .unwrap();
        let mut recipients = HashSet::new();
        let mut count = 0usize;
        while notif_cursor.advance().await.unwrap() {
            let doc = notif_cursor.deserialize_current().unwrap();
            count += 1;
            recipients.insert(doc.get_str("recipient_id").unwrap().to_owned());
            assert_eq!(doc.get_str("title").unwrap(), "采购异常退回售后处理单");
            assert_eq!(doc.get_str("href").unwrap(), "/sales/orders/t15d-so?section=returns");
        }
        assert_eq!(count, 2);
        assert_eq!(recipients, HashSet::from([SELLER.to_owned(), SALES_OWNER.to_owned()]));

        // 2) Reship 退回 + 全部硬守卫负例
        let reship_id = create_and_approve_sales_return_case(
            &harness,
            "t15r",
            "a",
            1,
            Some("t15r-po-a".to_owned()),
            ResolutionMode::Reship,
            ReturnRoute::DirectToSupplier,
            "4",
            "t15r",
        )
        .await;
        let reship_case = harness
            .db
            .sales_return_cases()
            .find_by_id(&reship_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();

        // 负例 A: 存在未完结的 SalesReturnWarehouseInspection 并发任务
        let inspect_task = WorkItem::new_with_responsibility_key(
            WorkItemId::new("t15r-inspect-wi"),
            WorkItemData {
                work_item_type: WorkItemType::SalesReturnWarehouseInspection,
                business_object_type: "sales_order".into(),
                business_object_id: "t15r-so".into(),
                subject_version: "1".into(),
                owner_role: "role-warehouse".into(),
                owner_organization_id: "party-1".into(),
                owner_user_id: "wh-1".into(),
                assignment_source: AssignmentSource::SystemRule,
                priority: WorkItemPriority::Normal,
                due_at: None,
                reason_code: None,
                impact_summary: None,
            },
            format!("sales_return_warehouse_inspection:{reship_id}"),
        )
        .unwrap()
        .with_link("sales_order", "t15r-so")
        .unwrap()
        .with_link("sales_return_case", &reship_id)
        .unwrap();
        harness.db.work_items().create(&inspect_task, &mut NoTransaction).await.unwrap();
        let err_inspect = harness
            .returns_process
            .procurement_return_sales_return_case(
                &reship_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: reship_case.base.version,
                    reason: "并发入库".to_owned(),
                    idempotency_key: "t15r-neg-inspect".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(err_inspect, Err(ReverseFlowError::BusinessLogicError(_))));
        harness
            .db
            .collection::<Document>("work_items")
            .update_one(
                doc! { "id": "t15r-inspect-wi" },
                doc! { "$set": { "status": WorkItemStatus::Completed.as_str() } },
            )
            .await
            .unwrap();

        // 负例 B: 已有实收数量
        harness
            .db
            .collection::<Document>("sales_return_lines")
            .update_one(
                doc! { "sales_return_case_id": &reship_id },
                doc! { "$set": { "received_quantity": "1" } },
            )
            .await
            .unwrap();
        let err_received = harness
            .returns_process
            .procurement_return_sales_return_case(
                &reship_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: reship_case.base.version,
                    reason: "已收货".to_owned(),
                    idempotency_key: "t15r-neg-recv".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(err_received, Err(ReverseFlowError::BusinessLogicError(_))));
        harness
            .db
            .collection::<Document>("sales_return_lines")
            .update_one(
                doc! { "sales_return_case_id": &reship_id },
                doc! { "$unset": { "received_quantity": "" } },
            )
            .await
            .unwrap();

        // 负例 C: 已有补发数量
        harness
            .db
            .collection::<Document>("sales_return_lines")
            .update_one(
                doc! { "sales_return_case_id": &reship_id },
                doc! { "$set": { "reshipped_quantity": "1" } },
            )
            .await
            .unwrap();
        let err_reshipped = harness
            .returns_process
            .procurement_return_sales_return_case(
                &reship_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: reship_case.base.version,
                    reason: "已补发".to_owned(),
                    idempotency_key: "t15r-neg-reshipped".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(err_reshipped, Err(ReverseFlowError::BusinessLogicError(_))));
        harness
            .db
            .collection::<Document>("sales_return_lines")
            .update_one(
                doc! { "sales_return_case_id": &reship_id },
                doc! { "$set": { "reshipped_quantity": "0" } },
            )
            .await
            .unwrap();

        // 负例 D: 已过账红字
        harness
            .db
            .collection::<Document>("sales_return_cases")
            .update_one(
                doc! { "id": &reship_id },
                doc! { "$set": { "credit_posted_at": now.unix_secs() } },
            )
            .await
            .unwrap();
        let err_credit = harness
            .returns_process
            .procurement_return_sales_return_case(
                &reship_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: reship_case.base.version,
                    reason: "已过账".to_owned(),
                    idempotency_key: "t15r-neg-credit".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(err_credit, Err(ReverseFlowError::BusinessLogicError(_))));
        harness
            .db
            .collection::<Document>("sales_return_cases")
            .update_one(
                doc! { "id": &reship_id },
                doc! { "$unset": { "credit_posted_at": "" } },
            )
            .await
            .unwrap();

        // 负例 E: 存在未作废且未驳回的关联 PurchaseReturnOrder
        let blocking_pr = PurchaseReturnOrder::new(
            PurchaseReturnOrderId::new("t15r-blocking-pr"),
            PurchaseReturnOrderData {
                purchase_return_no: "PR-T15R-BLOCK".to_owned(),
                purchase_order_id: PurchaseOrderId::new("t15r-po-a"),
                sales_return_case_id: Some(SalesReturnCaseId::new(&reship_id)),
                return_mode: ReturnMode::DirectToSupplier,
            },
            BUYER_A,
        )
        .unwrap();
        harness.db.purchase_return_orders().create(&blocking_pr, &mut NoTransaction).await.unwrap();
        let err_pr = harness
            .returns_process
            .procurement_return_sales_return_case(
                &reship_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: reship_case.base.version,
                    reason: "存在关联PR".to_owned(),
                    idempotency_key: "t15r-neg-pr".to_owned(),
                },
                &harness.buyer_a,
            )
            .await;
        assert!(matches!(err_pr, Err(ReverseFlowError::BusinessLogicError(_))));
        harness
            .db
            .collection::<Document>("purchase_return_orders")
            .update_one(doc! { "id": &blocking_pr.base.id }, doc! { "$set": { "status": "voided" } })
            .await
            .unwrap();

        // 正例: Reship 成功退回
        let reship_returned = harness
            .returns_process
            .procurement_return_sales_return_case(
                &reship_id,
                ProcurementReturnSalesReturnCaseRequest {
                    expected_version: reship_case.base.version,
                    reason: "供应商断货无法补发".to_owned(),
                    idempotency_key: "t15r-ret-ok".to_owned(),
                },
                &harness.buyer_a,
            )
            .await
            .unwrap();
        assert_eq!(reship_returned.status, SalesReturnCaseStatus::Rejected);
        assert_eq!(reship_returned.procurement_return_reason.as_deref(), Some("供应商断货无法补发"));
        assert!(
            harness
                .db
                .work_items()
                .list_open_by_link(WorkItemType::SalesReturnReshipExecution, "sales_return_case", &reship_id, &mut NoTransaction)
                .await
                .unwrap()
                .is_empty()
        );

        fixture.cleanup().await.unwrap();
    });
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn stage5_legacy_no_physical_pending_finance_rejected_resubmit_and_indexes() {
    require_mongo!(async {
        let (fixture, harness) =
            setup_harness("s5-compat", MissingAssigneePolicy::AutoSkip, None).await;
        let now = Instant::now();
        seed_standard_scenario(&harness.db, "s5f", "2000", now).await;
        seed_standard_scenario(&harness.db, "s5r", "0", now).await;

        // 1. 存量 PendingFinance 无实物退回旧单（缺省全部新字段）经财务核销后应直接自动结案，不被追偿条件阻塞
        let legacy_pf_id = create_and_approve_sales_return_case(
            &harness,
            "s5f",
            "own",
            2,
            None,
            ResolutionMode::ReturnRefund,
            ReturnRoute::NoPhysicalReturn,
            "2",
            "s5f",
        )
        .await;
        let legacy_pf = harness
            .db
            .sales_return_cases()
            .find_by_id(&legacy_pf_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(legacy_pf.stable.status(), SalesReturnCaseStatus::PendingFinance);
        assert!(legacy_pf.credit_posted_at.is_some());

        harness
            .db
            .collection::<Document>("sales_return_cases")
            .update_one(
                doc! { "id": &legacy_pf_id },
                doc! {
                    "$unset": {
                        "source_purchase_order_id": "",
                        "application_batch_id": "",
                        "supplier_recovery_waived_at": "",
                        "supplier_recovery_waived_by": "",
                        "supplier_recovery_waived_note": "",
                        "procurement_return_reason": "",
                    }
                },
            )
            .await
            .unwrap();

        let zero_bson = mongodb::bson::serialize_to_bson(&Amount::zero()).unwrap();
        harness
            .db
            .collection::<Document>("receivable_accounts")
            .update_one(
                doc! { "sales_order_id": "s5f-so" },
                doc! {
                    "$set": {
                        "over_settled_total": zero_bson.clone(),
                        "over_invoiced_total": zero_bson,
                    }
                },
            )
            .await
            .unwrap();

        erp_reverse_flow::reverse_flow::sync_sales_return_finance(
            &harness.db,
            &SalesOrderId::new("s5f-so"),
            &harness.seller,
            &mut NoTransaction,
        )
        .await
        .unwrap();

        let completed_pf = harness
            .db
            .sales_return_cases()
            .find_by_id(&legacy_pf_id, &mut NoTransaction)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(completed_pf.stable.status(), SalesReturnCaseStatus::Completed);

        // 2. 在已包含缺字段旧单的集合上调用索引初始化，核对二级索引创建成功
        erp_returns::indexes::ensure(&harness.db).await.unwrap();
        let index_names = harness
            .db
            .collection::<Document>("sales_return_cases")
            .list_index_names()
            .await
            .unwrap();
        assert!(index_names.iter().any(|name| name == "idx_sales_return_cases_source_po"));
        assert!(index_names.iter().any(|name| name == "idx_sales_return_cases_batch_id"));

        // 3. 存量 Rejected 旧单重新送审：单一来源自动回填 source_purchase_order_id，多来源被明确阻断
        let single_draft = harness
            .returns_process
            .create_sales_return_cases_batch(
                BatchCreateSalesReturnCasesRequest {
                    sales_order_id: SalesOrderId::new("s5r-so"),
                    acceptance_id: None,
                    case_type: CaseType::Reject,
                    resolution_mode: ResolutionMode::ReturnRefund,
                    reason: "存量单来源驳回单".to_owned(),
                    discovered_at: Instant::now(),
                    return_route: ReturnRoute::NoPhysicalReturn,
                    evidence_attachment_ids: Vec::new(),
                    submit_for_approval: false,
                    idempotency_key: "s5r-single-create".to_owned(),
                    groups: vec![CreateSalesReturnGroupRequest {
                        source_purchase_order_id: Some(PurchaseOrderId::new("s5r-po-a")),
                        return_no: None,
                        lines: vec![CreateSalesReturnLineRequest {
                            sales_order_line_id: SalesOrderLineId::new("s5r-sol-1"),
                            source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                            source_fulfillment_line_id: Some("s5r-dl-a".to_owned()),
                            source_delivery_id: Some("s5r-dlv-a".to_owned()),
                            requested_quantity: "1".parse().unwrap(),
                            line_credit_amount: None,
                        }],
                        credit_amount: None,
                        amount_adjustment_reason: None,
                    }],
                },
                &harness.seller,
            )
            .await
            .unwrap();
        let single_id = single_draft.cases[0].inner.id.clone();
        let single_ver = single_draft.cases[0].inner.version;

        let mixed_draft = harness
            .returns_process
            .create_sales_return_cases_batch(
                BatchCreateSalesReturnCasesRequest {
                    sales_order_id: SalesOrderId::new("s5r-so"),
                    acceptance_id: None,
                    case_type: CaseType::Reject,
                    resolution_mode: ResolutionMode::ReturnRefund,
                    reason: "存量多来源驳回单".to_owned(),
                    discovered_at: Instant::now(),
                    return_route: ReturnRoute::NoPhysicalReturn,
                    evidence_attachment_ids: Vec::new(),
                    submit_for_approval: false,
                    idempotency_key: "s5r-mixed-create".to_owned(),
                    groups: vec![CreateSalesReturnGroupRequest {
                        source_purchase_order_id: Some(PurchaseOrderId::new("s5r-po-a")),
                        return_no: None,
                        lines: vec![CreateSalesReturnLineRequest {
                            sales_order_line_id: SalesOrderLineId::new("s5r-sol-1"),
                            source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                            source_fulfillment_line_id: Some("s5r-dl-a".to_owned()),
                            source_delivery_id: Some("s5r-dlv-a".to_owned()),
                            requested_quantity: "1".parse().unwrap(),
                            line_credit_amount: None,
                        }],
                        credit_amount: None,
                        amount_adjustment_reason: None,
                    }],
                },
                &harness.seller,
            )
            .await
            .unwrap();
        let mixed_id = mixed_draft.cases[0].inner.id.clone();
        let mixed_ver = mixed_draft.cases[0].inner.version;

        let extra_line = SalesReturnLine::new(
            SalesReturnLineId::new("s5r-extra-own"),
            SalesReturnLineData {
                sales_return_case_id: SalesReturnCaseId::new(&mixed_id),
                sales_order_line_id: SalesOrderLineId::new("s5r-sol-2"),
                source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
                source_fulfillment_line_id: Some("s5r-dl-own".to_owned()),
                source_delivery_id: Some("s5r-dlv-own".to_owned()),
                requested_quantity: "1".parse().unwrap(),
                received_quantity: None,
                quality_result: None,
                restockable_quantity: None,
                warehouse_id: None,
                reshipped_quantity: "0".parse().unwrap(),
            },
        )
        .unwrap();
        harness.db.sales_return_lines().create(&extra_line, &mut NoTransaction).await.unwrap();

        for case_id in [&single_id, &mixed_id] {
            harness
                .db
                .collection::<Document>("sales_return_cases")
                .update_one(
                    doc! { "id": case_id },
                    doc! {
                        "$set": { "status": "rejected" },
                        "$unset": { "source_purchase_order_id": "" },
                    },
                )
                .await
                .unwrap();
        }

        let resubmitted_single = harness
            .returns_process
            .submit_sales_return_case(
                &single_id,
                SubmitSalesReturnCaseRequest {
                    resubmission_reason: Some("存量单来源重提".to_owned()),
                    expected_version: single_ver,
                    idempotency_key: "s5r-single-resubmit".to_owned(),
                },
                &harness.seller,
            )
            .await
            .unwrap();
        assert_eq!(resubmitted_single.inner.status, SalesReturnCaseStatus::InApproval);
        assert_eq!(resubmitted_single.inner.source_purchase_order_id.as_deref(), Some("s5r-po-a"));

        let blocked_mixed = harness
            .returns_process
            .submit_sales_return_case(
                &mixed_id,
                SubmitSalesReturnCaseRequest {
                    resubmission_reason: Some("存量多来源重提".to_owned()),
                    expected_version: mixed_ver,
                    idempotency_key: "s5r-mixed-resubmit".to_owned(),
                },
                &harness.seller,
            )
            .await;
        match blocked_mixed {
            Err(ReverseFlowError::BusinessLogicError(msg)) => {
                assert!(
                    msg.contains("该历史草稿混合了多个原采购单的商品，请作废后重新发起以自动拆单"),
                    "actual: {msg}"
                );
            },
            other => panic!("期望混单驳回旧单被阻断，实际为: {other:?}"),
        }

        fixture.cleanup().await.unwrap();
    });
}
