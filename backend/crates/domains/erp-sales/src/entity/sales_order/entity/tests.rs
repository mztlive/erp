use std::str::FromStr;

use entity_core::BaseModel;
use erp_core::common::state::{DocumentState, ensure_transition};
use erp_core::common::time::Instant;
use erp_core::ids::{
    ContractId, CustomerAccountId, PartyId, SalesOrderId, SalesOrderLineId, SalesOrderRevisionId,
};
use erp_core::money::{Amount, Quantity};

use super::super::types::{BusinessType, OriginSystem};
use super::*;

fn data() -> SalesOrderData {
    SalesOrderData {
        sales_owner_user_id: "admin-1".to_string(),
        business_org_unit_id: "org-sales".to_string(),
        order_no: " SO-2026-0001 ".to_string(),
        business_type: BusinessType::GoodsService,
        origin_system: OriginSystem::Erp,
        source_identity_id: None,
        customer_id: CustomerAccountId::new("cust-1"),
        contract_id: Some(ContractId::new("contract-1")),
        settlement_party_id: PartyId::new("party-1"),
        source_status_code: None,
    }
}

#[test]
fn approval_without_attribution_leaves_order_unchanged() {
    let mut order = SalesOrder::new(SalesOrderId::new("missing-attribution"), data(), "admin-1").unwrap();
    order.start_approval_submission("admin-1").unwrap();
    let before = order.clone();
    assert!(order.approve(Instant::from_unix_secs(1_800_000_000), "approver").is_err());
    assert_eq!(order, before);
}

#[test]
fn final_approval_guard_accepts_only_the_current_approval_state() {
    let mut order = SalesOrder::new(SalesOrderId::new("approval-guard"), data(), "admin-1").unwrap();
    order.base = BaseModel::fake();
    for commercial in [
        CommercialStatus::Draft,
        CommercialStatus::PendingReview,
        CommercialStatus::Effective,
        CommercialStatus::Voided,
    ] {
        for review in [
            ReviewStatus::NotSubmitted,
            ReviewStatus::PendingProcurementConfirmation,
            ReviewStatus::PendingLowMarginSuperior,
            ReviewStatus::PendingSalesLeader,
            ReviewStatus::PendingOperations,
            ReviewStatus::Approved,
            ReviewStatus::Rejected,
            ReviewStatus::InApproval,
        ] {
            order.commercial_status = commercial;
            order.review_status = review;
            let before = order.clone();
            assert_eq!(
                order.ensure_can_formalize().is_ok(),
                commercial == CommercialStatus::PendingReview && review == ReviewStatus::InApproval,
                "{commercial:?}/{review:?}",
            );
            assert_eq!(order, before);
        }
    }

    order.commercial_status = CommercialStatus::PendingReview;
    order.review_status = ReviewStatus::InApproval;
    assert!(order.attribution.is_none());
    assert!(order.ensure_can_formalize().is_ok());
}

#[test]
fn attribution_is_frozen_once_and_effective_time_must_match() {
    let mut order = SalesOrder::new(SalesOrderId::new("frozen-attribution"), data(), "admin-1").unwrap();
    order.start_approval_submission("admin-1").unwrap();
    crate::entity::sales_order::attribution::freeze_fixture(&mut order);
    let frozen = order.attribution.clone().unwrap();
    assert!(order.freeze_attribution(frozen.clone()).is_err());
    assert!(order.approve(Instant::from_unix_secs(1_800_000_001), "approver").is_err());

    order.approve(frozen.attributed_at, "approver").unwrap();
    order.stable.touch("another-editor");
    assert_eq!(order.attribution, Some(frozen));
    assert_eq!(order.sales_owner_user_id, "admin-1");
    assert_eq!(order.business_org_unit_id, "org-sales");
}

