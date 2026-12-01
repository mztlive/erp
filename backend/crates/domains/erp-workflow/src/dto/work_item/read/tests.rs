use super::query::{DEFAULT_TIMEZONE, parse_priorities};
use super::status::WORK_ITEM_TYPES;
use super::view::{handler_route, role_label};
use super::*;
use crate::entity::work_item::{WorkItemPriority, WorkItemStatus, WorkItemType};

#[test]
fn supplier_portal_review_has_dedicated_handler_and_registered_family() {
    let route = handler_route(
        WorkItemType::SupplierPortalReview,
        "supplier_portal_request",
        "supplier_portal_reviewer",
    )
    .unwrap();
    assert_eq!(route.handler_key, "supplier_portal_review");
    assert_eq!(route.destination_workspace_id, "W21");
    assert_eq!(family_of(WorkItemType::SupplierPortalReview), WorkItemFamily::Procurement);
    assert!(WORK_ITEM_TYPES.contains(&WorkItemType::SupplierPortalReview));
    assert!(
        handler_route(WorkItemType::SupplierPortalReview, "purchase_order", "supplier_portal_reviewer")
            .is_err()
    );
}

fn params(scope: WorkItemScope) -> WorkItemListParams {
    WorkItemListParams {
        scope,
        family: None,
        work_item_type: None,
        status: None,
        due: None,
        priorities: None,
        q: None,
        handler_user_ids: None,
        sales_order_ids: None,
        purchase_order_ids: None,
        counterparty_ids: None,
        sort: None,
        queue_context_id: None,
        scope_version: None,
        current_work_item_id: None,
        timezone: Some(DEFAULT_TIMEZONE.to_string()),
        page: None,
        page_size: None,
    }
}

#[test]
fn list_defaults_to_newest_created_and_respects_explicit_due_sort() {
    let mut params = params(WorkItemScope::Mine);
    let default = params.normalized().unwrap();
    assert_eq!((default.sort_by, default.sort_ascending), ("created_at", false));

    for sort in [status::WorkItemSort::PriorityDue, status::WorkItemSort::DueAsc] {
        params.sort = Some(sort);
        let explicit = params.normalized().unwrap();
        assert_eq!((explicit.sort_by, explicit.sort_ascending), ("due_at", true));
    }
}

#[test]
fn scope_status_combinations_fail_closed() {
    let mut history = params(WorkItemScope::History);
    history.status = Some(WorkItemStatus::Open);
    assert!(history.normalized().is_err());

    let mut mine = params(WorkItemScope::Mine);
    mine.status = Some(WorkItemStatus::Completed);
    assert!(mine.normalized().is_err());
}

#[test]
fn family_and_type_must_match_registered_mapping() {
    let all = params(WorkItemScope::Mine).normalized().unwrap();
    assert_eq!(all.work_item_types, WORK_ITEM_TYPES);

    let mut query = params(WorkItemScope::Mine);
    query.family = Some(WorkItemFamily::Finance);
    query.work_item_type = Some(WorkItemType::BusinessException);
    assert!(query.normalized().is_err());
}

#[test]
fn text_search_and_focus_are_normalized_for_server_filtering() {
    let mut query = params(WorkItemScope::Mine);
    query.q = Some("  SO-1  ".to_string());
    query.current_work_item_id = Some("  wi-1  ".to_string());
    let normalized = query.normalized().unwrap();
    assert_eq!(normalized.query.as_deref(), Some("SO-1"));
    assert_eq!(normalized.current_work_item_id.as_deref(), Some("wi-1"));
}

#[test]
fn priority_codes_are_strict_and_ordered() {
    let priorities = parse_priorities(Some("1,3")).unwrap();
    assert_eq!(priorities, vec![WorkItemPriority::Urgent, WorkItemPriority::Normal]);
    assert!(parse_priorities(Some("urgent")).is_err());
}

#[test]
fn sales_invoice_execution_routes_to_w11() {
    let route =
        handler_route(WorkItemType::SalesInvoiceExecution, "receivable_account", "role-finance").unwrap();

    assert_eq!(route.handler_key, "sales_invoice_execution");
    assert_eq!(route.destination_workspace_id, "W11");
    assert!(route.route_context.is_none());
}

