//! 阶段 2 真实 MongoDB 副本集事务集成测试（T9-T11）：
//! 验证单行采购溯源、多组自动拆单与排序、自有库存跳过原采购审批、整批原子回滚、
//! 幂等重放/并发竞争，以及草稿单来源校验与旧草稿提交期自动回填/拦截。

use std::sync::Arc;

use application_core::AuditActor;
use erp_core::AccountKind;
use erp_core::common::time::Instant;
use erp_core::ids::{
    CustomerAccountId, DeliveryId, DeliveryLineId, PartyId, ProcurementConfirmationLineId,
    PurchaseLineSalesAllocationId, PurchaseOrderId, PurchaseOrderRevisionId, PurchaseOrderRevisionLineId,
    PurchaseReceiptLineId, SalesOrderGoodsServiceLineRevisionId, SalesOrderId, SalesOrderLineId,
    SalesOrderRevisionId, SalesOrderRevisionLineId, SalesReturnCaseId, SalesReturnLineId, SkuId, SkuRevisionId,
    StockReservationId, SupplierAccountId, SupplierCommercialProfileRevisionId, WarehouseId,
};
use erp_core::money::{Amount, Quantity, Rate, UnitPrice};
use erp_fulfillment::entity::fulfillment::{Delivery, DeliveryData, DeliveryLine, DeliveryLineData, DeliveryType};
use erp_fulfillment::repository::FulfillmentExt;
use erp_identity::{AccessControlExt, AuthorizationService, Role, RoleData, RoleId};
use erp_inventory::entity::inventory::{
    ReservationStatus, StockReservation, StockReservationData, StockReservationSourceType,
};
use erp_inventory::repository::InventoryExt;
use erp_permissions::approval_instance::{INSTANCE_LIST, SUBMIT_DECISION};
use erp_procurement::entity::facts::PaymentTermFact;
use erp_procurement::entity::purchase_order::{
    FulfillmentResponsibility, PaymentSubjectSnapshot, PaymentTermSnapshot, PurchaseLineSalesAllocation,
    PurchaseLineSalesAllocationData, PurchaseLineType, PurchaseOrder, PurchaseOrderData, PurchaseOrderRevision,
    PurchaseOrderRevisionData, PurchaseOrderRevisionLine, PurchaseOrderRevisionLineData, PurchaseOrderStatus,
    PurchaseType, SupplierSnapshot,
};
use erp_procurement::repository::PurchaseOrderExt;
use erp_read_models::fulfillment_center::FulfillmentReadService;
use erp_read_models::fulfillment_center::dto::EligibleFulfillmentFactView;
use erp_read_models::returns_center::dto::BatchCreateSalesReturnCasesView;
use erp_returns::dto::{
    BatchCreateSalesReturnCasesRequest, CreateSalesReturnGroupRequest, CreateSalesReturnLineRequest,
    SubmitSalesReturnCaseRequest, UpdateSalesReturnCaseDraftRequest,
};
use erp_returns::entity::returns::{CaseType, ResolutionMode, ReturnRoute, SalesReturnLine, SalesReturnLineData};
use erp_returns::repository::ReturnsExt;
use erp_reverse_flow::Error as ReverseFlowError;
use erp_reverse_flow::reverse_flow::ReturnsProcess;
use erp_sales::entity::sales_order::{
    BusinessType, CommercialStatus, HeaderSnapshotData, LineType, OriginSystem, ReviewStatus, RevisionSource,
    SalesOrder, SalesOrderData, SalesOrderGoodsServiceLineRevision, SalesOrderGoodsServiceLineRevisionData,
    SalesOrderRevision, SalesOrderRevisionData, SalesOrderRevisionLine, SalesOrderRevisionLineData, SalesPricingMode,
};
use erp_sales::repository::SalesOrderExt;
use erp_workflow::ApprovalDefinitionService;
use erp_workflow::entity::document_registry::DocumentType;
use erp_workflow::service::approval::assignee_source::{AssigneeSource, MissingAssigneePolicy};
use erp_workflow::service::approval::definition_dto::{
    CreateDefinitionDraftRequest, DefinitionNodeRequest, DraftSource, PublishDefinitionRequest,
    ReplaceDefinitionNodesRequest,
};
use mongodb::Database;
use mongodb::bson::{Document, doc};
use persistence_core::NoTransaction;
use test_support::{TestDb, require_mongo};

const BUYER_A: &str = "buyer-a";
const BUYER_B: &str = "buyer-b";
const BUYER_NO_PERM: &str = "buyer-no-perm";
const REVIEWER: &str = "reviewer";
const SELLER: &str = "seller";

struct Stage2Harness {
    db: Database,
    returns_process: ReturnsProcess,
    fulfillment_read: FulfillmentReadService,
    seller: AuditActor,
}

fn admin_actor(id: &str, name: &str) -> AuditActor {
    AuditActor::new(id.to_owned(), id.to_owned(), AccountKind::Admin)
        .with_actor_name_snapshot(Some(name.to_owned()))
        .expect("测试操作人名称有效")
}