#[test]
fn new_trims_and_initializes_draft_state() {
    let order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();

    assert_eq!(order.order_no, "SO-2026-0001");
    assert_eq!(order.business_type, BusinessType::GoodsService);
    assert_eq!(order.origin_system, OriginSystem::Erp);
    assert_eq!(order.commercial_status, CommercialStatus::Draft);
    assert_eq!(order.stable.status, order.commercial_status);
    assert_eq!(order.review_status, ReviewStatus::NotSubmitted);
    assert_eq!(order.fulfillment_progress, FulfillmentProgress::NotStarted);
    assert_eq!(order.collection_progress, CollectionProgress::NotCollected);
    assert_eq!(order.invoice_progress, InvoiceProgress::NotInvoiced);
    assert_eq!(order.close_status, CloseStatus::NotSatisfied);
    assert_eq!(order.stable.created_by, "admin-1");
    assert!(order.effective_at.is_none());
    assert!(order.closed_at.is_none());
}

#[test]
fn entity_rules_cover_versions_relations_and_operability() {
    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
    assert!(order.matches_version(1));
    assert!(!order.matches_version(0));
    assert!(order.matches_contract_context(
        &Some(ContractId::new("contract-1")),
        &CustomerAccountId::new("cust-1"),
        &PartyId::new("party-1"),
    ));
    assert_eq!(order.sales_change_start_blocker(), Some("只有已生效的销售单才能发起变更"));
    assert_eq!(
        order.procurement_creation_blocker(Quantity::from_str("1").unwrap()),
        Some("销售单最终生效后才能分配供给")
    );

    order.start_approval_submission("admin-1").unwrap();
    crate::entity::sales_order::attribution::freeze_fixture(&mut order);
    order.approve(Instant::from_unix_secs(1_800_000_000), "approver").unwrap();
    order.attach_revision("rev-1", "approver");
    assert!(order.is_fully_formalized());
    assert!(order.current_revision_matches(&SalesOrderRevisionId::new("rev-1")));
    assert!(order.sales_change_start_blocker().is_none());
    assert!(order.procurement_creation_blocker(Quantity::from_str("1").unwrap()).is_none());
    assert_eq!(
        order.procurement_creation_blocker(Quantity::from_str("0").unwrap()),
        Some("当前销售单待分配供给已全部覆盖")
    );
}

#[test]
fn progress_derivation_and_refresh_are_entity_owned() {
    let zero = Amount::from_str("0").unwrap();
    let fifty = Amount::from_str("50").unwrap();
    let hundred = Amount::from_str("100").unwrap();
    assert_eq!(
        CollectionProgress::from_receivable_balances([(hundred, zero, zero)]),
        CollectionProgress::NotCollected
    );
    assert_eq!(
        CollectionProgress::from_receivable_balances([(fifty, fifty, zero)]),
        CollectionProgress::PartiallyCollected
    );
    assert_eq!(
        CollectionProgress::from_receivable_balances([(zero, hundred, zero)]),
        CollectionProgress::Settled
    );
    assert_eq!(
        CollectionProgress::from_receivable_balances([(zero, zero, zero)]),
        CollectionProgress::Settled
    );
    assert_eq!(CollectionProgress::from_receivable_balances([]), CollectionProgress::NotCollected);

    assert_eq!(
        InvoiceProgress::from_receivable_balances([(fifty, fifty, zero)]),
        InvoiceProgress::PartiallyInvoiced
    );
    assert_eq!(
        InvoiceProgress::from_receivable_balances([(zero, hundred, fifty)]),
        InvoiceProgress::PartiallyInvoiced
    );
    assert_eq!(
        InvoiceProgress::from_receivable_balances([(zero, hundred, zero)]),
        InvoiceProgress::Completed
    );
    assert_eq!(InvoiceProgress::from_receivable_balances([(zero, zero, zero)]), InvoiceProgress::Completed);
    assert_eq!(InvoiceProgress::from_receivable_balances([]), InvoiceProgress::NotInvoiced);

    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
    let closed_at = Instant::from_unix_secs(1_800_000_000);
    assert!(order.refresh_progress(
        Some(FulfillmentProgress::Completed),
        CollectionProgress::Settled,
        InvoiceProgress::Completed,
        false,
        closed_at,
        "system",
    ));
    assert_eq!(order.close_status, CloseStatus::Closed);
    assert_eq!(order.closed_at, Some(closed_at));

    assert!(!order.refresh_progress(
        None,
        CollectionProgress::Settled,
        InvoiceProgress::Completed,
        false,
        Instant::from_unix_secs(1_900_000_000),
        "system",
    ));
    assert_eq!(order.closed_at, Some(closed_at));

    // Reopening from Closed clears stale closed_at.
    assert!(order.refresh_progress(
        Some(FulfillmentProgress::PartiallyFulfilled),
        CollectionProgress::Settled,
        InvoiceProgress::Completed,
        false,
        Instant::from_unix_secs(1_950_000_000),
        "system",
    ));
    assert_eq!(order.close_status, CloseStatus::Closeable);
    assert_eq!(order.closed_at, None);

    // Reclosing records the new closed_at timestamp.
    let reclosed_at = Instant::from_unix_secs(2_000_000_000);
    assert!(order.refresh_progress(
        Some(FulfillmentProgress::Completed),
        CollectionProgress::Settled,
        InvoiceProgress::Completed,
        false,
        reclosed_at,
        "system",
    ));
    assert_eq!(order.close_status, CloseStatus::Closed);
    assert_eq!(order.closed_at, Some(reclosed_at));
}