#[test]
fn w18_route_context_uses_only_fixed_owner_role_registry() {
    let cases = [
        ("role-sales", "SALES"),
        ("role-procurement", "PROCUREMENT"),
        ("role-operations", "OPERATIONS"),
        ("role-warehouse", "WAREHOUSE"),
        ("role-finance", "FINANCE"),
    ];
    for (role, scope) in cases {
        let route =
            handler_route(WorkItemType::ImportBusinessConfirmation, "LEGACY_IMPORT_BATCH", role).unwrap();
        assert_eq!(
            route.route_context.and_then(|context| context.confirmation_scope).as_deref(),
            Some(scope)
        );
    }

    let unknown =
        handler_route(WorkItemType::ImportBusinessConfirmation, "LEGACY_IMPORT_BATCH", "role-unregistered");
    match unknown {
        Err(error) => assert!(error.to_string().contains("IMPORT_CONFIRMATION_SCOPE_UNMAPPED")),
        Ok(_) => panic!("未登记的导入确认责任角色必须失败关闭"),
    }
}

#[test]
fn retired_and_unmapped_work_items_fail_closed() {
    let mut retired_query = params(WorkItemScope::Mine);
    retired_query.work_item_type = Some(WorkItemType::PurchaseOrderReview);
    assert!(retired_query.normalized().is_err());

    let retired = handler_route(WorkItemType::PurchaseOrderReview, "purchase_order", "role-finance");
    match retired {
        Err(error) => assert!(error.to_string().contains("WORK_ITEM_TYPE_RETIRED")),
        Ok(_) => panic!("已退役任务类型必须失败关闭"),
    }

    let wrong_card_subject = handler_route(WorkItemType::CardFundsReview, "sales_order", "role-finance");
    match wrong_card_subject {
        Err(error) => assert!(error.to_string().contains("WORK_ITEM_HANDLER_UNMAPPED")),
        Ok(_) => panic!("票款任务绑定非应收对象时必须失败关闭"),
    }

    let unknown_exception =
        handler_route(WorkItemType::BusinessException, "UNREGISTERED_SUBJECT", "role-operations");
    match unknown_exception {
        Err(error) => assert!(error.to_string().contains("WORK_ITEM_HANDLER_UNMAPPED")),
        Ok(_) => panic!("异常任务缺少处理器时必须失败关闭"),
    }

    let non_approval_document = handler_route(WorkItemType::DocumentApproval, "supplier_payment", "approver");
    match non_approval_document {
        Err(error) => assert!(error.to_string().contains("APPROVAL_DOCUMENT_ROUTE_UNMAPPED")),
        Ok(_) => panic!("非审批单据不得进入单据审批任务"),
    }
}

#[test]
fn procurement_creation_maps_to_purchase_workspace_and_family() {
    let route =
        handler_route(WorkItemType::ProcurementOrderCreation, "sales_order", "role-procurement").unwrap();
    assert_eq!(route.handler_key, "procurement_order_creation");
    assert_eq!(route.destination_workspace_id, "W08");
    assert!(route.route_context.is_none());
    assert_eq!(family_of(WorkItemType::ProcurementOrderCreation), WorkItemFamily::Procurement);
    assert!(WORK_ITEM_TYPES.contains(&WorkItemType::ProcurementOrderCreation));
    assert!(
        handler_route(WorkItemType::ProcurementOrderCreation, "purchase_order", "role-procurement").is_err()
    );
}