fn payment_term_fact(code: &str) -> erp_core::Result<PaymentTermFact> {
    Ok(PaymentTermFact::new(code).with_days_after_delivery(30))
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
        .expect("测试账号写入成功");
}

async fn seed_identity_and_permissions(db: &Database, now: Instant) {
    let rbac = crate::wiring::identity::shared_rbac_service(db.clone());
    erp_identity::ensure_root_role(&rbac).await.expect("root 角色就绪");
    for (id, name) in [
        (SELLER, "销售主管"),
        (BUYER_A, "采购甲"),
        (BUYER_B, "采购乙"),
        (BUYER_NO_PERM, "无审批权采购"),
        (REVIEWER, "售后复核人"),
    ] {
        insert_account(db, id, name, now).await;
    }

    let approver_role = Role::new(RoleId::parse("role-approver").unwrap(), RoleData::new("审批角色").with_system(false))
        .unwrap();
    let readonly_role =
        Role::new(RoleId::parse("role-readonly").unwrap(), RoleData::new("只读采购").with_system(false)).unwrap();
    db.roles().create(&approver_role, &mut NoTransaction).await.unwrap();
    db.roles().create(&readonly_role, &mut NoTransaction).await.unwrap();

    let rules = vec![
        casbin_doc("g", &["user:admin:seller", "role:role-root"]),
        casbin_doc("g", &["user:admin:buyer-a", "role:role-approver"]),
        casbin_doc("g", &["user:admin:buyer-b", "role:role-approver"]),
        casbin_doc("g", &["user:admin:reviewer", "role:role-approver"]),
        casbin_doc("g", &["user:admin:buyer-no-perm", "role:role-readonly"]),
        casbin_doc("p", &["role:role-approver", INSTANCE_LIST.resource(), INSTANCE_LIST.action()]),
        casbin_doc("p", &["role:role-approver", SUBMIT_DECISION.resource(), SUBMIT_DECISION.action()]),
        casbin_doc("p", &["role:role-readonly", INSTANCE_LIST.resource(), INSTANCE_LIST.action()]),
    ];
    db.collection::<Document>("casbin_rules").insert_many(rules).await.unwrap();
}