#[test]
fn review_status_exposes_active_task_rule() {
    assert!(ReviewStatus::InApproval.has_active_review_task());
    assert!(ReviewStatus::PendingOperations.has_active_review_task());
    assert!(!ReviewStatus::NotSubmitted.has_active_review_task());
    assert!(!ReviewStatus::Approved.has_active_review_task());
    assert!(!ReviewStatus::Rejected.has_active_review_task());
}

#[test]
fn procurement_guard_advances_monotonically() {
    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();

    assert_eq!(order.advance_procurement_guard("buyer-1").unwrap(), 1);
    assert_eq!(order.advance_procurement_guard("buyer-2").unwrap(), 2);
    assert_eq!(order.procurement_guard_version, 2);
    assert_eq!(order.stable.updated_by, "buyer-2");
}

#[test]
fn new_rejects_blank_and_overlong_order_no() {
    let blank = SalesOrderData { order_no: "   ".to_string(), ..data() };
    assert!(SalesOrder::new(SalesOrderId::new("o-1"), blank, "admin-1").is_err());

    let overlong = SalesOrderData { order_no: "x".repeat(65), ..data() };
    assert!(SalesOrder::new(SalesOrderId::new("o-1"), overlong, "admin-1").is_err());
}

#[test]
fn new_rejects_overlong_source_fields() {
    let overlong_identity = SalesOrderData { source_identity_id: Some("x".repeat(257)), ..data() };
    assert!(SalesOrder::new(SalesOrderId::new("o-1"), overlong_identity, "admin-1").is_err());

    let overlong_code = SalesOrderData { source_status_code: Some("x".repeat(65)), ..data() };
    assert!(SalesOrder::new(SalesOrderId::new("o-1"), overlong_code, "admin-1").is_err());
}

#[test]
fn update_keeps_identity_fields_and_touches_auditor() {
    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
    order
        .update(
            SalesOrderUpdate {
                customer_id: Some(CustomerAccountId::new("cust-2")),
                source_status_code: Some("  PAID ".to_string()),
                ..Default::default()
            },
            "admin-2",
        )
        .unwrap();

    assert_eq!(order.customer_id, CustomerAccountId::new("cust-2"));
    assert_eq!(order.source_status_code.as_deref(), Some("PAID"));
    assert_eq!(order.order_no, "SO-2026-0001", "单号不可修改");
    assert_eq!(order.business_type, BusinessType::GoodsService, "业务性质不可修改");
    assert_eq!(order.origin_system, OriginSystem::Erp, "创建入口不可修改");
    assert_eq!(order.stable.updated_by, "admin-2");
}