#[test]
fn direct_return_task_routes_to_the_linked_sales_case() {
    use erp_core::ids::WorkItemId;

    use super::view::WorkItemFields;
    use crate::entity::work_item::{AssignmentSource, WorkItem, WorkItemData};

    let item = WorkItem::new_with_responsibility_key(
        WorkItemId::new("task-1"),
        WorkItemData {
            work_item_type: WorkItemType::PurchaseDirectReturn,
            business_object_type: "purchase_order".into(),
            business_object_id: "purchase-1".into(),
            subject_version: "1".into(),
            owner_role: "role-procurement".into(),
            owner_organization_id: "org-1".into(),
            owner_user_id: "buyer-1".into(),
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::Normal,
            due_at: None,
            reason_code: None,
            impact_summary: None,
        },
        "purchase_direct_return:case-1",
    )
    .unwrap();
    assert!(WorkItemView::from_fields(WorkItemFields::from(item.clone()), "queue".into()).is_err());
    let item = item.with_link("sales_return_case", "case-1").unwrap();
    let view = WorkItemView::from_fields(WorkItemFields::from(item), "queue".into()).unwrap();
    assert_eq!(view.handler_key, "purchase_direct_return");
    assert_eq!(view.business_object_id, "purchase-1");
    assert_eq!(view.route_context.unwrap().sales_return_case_id.as_deref(), Some("case-1"));
}

#[test]
fn customer_acceptance_maps_to_w06_fulfillment_family() {
    let route =
        handler_route(WorkItemType::CustomerAcceptanceRegistration, "sales_order", "sales_order_owner")
            .unwrap();

    assert_eq!(route.handler_key, "customer_acceptance_registration");
    assert_eq!(route.destination_workspace_id, "W06");
    assert!(route.route_context.is_none());
    assert_eq!(family_of(WorkItemType::CustomerAcceptanceRegistration), WorkItemFamily::Fulfillment);
    assert_eq!(role_label("sales_order_owner"), "负责销售");
    assert!(WORK_ITEM_TYPES.contains(&WorkItemType::CustomerAcceptanceRegistration));
    assert!(
        handler_route(WorkItemType::CustomerAcceptanceRegistration, "delivery", "sales_order_owner").is_err()
    );
}

#[test]
fn supplier_payment_execution_maps_to_w12_finance_family() {
    let route =
        handler_route(WorkItemType::SupplierPaymentExecution, "purchase_payment_request", "role-finance")
            .unwrap();
    assert_eq!(route.handler_key, "supplier_payment_execution");
    assert_eq!(route.destination_workspace_id, "W12");
    assert!(route.route_context.is_none());
    assert_eq!(family_of(WorkItemType::SupplierPaymentExecution), WorkItemFamily::Finance);
    assert!(WORK_ITEM_TYPES.contains(&WorkItemType::SupplierPaymentExecution));

    assert!(
        handler_route(WorkItemType::SupplierPaymentExecution, "supplier_payment", "role-finance").is_err()
    );
    assert!(
        handler_route(WorkItemType::SupplierPaymentExecution, "payable_account", "role-finance").is_err()
    );
}

#[test]
fn document_approval_maps_to_signed_workspace_and_approval_family() {
    let stock =
        handler_route(WorkItemType::DocumentApproval, "stock_adjustment", "stock_adjustment_approver")
            .unwrap();
    assert_eq!(stock.handler_key, "document_approval");
    assert_eq!(stock.destination_workspace_id, "W10");
    assert_eq!(
        stock.route_context.and_then(|context| context.document_type).as_deref(),
        Some("stock_adjustment")
    );

    let sales_return = handler_route(
        WorkItemType::DocumentApproval,
        "sales_return_case",
        "sales_return_case_approver",
    )
    .unwrap();
    assert_eq!(sales_return.handler_key, "document_approval");
    assert_eq!(sales_return.destination_workspace_id, "W05");
    assert_eq!(
        sales_return.route_context.and_then(|context| context.document_type).as_deref(),
        Some("sales_return_case")
    );

    let purchase_return = handler_route(
        WorkItemType::DocumentApproval,
        "purchase_return_order",
        "purchase_return_order_approver",
    )
    .unwrap();
    assert_eq!(purchase_return.handler_key, "document_approval");
    assert_eq!(purchase_return.destination_workspace_id, "W08");
    assert_eq!(
        purchase_return.route_context.and_then(|context| context.document_type).as_deref(),
        Some("purchase_return_order")
    );

    let missing = handler_route(WorkItemType::DocumentApproval, "unknown_type", "approver");
    match missing {
        Err(error) => assert!(error.to_string().contains("APPROVAL_DOCUMENT_ROUTE_UNMAPPED")),
        Ok(_) => panic!("缺少映射必须失败关闭"),
    }

    assert_eq!(family_of(WorkItemType::DocumentApproval), WorkItemFamily::Approval);
    assert!(WORK_ITEM_TYPES.contains(&WorkItemType::DocumentApproval));
}