async fn publish_sales_return_definition(
    db: &Database,
    rbac: erp_identity::SharedRbacService,
    authorization: Arc<AuthorizationService>,
    seller: &AuditActor,
) {
    let service = ApprovalDefinitionService::with_audit(
        db.clone(),
        rbac,
        authorization,
        crate::wiring::workflow::workflow_audit(db.clone()),
    );
    let draft = service
        .create_definition_draft(
            CreateDefinitionDraftRequest {
                document_type: DocumentType::SalesReturnCase,
                name: "售后原采购拆单审批".to_owned(),
                draft_source: DraftSource::Empty,
                idempotency_key: "stage2-def-create".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();

    let replaced = service
        .replace_definition_nodes(
            ReplaceDefinitionNodesRequest {
                copy_rules: None,
                definition_id: draft.definition_id.clone(),
                expected_definition_lock_version: draft.definition_lock_version,
                nodes: vec![
                    DefinitionNodeRequest {
                        node_id: None,
                        node_name: "原采购审批".to_owned(),
                        display_order: 1,
                        assignee_user_id: String::new(),
                        assignee_source: AssigneeSource::DocumentProcurementOwner,
                        additional_assignee_user_ids: Vec::new(),
                        missing_assignee_policy: Some(MissingAssigneePolicy::AutoSkip),
                        fallback_assignee_user_id: None,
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
                idempotency_key: "stage2-def-nodes".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();

    service
        .publish_definition(
            PublishDefinitionRequest {
                definition_id: replaced.definition_id,
                expected_definition_lock_version: replaced.definition_lock_version,
                idempotency_key: "stage2-def-publish".to_owned(),
            },
            seller,
        )
        .await
        .unwrap();
}

async fn setup_harness(name: &str) -> (TestDb, Stage2Harness) {
    let fixture = TestDb::new(name).await.expect("测试 MongoDB 副本集可用");
    crate::indexes::ensure_indexes(fixture.db()).await.expect("索引创建成功");
    let db = fixture.db().clone();
    let now = Instant::now();
    seed_identity_and_permissions(&db, now).await;

    let rbac = crate::wiring::identity::shared_rbac_service(db.clone());
    let authorization = crate::wiring::authorization::build(db.clone(), rbac.clone()).unwrap();
    let seller = admin_actor(SELLER, "销售主管");
    publish_sales_return_definition(&db, rbac, authorization.clone(), &seller).await;

    let ports = crate::wiring::local_reverse_flow_ports(db.clone(), authorization);
    let harness = Stage2Harness {
        returns_process: ReturnsProcess::new(db.clone(), ports),
        fulfillment_read: FulfillmentReadService::new(db.clone()),
        db,
        seller,
    };
    (fixture, harness)
}

async fn seed_sales_order_header(db: &Database, prefix: &str, order_no: &str, now: Instant) {
    let so_id = SalesOrderId::new(format!("{prefix}-so"));
    let rev_id = SalesOrderRevisionId::new(format!("{prefix}-so-rev"));
    let mut so = SalesOrder::new(
        so_id.clone(),
        SalesOrderData {
            business_org_unit_id: "org-sales".to_owned(),
            sales_owner_user_id: SELLER.to_owned(),
            order_no: order_no.to_owned(),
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

    let gross_total: Amount = "3000".parse().unwrap();
    let zero_amount: Amount = "0".parse().unwrap();
    let rev = SalesOrderRevision::new(
        rev_id,
        SalesOrderRevisionData {
            sales_order_id: so_id,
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
}

async fn seed_sales_order_with_three_lines(db: &Database, prefix: &str, order_no: &str, now: Instant) {
    seed_sales_order_header(db, prefix, order_no, now).await;
    let rev_id = SalesOrderRevisionId::new(format!("{prefix}-so-rev"));
    let line_gross: Amount = "1000".parse().unwrap();
    let zero_amount: Amount = "0".parse().unwrap();
    let zero_rate: Rate = "0".parse().unwrap();
    let qty: Quantity = "10".parse().unwrap();
    let price: UnitPrice = "100".parse().unwrap();

    for idx in 1..=3_u32 {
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
}

async fn seed_purchase_order_header(
    db: &Database,
    prefix: &str,
    suffix: &str,
    purchase_no: &str,
    owner_user_id: Option<&str>,
    responsibility: FulfillmentResponsibility,
    target_warehouse_id: Option<WarehouseId>,
    now: Instant,
) {
    let po_id = PurchaseOrderId::new(format!("{prefix}-po-{suffix}"));
    let po_rev_id = PurchaseOrderRevisionId::new(format!("{prefix}-po-rev-{suffix}"));
    let so_id = SalesOrderId::new(format!("{prefix}-so"));
    let so_rev_id = SalesOrderRevisionId::new(format!("{prefix}-so-rev"));

    let mut po = PurchaseOrder::new(
        po_id.clone(),
        PurchaseOrderData {
            business_org_unit_id: "org-purchase".to_owned(),
            purchase_no: purchase_no.to_owned(),
            sales_order_id: so_id.clone(),
            sales_order_revision_id: so_rev_id.clone(),
            creation_basis_id: format!("basis:{prefix}:{suffix}"),
            supplier_id: SupplierAccountId::new("sup-1"),
            purchase_type: PurchaseType::Physical,
            payment_term_code: "NET30".to_owned(),
            fulfillment_responsibility: responsibility,
            owner_user_id: owner_user_id.unwrap_or("placeholder").to_owned(),
            target_warehouse_id,
        },
        SELLER,
        payment_term_fact,
    )
    .unwrap();
    po.owner_user_id = owner_user_id.map(str::to_owned);
    po.stable.status = PurchaseOrderStatus::Effective;
    po.stable.current_revision_id = Some(po_rev_id.to_string());
    db.purchase_orders().create(&po, &mut NoTransaction).await.unwrap();

    let amount: Amount = "800".parse().unwrap();
    let po_rev = PurchaseOrderRevision::new(
        po_rev_id,
        PurchaseOrderRevisionData {
            purchase_order_id: po_id,
            revision_no: 1,
            supplier_revision_id: SupplierCommercialProfileRevisionId::new("sup-rev-1"),
            supplier_snapshot: SupplierSnapshot::new("测试供应商".to_owned()).unwrap(),
            payment_subject: PaymentSubjectSnapshot::new(
                PartyId::new("party-1"),
                "测试主体".to_owned(),
                so_id,
                so_rev_id,
            )
            .unwrap(),
            payment_term_snapshot: PaymentTermSnapshot::new("NET30".to_owned(), false, None, None, payment_term_fact)
                .unwrap(),
            gross_amount: amount,
            net_amount: amount,
            tax_amount: "0".parse().unwrap(),
            effective_at: now,
        },
    )
    .unwrap();
    db.purchase_order_revisions().create(&po_rev, &mut NoTransaction).await.unwrap();
}

async fn seed_purchase_order_for_line(
    db: &Database,
    prefix: &str,
    suffix: &str,
    purchase_no: &str,
    owner_user_id: Option<&str>,
    line_idx: u32,
    responsibility: FulfillmentResponsibility,
    target_warehouse_id: Option<WarehouseId>,
    now: Instant,
) {
    seed_purchase_order_header(db, prefix, suffix, purchase_no, owner_user_id, responsibility, target_warehouse_id, now)
        .await;
    let po_rev_id = PurchaseOrderRevisionId::new(format!("{prefix}-po-rev-{suffix}"));
    let po_rev_line_id = PurchaseOrderRevisionLineId::new(format!("{prefix}-po-line-{suffix}"));
    let so_line_id = SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}"));
    let so_rev_line_id = SalesOrderRevisionLineId::new(format!("{prefix}-sol-rev-{line_idx}"));

    let amount: Amount = "800".parse().unwrap();
    let zero_amount: Amount = "0".parse().unwrap();
    let zero_rate: Rate = "0".parse().unwrap();
    let qty: Quantity = "10".parse().unwrap();
    let cost: UnitPrice = "80".parse().unwrap();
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
            quantity: Some(qty),
            base_unit_code: Some("EA".to_owned()),
            unit_cost_gross: Some(cost),
            gross_amount: amount,
            net_amount: amount,
            tax_amount: zero_amount,
            input_tax_rate: Some(zero_rate),
            expected_delivery_date: None,
            sales_order_line_id: Some(so_line_id),
            sales_order_revision_line_id: Some(so_rev_line_id.clone()),
            allocated_quantity: Some(qty),
            expense: None,
        },
    )
    .unwrap();
    db.purchase_order_revision_lines().create(&po_line, &mut NoTransaction).await.unwrap();

    let alloc = PurchaseLineSalesAllocation::new(
        PurchaseLineSalesAllocationId::new(format!("{prefix}-alloc-{suffix}")),
        PurchaseLineSalesAllocationData {
            purchase_order_revision_line_id: po_rev_line_id,
            sales_order_revision_line_id: so_rev_line_id,
            allocated_quantity: qty,
            allocated_cost_gross: amount,
            allocated_cost_net: amount,
        },
    )
    .unwrap();
    db.purchase_line_sales_allocations().create(&alloc, &mut NoTransaction).await.unwrap();
}

async fn seed_consumed_reservation(
    db: &Database,
    prefix: &str,
    suffix: &str,
    line_idx: u32,
    purchase_source: Option<&str>,
) -> StockReservationId {
    let res_id = StockReservationId::new(format!("{prefix}-res-{suffix}"));
    let zero_qty: Quantity = "0".parse().unwrap();
    let qty: Quantity = "10".parse().unwrap();
    let (source_type, alloc_id, receipt_id, existing_alloc_id) = match purchase_source {
        Some(po_suffix) => (
            StockReservationSourceType::PurchaseReceipt,
            Some(PurchaseLineSalesAllocationId::new(format!("{prefix}-alloc-{po_suffix}"))),
            Some(PurchaseReceiptLineId::new(format!("{prefix}-rcpt-{po_suffix}"))),
            None,
        ),
        None => (StockReservationSourceType::ExistingStock, None, None, Some(format!("{prefix}-own-{suffix}"))),
    };
    let res = StockReservation::new(
        res_id.clone(),
        StockReservationData {
            warehouse_id: WarehouseId::new("wh-1"),
            sku_id: SkuId::new(format!("sku-{line_idx}")),
            sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
            source_type,
            purchase_line_sales_allocation_id: alloc_id,
            source_receipt_line_id: receipt_id,
            source_allocation_id: existing_alloc_id,
            reserved_quantity: zero_qty,
            consumed_quantity: qty,
            released_quantity: zero_qty,
            status: ReservationStatus::Consumed,
        },
    )
    .unwrap();
    db.stock_reservations().create(&res, &mut NoTransaction).await.unwrap();
    res_id
}

async fn seed_reservation_and_delivery(
    db: &Database,
    prefix: &str,
    suffix: &str,
    delivery_no: &str,
    line_idx: u32,
    delivery_type: DeliveryType,
    purchase_source: Option<&str>,
    now: Instant,
) {
    let reservation_id = if delivery_type == DeliveryType::WarehouseShip {
        Some(seed_consumed_reservation(db, prefix, suffix, line_idx, purchase_source).await)
    } else {
        None
    };
    let dlv_id = DeliveryId::new(format!("{prefix}-dlv-{suffix}"));
    let mut dlv = Delivery::new(
        dlv_id.clone(),
        DeliveryData {
            delivery_no: delivery_no.to_owned(),
            delivery_type,
            sales_order_id: SalesOrderId::new(format!("{prefix}-so")),
            purchase_order_id: match (delivery_type, purchase_source) {
                (DeliveryType::SupplierDirect, Some(po_suffix)) => {
                    Some(PurchaseOrderId::new(format!("{prefix}-po-{po_suffix}")))
                },
                _ => None,
            },
            warehouse_id: (delivery_type == DeliveryType::WarehouseShip).then(|| WarehouseId::new("wh-1")),
            tracking_entries: Vec::new(),
            address_snapshot_encrypted: None,
            address_snapshot_fingerprint: None,
        },
    )
    .unwrap();
    dlv.mark_shipped(now).unwrap();
    db.deliveries().create(&dlv, &mut NoTransaction).await.unwrap();

    let alloc_id = match (delivery_type, purchase_source) {
        (DeliveryType::SupplierDirect, Some(po_suffix)) => {
            Some(PurchaseLineSalesAllocationId::new(format!("{prefix}-alloc-{po_suffix}")))
        },
        _ => None,
    };
    let dl = DeliveryLine::new(
        DeliveryLineId::new(format!("{prefix}-dl-{suffix}")),
        DeliveryLineData {
            delivery_id: dlv_id,
            line_no: 1,
            sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
            quantity: "10".parse().unwrap(),
            stock_reservation_id: reservation_id,
            purchase_line_sales_allocation_id: alloc_id,
        },
        delivery_type,
    )
    .unwrap();
    db.delivery_lines().create(&dl, &mut NoTransaction).await.unwrap();
}

async fn seed_three_source_scenario(db: &Database, prefix: &str, po_b_owner: Option<&str>, now: Instant) {
    seed_sales_order_with_three_lines(db, prefix, &format!("SO-{prefix}"), now).await;
    seed_purchase_order_for_line(
        db,
        prefix,
        "b",
        &format!("PO-{prefix}-002"),
        po_b_owner,
        2,
        FulfillmentResponsibility::Warehouse,
        Some(WarehouseId::new("wh-1")),
        now,
    )
    .await;
    seed_purchase_order_for_line(
        db,
        prefix,
        "a",
        &format!("PO-{prefix}-001"),
        Some(BUYER_A),
        1,
        FulfillmentResponsibility::SupplierDirect,
        None,
        now,
    )
    .await;

    seed_reservation_and_delivery(
        db,
        prefix,
        "a",
        &format!("DLV-{prefix}-A"),
        1,
        DeliveryType::SupplierDirect,
        Some("a"),
        now,
    )
    .await;
    seed_reservation_and_delivery(
        db,
        prefix,
        "b",
        &format!("DLV-{prefix}-B"),
        2,
        DeliveryType::WarehouseShip,
        Some("b"),
        now,
    )
    .await;
    seed_reservation_and_delivery(
        db,
        prefix,
        "own",
        &format!("DLV-{prefix}-C"),
        3,
        DeliveryType::WarehouseShip,
        None,
        now,
    )
    .await;
}

fn return_line_req(prefix: &str, suffix: &str, line_idx: u32) -> CreateSalesReturnLineRequest {
    CreateSalesReturnLineRequest {
        sales_order_line_id: SalesOrderLineId::new(format!("{prefix}-sol-{line_idx}")),
        source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
        source_fulfillment_line_id: Some(format!("{prefix}-dl-{suffix}")),
        source_delivery_id: Some(format!("{prefix}-dlv-{suffix}")),
        requested_quantity: "2".parse().unwrap(),
        line_credit_amount: None,
    }
}

fn return_group(prefix: &str, suffix: &str, line_idx: u32, po_id: Option<String>) -> CreateSalesReturnGroupRequest {
    CreateSalesReturnGroupRequest {
        source_purchase_order_id: po_id.map(PurchaseOrderId::new),
        return_no: None,
        lines: vec![return_line_req(prefix, suffix, line_idx)],
        credit_amount: None,
        amount_adjustment_reason: None,
    }
}

fn batch_request(prefix: &str, submit_for_approval: bool, idempotency_key: &str) -> BatchCreateSalesReturnCasesRequest {
    BatchCreateSalesReturnCasesRequest {
        sales_order_id: SalesOrderId::new(format!("{prefix}-so")),
        acceptance_id: None,
        case_type: CaseType::Reject,
        resolution_mode: ResolutionMode::ReturnRefund,
        reason: "阶段2真实库拆单测试".to_owned(),
        discovered_at: Instant::now(),
        return_route: ReturnRoute::NoPhysicalReturn,
        evidence_attachment_ids: Vec::new(),
        submit_for_approval,
        idempotency_key: idempotency_key.to_owned(),
        // 故意打乱顺序：[自有库存, po-b(002), po-a(001)]
        groups: vec![
            return_group(prefix, "own", 3, None),
            return_group(prefix, "b", 2, Some(format!("{prefix}-po-b"))),
            return_group(prefix, "a", 1, Some(format!("{prefix}-po-a"))),
        ],
    }
}

fn find_fact<'a>(facts: &'a [&'a EligibleFulfillmentFactView], dl_id: &str) -> &'a EligibleFulfillmentFactView {
    facts.iter().copied().find(|fact| fact.fulfillment_line_id == dl_id).expect("目标可验收事实存在")
}

async fn assert_t9_eligibility(fulfillment: &FulfillmentReadService, prefix: &str) {
    let view = fulfillment.acceptance_eligibility(&format!("{prefix}-so")).await.unwrap();
    let all_facts: Vec<&EligibleFulfillmentFactView> =
        view.sales_lines.iter().flat_map(|group| group.fulfillment_facts.iter()).collect();
    let fact_a = find_fact(&all_facts, &format!("{prefix}-dl-a"));
    let fact_b = find_fact(&all_facts, &format!("{prefix}-dl-b"));
    let fact_own = find_fact(&all_facts, &format!("{prefix}-dl-own"));

    assert_eq!(fact_a.source_purchase_order_id.as_deref(), Some(format!("{prefix}-po-a").as_str()));
    assert_eq!(fact_a.source_purchase_order_no.as_deref(), Some(format!("PO-{prefix}-001").as_str()));
    assert_eq!(fact_a.source_procurement_owner_user_id.as_deref(), Some(BUYER_A));
    assert_eq!(fact_a.source_purchase_resolution_error, None);

    assert_eq!(fact_b.source_purchase_order_id.as_deref(), Some(format!("{prefix}-po-b").as_str()));
    assert_eq!(fact_b.source_purchase_order_no.as_deref(), Some(format!("PO-{prefix}-002").as_str()));
    assert_eq!(fact_b.source_procurement_owner_user_id.as_deref(), Some(BUYER_B));
    assert_eq!(fact_b.source_purchase_resolution_error, None);

    assert_eq!(fact_own.source_purchase_order_id, None);
    assert_eq!(fact_own.source_purchase_order_no, None);
    assert_eq!(fact_own.source_procurement_owner_user_id, None);
    assert_eq!(fact_own.source_purchase_resolution_error, None);
}

async fn assert_t9_batch_result(db: &Database, batch: &BatchCreateSalesReturnCasesView, prefix: &str) {
    let batch_id = batch.application_batch_id.as_deref().expect("存在申请批次号");
    assert!(batch_id.starts_with("SRB-"));
    assert_eq!(batch.cases.len(), 3);

    let ordered_po_ids: Vec<Option<&str>> =
        batch.cases.iter().map(|c| c.inner.source_purchase_order_id.as_deref()).collect();
    assert_eq!(
        ordered_po_ids,
        vec![Some(format!("{prefix}-po-a").as_str()), Some(format!("{prefix}-po-b").as_str()), None]
    );

    for case in &batch.cases {
        assert_eq!(case.inner.application_batch_id.as_deref(), Some(batch_id));
        assert_eq!(case.inner.sibling_cases.len(), 2);
        assert!(case.inner.sibling_cases.iter().all(|s| s.id != case.inner.id));
    }

    let inst_a = batch.cases[0].approval.instance.as_ref().expect("PO-A 已启动审批");
    assert_eq!(inst_a.current_node_name.as_deref(), Some("原采购审批"));
    assert_eq!(inst_a.current_assignee.as_deref(), Some(BUYER_A));

    let inst_b = batch.cases[1].approval.instance.as_ref().expect("PO-B 已启动审批");
    assert_eq!(inst_b.current_node_name.as_deref(), Some("原采购审批"));
    assert_eq!(inst_b.current_assignee.as_deref(), Some(BUYER_B));

    let inst_own = batch.cases[2].approval.instance.as_ref().expect("自有库存已跳过并进入终审");
    assert_eq!(inst_own.current_node_name.as_deref(), Some("终审复核"));
    assert_eq!(inst_own.current_assignee.as_deref(), Some(REVIEWER));

    let skipped_assignees = db
        .collection::<Document>("approval_instance_assignees")
        .count_documents(doc! { "process_instance_id": &inst_own.id, "assignment_source": "AUTO_SKIPPED" })
        .await
        .unwrap();
    assert_eq!(skipped_assignees, 1);

    let own_executions = db
        .collection::<Document>("approval_node_executions")
        .count_documents(doc! { "process_instance_id": &inst_own.id })
        .await
        .unwrap();
    assert_eq!(own_executions, 1);
}

async fn assert_t9_replay_and_concurrent(harness: &Stage2Harness, req: BatchCreateSalesReturnCasesRequest) {
    let created = harness.returns_process.create_sales_return_cases_batch(req.clone(), &harness.seller).await.unwrap();
    assert_t9_batch_result(&harness.db, &created, "t9a").await;

    let replayed = harness.returns_process.create_sales_return_cases_batch(req.clone(), &harness.seller).await.unwrap();
    assert_eq!(replayed.application_batch_id, created.application_batch_id);
    let created_ids: Vec<&str> = created.cases.iter().map(|c| c.inner.id.as_str()).collect();
    let replayed_ids: Vec<&str> = replayed.cases.iter().map(|c| c.inner.id.as_str()).collect();
    assert_eq!(replayed_ids, created_ids);
    assert_eq!(
        harness.db.collection::<Document>("sales_return_cases").count_documents(doc! { "sales_order_id": "t9a-so" }).await.unwrap(),
        3
    );

    let mut conflict_req = req;
    conflict_req.reason = "篡改后的原因".to_owned();
    let conflict = harness.returns_process.create_sales_return_cases_batch(conflict_req, &harness.seller).await;
    assert!(matches!(conflict, Err(ReverseFlowError::ConflictError(_))));

    let concurrent_req = batch_request("t9b", true, "t9b-concurrent-key");
    let (res1, res2) = tokio::join!(
        harness.returns_process.create_sales_return_cases_batch(concurrent_req.clone(), &harness.seller),
        harness.returns_process.create_sales_return_cases_batch(concurrent_req, &harness.seller),
    );
    let (v1, v2) = (res1.unwrap(), res2.unwrap());
    assert_eq!(v1.application_batch_id, v2.application_batch_id);
    let ids1: Vec<&str> = v1.cases.iter().map(|c| c.inner.id.as_str()).collect();
    let ids2: Vec<&str> = v2.cases.iter().map(|c| c.inner.id.as_str()).collect();
    assert_eq!(ids1, ids2);
    assert_eq!(
        harness.db.collection::<Document>("sales_return_cases").count_documents(doc! { "sales_order_id": "t9b-so" }).await.unwrap(),
        3
    );
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t9_batch_split_three_sources_sorts_skips_own_stock_and_replays() {
    require_mongo!(async {
        let (fixture, harness) = setup_harness("t9-stage2").await;
        let now = Instant::now();
        seed_three_source_scenario(&harness.db, "t9a", Some(BUYER_B), now).await;
        seed_three_source_scenario(&harness.db, "t9b", Some(BUYER_B), now).await;

        assert_t9_eligibility(&harness.fulfillment_read, "t9a").await;
        let req = batch_request("t9a", true, "t9a-idemp-1");
        assert_t9_replay_and_concurrent(&harness, req).await;

        fixture.cleanup().await.unwrap();
    });
}

async fn assert_stage2_collections_empty(db: &Database) {
    for col in [
        "sales_return_cases",
        "sales_return_lines",
        "business_documents",
        "approval_process_instances",
        "approval_node_executions",
        "approval_instance_assignees",
        "work_items",
        "returns_command_receipts",
    ] {
        let count = db.collection::<Document>(col).count_documents(doc! {}).await.unwrap();
        assert_eq!(count, 0, "事务回滚后集合 {col} 必须为空");
    }
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t10_batch_rolls_back_atomically_on_missing_or_ineligible_po_owner() {
    require_mongo!(async {
        let (fixture, harness) = setup_harness("t10-stage2").await;
        let now = Instant::now();
        seed_three_source_scenario(&harness.db, "t10a", None, now).await;

        let err_missing = harness
            .returns_process
            .create_sales_return_cases_batch(batch_request("t10a", true, "t10-missing"), &harness.seller)
            .await;
        assert!(err_missing.is_err(), "缺失原采购单负责人时整批提交必须失败");
        assert_stage2_collections_empty(&harness.db).await;

        seed_three_source_scenario(&harness.db, "t10b", Some(BUYER_NO_PERM), now).await;
        let err_ineligible = harness
            .returns_process
            .create_sales_return_cases_batch(batch_request("t10b", true, "t10-ineligible"), &harness.seller)
            .await;
        assert!(err_ineligible.is_err(), "原采购负责人缺少审批权限时整批提交必须失败");
        assert_stage2_collections_empty(&harness.db).await;

        fixture.cleanup().await.unwrap();
    });
}

async fn insert_legacy_second_line(db: &Database, case_id: &str) {
    let extra = SalesReturnLine::new(
        SalesReturnLineId::new(format!("srl-extra-{case_id}")),
        SalesReturnLineData {
            sales_return_case_id: SalesReturnCaseId::new(case_id),
            sales_order_line_id: SalesOrderLineId::new("t11-sol-2"),
            source_fulfillment_fact_type: Some("DELIVERY".to_owned()),
            source_fulfillment_line_id: Some("t11-dl-b".to_owned()),
            source_delivery_id: Some("t11-dlv-b".to_owned()),
            requested_quantity: "1".parse().unwrap(),
            received_quantity: None,
            quality_result: None,
            restockable_quantity: None,
            warehouse_id: None,
            reshipped_quantity: "0".parse().unwrap(),
        },
    )
    .unwrap();
    db.sales_return_lines().create(&extra, &mut NoTransaction).await.unwrap();
}

async fn unset_case_source_purchase_order_id(db: &Database, case_id: &str) {
    let result = db
        .collection::<Document>("sales_return_cases")
        .update_one(
            doc! { "id": case_id },
            doc! { "$unset": { "source_purchase_order_id": "", "source_purchase_order_id_confirmed": "" } },
        )
        .await
        .unwrap();
    assert_eq!(result.matched_count, 1, "历史草稿 {case_id} 必须命中并清除来源字段");
}

async fn create_t11_draft_batch(
    harness: &Stage2Harness,
    key: &str,
    groups: Vec<CreateSalesReturnGroupRequest>,
) -> BatchCreateSalesReturnCasesView {
    harness
        .returns_process
        .create_sales_return_cases_batch(
            BatchCreateSalesReturnCasesRequest {
                sales_order_id: SalesOrderId::new("t11-so"),
                acceptance_id: None,
                case_type: CaseType::Reject,
                resolution_mode: ResolutionMode::ReturnRefund,
                reason: "阶段2草稿与旧单校验".to_owned(),
                discovered_at: Instant::now(),
                return_route: ReturnRoute::NoPhysicalReturn,
                evidence_attachment_ids: Vec::new(),
                submit_for_approval: false,
                idempotency_key: key.to_owned(),
                groups,
            },
            &harness.seller,
        )
        .await
        .unwrap()
}

async fn assert_t11_legacy_submit_paths(
    harness: &Stage2Harness,
    po_a_id: &str,
    po_a_ver: u64,
    own_id: &str,
    own_ver: u64,
    mixed_id: &str,
    mixed_ver: u64,
) {
    let submitted_po_a = harness
        .returns_process
        .submit_sales_return_case(
            po_a_id,
            SubmitSalesReturnCaseRequest {
                resubmission_reason: None,
                expected_version: po_a_ver,
                idempotency_key: "t11-sub-a".to_owned(),
            },
            &harness.seller,
        )
        .await
        .unwrap();
    assert_eq!(submitted_po_a.inner.source_purchase_order_id.as_deref(), Some("t11-po-a"));
    assert_eq!(
        submitted_po_a.approval.instance.as_ref().and_then(|i| i.current_assignee.as_deref()),
        Some(BUYER_A)
    );

    let submitted_own = harness
        .returns_process
        .submit_sales_return_case(
            own_id,
            SubmitSalesReturnCaseRequest {
                resubmission_reason: None,
                expected_version: own_ver,
                idempotency_key: "t11-sub-own".to_owned(),
            },
            &harness.seller,
        )
        .await
        .unwrap();
    assert_eq!(submitted_own.inner.source_purchase_order_id, None);
    assert_eq!(
        submitted_own.approval.instance.as_ref().and_then(|i| i.current_assignee.as_deref()),
        Some(REVIEWER)
    );

    let blocked = harness
        .returns_process
        .submit_sales_return_case(
            mixed_id,
            SubmitSalesReturnCaseRequest {
                resubmission_reason: None,
                expected_version: mixed_ver,
                idempotency_key: "t11-sub-mixed".to_owned(),
            },
            &harness.seller,
        )
        .await;
    match blocked {
        Err(ReverseFlowError::BusinessLogicError(msg)) => {
            assert!(msg.contains("该历史草稿混合了多个原采购单的商品，请作废后重新发起以自动拆单"), "actual: {msg}");
        },
        other => panic!("期望混单旧草稿被业务错误拦截，实际为: {other:?}"),
    }
    let mixed_inst_count = harness
        .db
        .collection::<Document>("approval_process_instances")
        .count_documents(doc! { "subject.subject_id": mixed_id })
        .await
        .unwrap();
    assert_eq!(mixed_inst_count, 0);
}

#[tokio::test]
#[ignore = "需要 ERP_TEST_MONGO_URI 指向 MongoDB 副本集"]
async fn t11_draft_edit_single_source_and_legacy_draft_submit_backfill_or_block() {
    require_mongo!(async {
        let (fixture, harness) = setup_harness("t11-stage2").await;
        seed_three_source_scenario(&harness.db, "t11", Some(BUYER_B), Instant::now()).await;

        let draft_batch = create_t11_draft_batch(
            &harness,
            "t11-drafts-1",
            vec![return_group("t11", "a", 1, Some("t11-po-a".to_owned())), return_group("t11", "own", 3, None)],
        )
        .await;
        let po_a_case = &draft_batch.cases[0].inner;
        let own_case = &draft_batch.cases[1].inner;

        let mix_err = harness
            .returns_process
            .update_sales_return_case_draft(
                &po_a_case.id,
                UpdateSalesReturnCaseDraftRequest {
                    expected_version: po_a_case.version,
                    case_type: None,
                    resolution_mode: None,
                    return_route: None,
                    reason: None,
                    discovered_at: None,
                    evidence_attachment_ids: None,
                    credit_amount: None,
                    amount_adjustment_reason: None,
                    lines: Some(vec![return_line_req("t11", "a", 1), return_line_req("t11", "b", 2)]),
                    idempotency_key: Some("t11-mix-edit".to_owned()),
                },
                &harness.seller,
            )
            .await;
        assert!(matches!(mix_err, Err(ReverseFlowError::BusinessLogicError(_))));

        let legacy_mixed =
            create_t11_draft_batch(&harness, "t11-drafts-2", vec![return_group("t11", "a", 1, Some("t11-po-a".to_owned()))])
                .await;
        let mixed_case = &legacy_mixed.cases[0].inner;

        unset_case_source_purchase_order_id(&harness.db, &po_a_case.id).await;
        unset_case_source_purchase_order_id(&harness.db, &own_case.id).await;
        unset_case_source_purchase_order_id(&harness.db, &mixed_case.id).await;
        insert_legacy_second_line(&harness.db, &mixed_case.id).await;

        assert_t11_legacy_submit_paths(
            &harness,
            &po_a_case.id,
            po_a_case.version,
            &own_case.id,
            own_case.version,
            &mixed_case.id,
            mixed_case.version,
        )
        .await;

        fixture.cleanup().await.unwrap();
    });
}