#[test]
fn effective_order_rejects_direct_update() {
    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
    order
        .start_approval_submission("admin-1")
        .and_then(|()| order.transition_review(ReviewStatus::Approved, "reviewer"))
        .and_then(|()| {
            crate::entity::sales_order::attribution::freeze_fixture(&mut order);
            order.approve(Instant::from_unix_secs(1_800_000_000), "reviewer")
        })
        .unwrap();

    assert_eq!(order.commercial_status, CommercialStatus::Effective);
    assert_eq!(order.stable.status, order.commercial_status);
    assert!(order.update(SalesOrderUpdate::default(), "admin-2").is_err());
}

#[test]
fn commercial_status_machine_edges_are_directed() {
    // §7.1 主状态逐边定向断言（含不可逆终态，不适用对称闭包辅助）。
    assert!(ensure_transition(CommercialStatus::Draft, CommercialStatus::Draft).is_ok());
    assert!(ensure_transition(CommercialStatus::Draft, CommercialStatus::PendingReview).is_ok());
    assert!(ensure_transition(CommercialStatus::Draft, CommercialStatus::Voided).is_ok());
    assert!(ensure_transition(CommercialStatus::PendingReview, CommercialStatus::Draft).is_ok());
    assert!(ensure_transition(CommercialStatus::PendingReview, CommercialStatus::Effective).is_ok());
    assert!(ensure_transition(CommercialStatus::Draft, CommercialStatus::Effective).is_err());
    assert!(ensure_transition(CommercialStatus::Effective, CommercialStatus::Draft).is_err());
    assert!(ensure_transition(CommercialStatus::Effective, CommercialStatus::Voided).is_err());
    assert!(ensure_transition(CommercialStatus::Voided, CommercialStatus::Draft).is_err());
    assert!(CommercialStatus::Effective.allowed_next().is_empty());
    assert!(CommercialStatus::Voided.allowed_next().is_empty());
}

#[test]
fn full_approval_flow_and_rejection_flow() {
    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
    // 实物及服务：提交直接进入统一审批，最终通过生效；撤回回到草稿。
    order.start_approval_submission("admin-1").unwrap();
    assert_eq!(order.commercial_status, CommercialStatus::PendingReview);
    assert_eq!(order.review_status, ReviewStatus::InApproval);
    assert!(order.transition_review(ReviewStatus::Rejected, "approver").is_err());
    assert!(order.transition_review(ReviewStatus::PendingProcurementConfirmation, "approver").is_err());

    crate::entity::sales_order::attribution::freeze_fixture(&mut order);
    order
        .transition_review(ReviewStatus::Approved, "approver")
        .and_then(|()| order.approve(Instant::from_unix_secs(1_800_000_000), "approver"))
        .unwrap();
    assert_eq!(order.commercial_status, CommercialStatus::Effective);
    assert_eq!(order.review_status, ReviewStatus::Approved);
    assert_eq!(order.effective_at.unwrap().unix_secs(), 1_800_000_000);

    let mut withdrawn = SalesOrder::new(SalesOrderId::new("o-2"), data(), "admin-1").unwrap();
    withdrawn.start_approval_submission("admin-1").unwrap();
    withdrawn.cancel_approval_submission("admin-1").unwrap();
    assert_eq!(withdrawn.commercial_status, CommercialStatus::Draft);
    assert_eq!(withdrawn.stable.status, withdrawn.commercial_status);
    assert_eq!(withdrawn.review_status, ReviewStatus::NotSubmitted);
    assert!(withdrawn.cancel_approval_submission("admin-1").is_err());
}