// 验证：已退役的历史复核任务不得恢复工作面路由。
#[test]
fn retired_funds_review_has_no_handler() {
    for kind in [WorkItemType::CardFundsReview, WorkItemType::CardFundsDeltaReview] {
        assert!(handler_route(kind, "receivable_account", "role-finance").is_err());
    }
}

// 验证：驳回任务列表和详情均保留精确旧实例与提交版本。
#[test]
fn rework_list_and_detail_expose_the_same_bound_instance() {
    use erp_core::common::time::Instant;
    use erp_core::ids::WorkItemId;

    use crate::entity::work_item::{AssignmentSource, WorkItem, WorkItemData};

    let mut item = WorkItem::new_with_responsibility_key(
        WorkItemId::new("rework-task"),
        WorkItemData {
            work_item_type: WorkItemType::ApprovalRework,
            business_object_type: "sales_order".into(),
            business_object_id: "original-order".into(),
            subject_version: "3".into(),
            owner_role: "approval_submitter".into(),
            owner_organization_id: "org".into(),
            owner_user_id: "submitter".into(),
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::Normal,
            due_at: None,
            reason_code: Some("APPROVAL_REJECTED".into()),
            impact_summary: None,
        },
        "approval_rework:rejected-instance",
    )
    .unwrap();

    for closed in [false, true] {
        if closed {
            item.abandon_approval_rework("submitter", "停止办理", Instant::from_unix_secs(1_700_000_000))
                .unwrap();
        }
        let view = WorkItemView::from_fields(item.clone().into(), "queue".into()).unwrap();
        assert_eq!(view.approval_process_instance_id.as_deref(), Some("rejected-instance"));
        assert_eq!(view.subject_version, "3");
        assert_eq!(view.business_object_id, "original-order");
        assert_eq!(view.approval_node_execution_id, None);
    }

    let row: crate::WorkItemRow = serde_json::from_value(serde_json::to_value(&item).unwrap()).unwrap();
    assert!(serde_json::to_value(&row).unwrap().get("responsibility_key").is_none());
    let list = WorkItemView::from_fields(row.into(), "queue".into()).unwrap();
    assert_eq!(list.approval_process_instance_id.as_deref(), Some("rejected-instance"));
    assert_eq!(list.subject_version, "3");

    for invalid_key in ["other:instance", "approval_rework:", "approval_rework:   "] {
        let mut invalid = serde_json::to_value(&item).unwrap();
        invalid["responsibility_key"] = serde_json::json!(invalid_key);
        let row: crate::WorkItemRow = serde_json::from_value(invalid.clone()).unwrap();
        assert!(
            WorkItemView::from_fields(row.into(), "queue".into())
                .unwrap()
                .approval_process_instance_id
                .is_none()
        );
        let invalid: WorkItem = serde_json::from_value(invalid).unwrap();
        let view = WorkItemView::from_fields(invalid.into(), "queue".into()).unwrap();
        assert!(view.approval_process_instance_id.is_none());
    }

    // 同样格式的键不能把普通任务升级成审批资料读取入口。
    item.work_item_type = WorkItemType::BusinessException;
    item.business_object_type = "integration_error_task".into();
    let view = WorkItemView::from_fields(item.into(), "queue".into()).unwrap();
    assert!(view.approval_process_instance_id.is_none());
}