#[test]
fn voucher_order_enters_unified_in_approval() {
    let voucher_data = SalesOrderData { business_type: BusinessType::Voucher, ..data() };
    let mut order = SalesOrder::new(SalesOrderId::new("o-3"), voucher_data, "admin-1").unwrap();
    order.start_approval_submission("admin-1").unwrap();
    assert_eq!(order.commercial_status, CommercialStatus::PendingReview);
    assert_eq!(order.review_status, ReviewStatus::InApproval);
    assert!(order.transition_review(ReviewStatus::Rejected, "approver").is_err());
    assert!(order.transition_review(ReviewStatus::PendingSalesLeader, "approver").is_err());
    assert!(order.transition_review(ReviewStatus::PendingOperations, "approver").is_err());

    crate::entity::sales_order::attribution::freeze_fixture(&mut order);
    order
        .transition_review(ReviewStatus::Approved, "approver")
        .and_then(|()| order.approve(Instant::from_unix_secs(1_800_000_000), "approver"))
        .unwrap();
    assert_eq!(order.commercial_status, CommercialStatus::Effective);
    assert_eq!(order.review_status, ReviewStatus::Approved);

    let mut withdrawn = SalesOrder::new(
        SalesOrderId::new("o-4"),
        SalesOrderData { business_type: BusinessType::Voucher, ..data() },
        "admin-1",
    )
    .unwrap();
    withdrawn.start_approval_submission("admin-1").unwrap();
    withdrawn.cancel_approval_submission("admin-1").unwrap();
    assert_eq!(withdrawn.commercial_status, CommercialStatus::Draft);
    assert_eq!(withdrawn.review_status, ReviewStatus::NotSubmitted);
}

#[test]
fn void_rejects_from_non_draft() {
    let mut order = SalesOrder::new(SalesOrderId::new("o-1"), data(), "admin-1").unwrap();
    order.start_approval_submission("admin-1").unwrap();
    assert!(order.void("admin-2").is_err(), "审核中不可作废");
    order.return_to_draft("admin-2").unwrap();
    order.void("admin-2").unwrap();
    assert_eq!(order.commercial_status, CommercialStatus::Voided);
    assert_eq!(order.stable.status, order.commercial_status);
}

#[test]
fn line_new_and_remove() {
    let line = SalesOrderLine::new(
        SalesOrderLineId::new("l-1"),
        SalesOrderId::new("o-1"),
        SalesOrderLineData { line_no: 1 },
    )
    .unwrap();
    assert_eq!(line.line_status, LineStatus::Active);

    let mut line = line;
    line.remove().unwrap();
    assert_eq!(line.line_status, LineStatus::Removed);
    assert!(line.remove().is_ok(), "同态重复移除幂等通过");
    assert!(ensure_transition(LineStatus::Removed, LineStatus::Active).is_err());
}

#[test]
fn line_rejects_zero_line_no() {
    assert!(
        SalesOrderLine::new(
            SalesOrderLineId::new("l-1"),
            SalesOrderId::new("o-1"),
            SalesOrderLineData { line_no: 0 },
        )
        .is_err()
    );
}

#[test]
fn progress_enums_expose_labels() {
    assert_eq!(FulfillmentProgress::PartiallyFulfilled.label(), "部分履约");
    assert_eq!(CollectionProgress::Settled.label(), "已结清");
    assert_eq!(InvoiceProgress::PartiallyInvoiced.label(), "部分开票");
    assert_eq!(CloseStatus::Closeable.label(), "可关闭");
    assert_eq!(ReviewStatus::PendingLowMarginSuperior.label(), "待低毛利上级确认");
    assert_eq!(CommercialStatus::Effective.label(), "已生效");
    assert_eq!(serde_json::to_string(&CommercialStatus::PendingReview).unwrap(), "\"PENDING_REVIEW\"");
}

#[test]
fn sales_owner_is_explicit_and_independent_of_system_actor() {
    let mut data = data();
    data.sales_owner_user_id = "sales-user".into();
    let mut order =
        SalesOrder::new(SalesOrderId::new("explicit-owner"), data.clone(), "system-sync").unwrap();
    assert_eq!(order.sales_owner_user_id, "sales-user");
    assert_eq!(order.stable.created_by, "system-sync");
    order.stable.updated_by = "editor".into();
    assert_eq!(order.sales_owner_user_id, "sales-user");
    data.sales_owner_user_id = " ".into();
    assert!(SalesOrder::new(SalesOrderId::new("missing-owner"), data, "system-sync").is_err());
}

#[test]
fn extra_cost_source_accepts_only_effective_goods_and_keeps_closed_orders() {
    let mut order = SalesOrder::new(SalesOrderId::new("expense-source"), data(), "admin-1").unwrap();
    for business in [BusinessType::GoodsService, BusinessType::Voucher] {
        for status in [
            CommercialStatus::Draft,
            CommercialStatus::PendingReview,
            CommercialStatus::Effective,
            CommercialStatus::Voided,
        ] {
            order.business_type = business;
            order.commercial_status = status;
            assert_eq!(
                order.ensure_extra_cost_source().is_ok(),
                business == BusinessType::GoodsService && status == CommercialStatus::Effective
            );
        }
    }

    order.business_type = BusinessType::GoodsService;
    order.commercial_status = CommercialStatus::Effective;
    order.closed_at = Some(Instant::from_unix_secs(1_800_000_000));
    assert!(order.ensure_extra_cost_source().is_ok());
}

#[test]
fn inquiry_fee_sales_require_effective_goods_and_a_revision_pointer() {
    let mut order = SalesOrder::new(SalesOrderId::new("fee-sales"), data(), "admin-1").unwrap();
    for business in [BusinessType::GoodsService, BusinessType::Voucher] {
        for status in [
            CommercialStatus::Draft,
            CommercialStatus::PendingReview,
            CommercialStatus::Effective,
            CommercialStatus::Voided,
        ] {
            for revision in [None, Some("revision"), Some("")] {
                order.business_type = business;
                order.commercial_status = status;
                order.stable.current_revision_id = revision.map(str::to_string);
                assert_eq!(
                    order.can_receive_inquiry_fees(),
                    business == BusinessType::GoodsService
                        && status == CommercialStatus::Effective
                        && revision.is_some()
                );
            }
        }
    }

    order.business_type = BusinessType::GoodsService;
    order.commercial_status = CommercialStatus::Effective;
    order.closed_at = Some(Instant::from_unix_secs(1_800_000_000));
    assert!(order.can_receive_inquiry_fees());
}

#[test]
fn rejected_orders_keep_content_and_can_edit_resubmit_or_void() {
    for business_type in [BusinessType::GoodsService, BusinessType::Voucher] {
        let mut order = SalesOrder::new(
            SalesOrderId::new("rejected"),
            SalesOrderData { business_type, source_identity_id: Some("inquiry-source".into()), ..data() },
            "creator",
        )
        .unwrap();
        order.start_approval_submission("submitter").unwrap();
        order.reject_approval_submission("approver").unwrap();
        assert_eq!(order.commercial_status, CommercialStatus::Draft);
        assert_eq!(order.stable.status, CommercialStatus::Draft);
        assert_eq!(order.review_status, ReviewStatus::Rejected);
        assert!(!order.review_status.has_active_review_task());
        assert_eq!(order.source_identity_id.as_deref(), Some("inquiry-source"));
        assert!(order.effective_at.is_none());

        order.update(SalesOrderUpdate::default(), "editor").unwrap();
        assert_eq!(order.review_status, ReviewStatus::Rejected);

        let mut abandoned = order.clone();
        abandoned.void("creator").unwrap();
        assert_eq!(abandoned.commercial_status, CommercialStatus::Voided);

        order.start_approval_submission("submitter").unwrap();
        assert_eq!(order.commercial_status, CommercialStatus::PendingReview);
        assert_eq!(order.review_status, ReviewStatus::InApproval);
    }
}

#[test]
fn rejection_requires_current_pending_approval_and_does_not_mutate_other_states() {
    let mut order = SalesOrder::new(SalesOrderId::new("reject-guard"), data(), "creator").unwrap();
    order.base = BaseModel::fake();
    for commercial in [CommercialStatus::Draft, CommercialStatus::Effective, CommercialStatus::Voided] {
        order.commercial_status = commercial;
        order.review_status = ReviewStatus::NotSubmitted;
        let before = order.clone();
        assert!(order.reject_approval_submission("approver").is_err());
        assert_eq!(order, before);
    }

    order.commercial_status = CommercialStatus::PendingReview;
    order.review_status = ReviewStatus::InApproval;
    order.reject_approval_submission("approver").unwrap();
    let before = order.clone();
    assert!(order.reject_approval_submission("approver").is_err());
    assert_eq!(order, before);
}