#[test]
fn return_execution_work_items_expose_contract_wire_types_handlers_and_route_context() {
    use erp_core::ids::WorkItemId;

    use crate::entity::work_item::{AssignmentSource, WorkItem, WorkItemData};

    assert_eq!(WorkItemType::SalesReturnWarehouseInspection.as_str(), "SALES_RETURN_WAREHOUSE_INSPECTION");
    assert_eq!(WorkItemType::SalesReturnReshipExecution.as_str(), "SALES_RETURN_RESHIP_EXECUTION");
    assert_eq!(WorkItemType::PurchaseReturnOutbound.as_str(), "PURCHASE_RETURN_OUTBOUND");

    for (item_type, obj_type, expected_handler, expected_ws, expected_family) in [
        (
            WorkItemType::SalesReturnWarehouseInspection,
            "sales_order",
            "sales_return_warehouse_inspection",
            "W01",
            WorkItemFamily::Fulfillment,
        ),
        (
            WorkItemType::SalesReturnReshipExecution,
            "sales_order",
            "sales_return_reship_execution",
            "W01",
            WorkItemFamily::Fulfillment,
        ),
        (
            WorkItemType::PurchaseReturnOutbound,
            "purchase_order",
            "purchase_return_outbound",
            "W08",
            WorkItemFamily::Fulfillment,
        ),
        (
            WorkItemType::PurchaseReturnArrange,
            "purchase_order",
            "purchase_return_arrange",
            "W08",
            WorkItemFamily::Procurement,
        ),
        (
            WorkItemType::SalesReturnCustomerRefund,
            "sales_order",
            "sales_return_customer_refund",
            "W11",
            WorkItemFamily::Finance,
        ),
        (
            WorkItemType::SalesReturnRedInvoice,
            "sales_order",
            "sales_return_red_invoice",
            "W11",
            WorkItemFamily::Finance,
        ),
    ] {
        assert!(WORK_ITEM_TYPES.contains(&item_type));
        assert_eq!(family_of(item_type), expected_family);
        let route = handler_route(item_type, obj_type, "role-warehouse").unwrap();
        assert_eq!(route.handler_key, expected_handler);
        assert_eq!(route.destination_workspace_id, expected_ws);
        assert!(handler_route(item_type, "wrong_object", "role-warehouse").is_err());
    }

    let inspect_item = WorkItem::new_with_responsibility_key(
        WorkItemId::new("wi-ret-1"),
        WorkItemData {
            work_item_type: WorkItemType::SalesReturnWarehouseInspection,
            business_object_type: "sales_order".into(),
            business_object_id: "so-1".into(),
            subject_version: "1".into(),
            owner_role: "warehouse_handler".into(),
            owner_organization_id: "org-1".into(),
            owner_user_id: "wh-1".into(),
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::High,
            due_at: None,
            reason_code: None,
            impact_summary: None,
        },
        "sales_return_warehouse_inspection:src-1",
    )
    .unwrap()
    .with_link("sales_return_case", "src-1")
    .unwrap();
    let inspect_view = WorkItemView::from_fields(inspect_item.into(), "queue".into()).unwrap();
    assert_eq!(
        inspect_view.route_context.as_ref().and_then(|ctx| ctx.sales_return_case_id.as_deref()),
        Some("src-1")
    );

    let outbound_item = WorkItem::new_with_responsibility_key(
        WorkItemId::new("wi-ret-2"),
        WorkItemData {
            work_item_type: WorkItemType::PurchaseReturnOutbound,
            business_object_type: "purchase_order".into(),
            business_object_id: "po-1".into(),
            subject_version: "1".into(),
            owner_role: "warehouse_handler".into(),
            owner_organization_id: "org-1".into(),
            owner_user_id: "wh-1".into(),
            assignment_source: AssignmentSource::SystemRule,
            priority: WorkItemPriority::High,
            due_at: None,
            reason_code: None,
            impact_summary: None,
        },
        "purchase_return_outbound:pro-1",
    )
    .unwrap()
    .with_link("purchase_return_order", "pro-1")
    .unwrap()
    .with_link("sales_return_case", "src-1")
    .unwrap();
    let outbound_view = WorkItemView::from_fields(outbound_item.into(), "queue".into()).unwrap();
    let ctx = outbound_view.route_context.as_ref().unwrap();
    assert_eq!(ctx.purchase_return_order_id.as_deref(), Some("pro-1"));
    assert_eq!(ctx.sales_return_case_id.as_deref(), Some("src-1"));
}
