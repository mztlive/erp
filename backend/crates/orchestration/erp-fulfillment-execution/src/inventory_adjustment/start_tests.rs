use bpm::ids::{ApprovalCommandReceiptId, ApprovalNodeExecutionId, ApprovalProcessInstanceId};
use bpm::model::{ApprovalCommandReceipt, ApprovalNodeExecution, NewNodeExecution, ParticipantId, Timestamp};
use erp_core::common::time::Instant;
use erp_inventory::{
    AdjustmentReasonType, ExpectedStockBalanceVersion, MovementDirection, StockAdjustmentLineUpdateInput,
    SubmitStockAdjustmentRequest,
};
use erp_workflow::entity::approval_integration::ApprovalNotificationEventKind;
use erp_workflow::repository::bpm::ApprovalInstanceListProjection;
use erp_workflow::service::approval::execution::idempotency::ReceiptBranch;

use super::mapping::{
    is_supported_start_receipt_identity, stock_adjustment_start_identity, stock_adjustment_start_scopes,
};
use super::persist::validate_start_notification_identities;

fn execution() -> ApprovalNodeExecution {
    ApprovalNodeExecution::new_active(NewNodeExecution {
        id: ApprovalNodeExecutionId::new("e1"),
        process_instance_id: ApprovalProcessInstanceId::new("inst-1"),
        node_key: "n1".into(),
        node_name: "仓储复核".into(),
        round_no: 1,
        execution_no: 1,
        assignment_source: bpm::model::types::ApprovalExecutionAssignmentSource::Definition,
        replaces_execution_id: None,
        assignee_participant_id: ParticipantId::new("u1").unwrap(),
        assignee_name_snapshot: "张三".into(),
        at: Timestamp::from_unix_secs(10).unwrap(),
    })
    .expect("入口执行夹具")
}

fn submit_request() -> SubmitStockAdjustmentRequest {
    SubmitStockAdjustmentRequest {
        resubmission_reason: None,
        expected_version: 7,
        expected_subject_version: 2,
        reason_type: AdjustmentReasonType::StockGain,
        lines: vec![
            StockAdjustmentLineUpdateInput {
                line_id: "line-b".to_string(),
                quantity: "2.500".to_string(),
                direction: Some(MovementDirection::Increase),
            },
            StockAdjustmentLineUpdateInput {
                line_id: "line-a".to_string(),
                quantity: "1".to_string(),
                direction: None,
            },
        ],
        balances: vec![
            ExpectedStockBalanceVersion { balance_id: "balance-b".to_string(), expected_version: 11 },
            ExpectedStockBalanceVersion { balance_id: "balance-a".to_string(), expected_version: 9 },
        ],
        note: " 盘点 NULL\u{1f}备注 ".to_string(),
        occurred_at: 42,
        idempotency_key: "submit-1".to_string(),
    }
}

// 列表投影必须来自入口执行，不得推断未知审批人。
#[test]
fn list_projection_copies_entry_assignee() {
    let projection =
        ApprovalInstanceListProjection::from_entry_execution(&execution(), Instant::from_unix_secs(10));
    assert_eq!(projection.current_node_key.as_deref(), Some("n1"));
    assert_eq!(projection.current_assignee_participant_id.as_deref(), Some("u1"));
    assert_eq!(projection.current_assignee_name.as_deref(), Some("张三"));
    assert_eq!(projection.last_status_changed_at, Some(10));
}

// V3 拒绝任何旧格式 scope 或摘要降级回放。
#[test]
fn stock_start_identity_rejects_non_v3_receipts() {
    let req = submit_request();
    let identity = stock_adjustment_start_identity("adj-1", &req, "actor", "def-1", 3).unwrap();
    let current = ApprovalCommandReceipt::new(
        ApprovalCommandReceiptId::new("receipt-1"),
        identity.current(),
        "instance-1",
        Timestamp::from_unix_secs(10).unwrap(),
    )
    .unwrap();
    assert!(matches!(identity.classify(Some(&current)), ReceiptBranch::SamePayload(_)));

    let mut non_v3 = current.clone();
    non_v3.scope_id = "stock_adjustment\u{1f}STOCK_ADJUSTMENT\u{1f}adj-1\u{1f}2".to_string();
    assert_eq!(identity.classify(Some(&non_v3)), ReceiptBranch::PayloadConflict);

    let mut downgraded = current;
    downgraded.payload_digest = format!("v1:{}", "0".repeat(64));
    assert_eq!(identity.classify(Some(&downgraded)), ReceiptBranch::PayloadConflict);
}

// V3 身份规范化明细数量与顺序，并保持库存余额版本的签署约束。
#[test]
fn stock_start_identity_normalizes_order_and_signs_balance_version() {
    let req = submit_request();
    let identity = stock_adjustment_start_identity("adj-1", &req, "actor", "def-1", 3).unwrap();
    let receipt = ApprovalCommandReceipt::new(
        ApprovalCommandReceiptId::new("receipt-1"),
        identity.current(),
        "instance-1",
        Timestamp::from_unix_secs(10).unwrap(),
    )
    .unwrap();

    let mut equivalent = req.clone();
    equivalent.lines.reverse();
    equivalent.balances.reverse();
    equivalent.lines[0].line_id = " line-a ".to_string();
    equivalent.lines[0].quantity = "1.000".to_string();
    let normalized = stock_adjustment_start_identity("adj-1", &equivalent, "actor", "def-1", 3).unwrap();
    assert!(matches!(normalized.classify(Some(&receipt)), ReceiptBranch::SamePayload(_)));

    equivalent.balances[0].expected_version += 1;
    let changed = stock_adjustment_start_identity("adj-1", &equivalent, "actor", "def-1", 3).unwrap();
    assert_eq!(changed.classify(Some(&receipt)), ReceiptBranch::PayloadConflict);
}

// 重提说明必须绑定启动身份，并禁止降级匹配未包含说明的历史收据。
#[test]
fn stock_resubmission_identity_binds_reason_without_legacy_fallback() {
    let mut req = submit_request();
    req.resubmission_reason = Some(" 已核实盘点数量 ".into());
    let identity = stock_adjustment_start_identity("adj-1", &req, "actor", "def-1", 3).unwrap();
    let receipt = ApprovalCommandReceipt::new(
        ApprovalCommandReceiptId::new("receipt-1"),
        identity.current(),
        "instance-1",
        Timestamp::from_unix_secs(10).unwrap(),
    )
    .unwrap();

    req.resubmission_reason = Some("已核实盘点数量".into());
    let normalized = stock_adjustment_start_identity("adj-1", &req, "actor", "def-1", 3).unwrap();
    assert!(matches!(normalized.classify(Some(&receipt)), ReceiptBranch::SamePayload(_)));
    for reason in [None, Some("调整盘点数量".into())] {
        req.resubmission_reason = reason;
        let changed = stock_adjustment_start_identity("adj-1", &req, "actor", "def-1", 3).unwrap();
        assert_eq!(changed.classify(Some(&receipt)), ReceiptBranch::PayloadConflict);
    }

    let scopes = stock_adjustment_start_scopes("adj-1", req.expected_subject_version).unwrap();
    let mut legacy = receipt.clone();
    legacy.scope_id = scopes[0].clone();
    legacy.payload_digest = format!("v1:{}", "0".repeat(64));
    assert_eq!(identity.classify(Some(&legacy)), ReceiptBranch::PayloadConflict);
}

// 规范化启动身份时明细数量解析失败必须停止，不能生成可回放身份。
#[test]
fn stock_start_identity_rejects_invalid_line_quantity() {
    let mut req = submit_request();
    req.lines[0].quantity = "invalid".to_string();
    let result = stock_adjustment_start_identity("adj-1", &req, "actor", "def-1", 3);
    assert!(matches!(result, Err(crate::Error::ValidationError(_))));
}

// Unknown-result 查询只接受当前 V3 作用域与 `v3:` 摘要。
#[test]
fn submit_result_receipt_digest_shape_is_fail_closed() {
    let digest = "06ca7d6d37aac050a5168f4aa2815e2e40b2c2569530f19ba7e555fd5256683b";
    let scopes = vec!["v3-scope".to_string()];
    assert!(is_supported_start_receipt_identity("v3-scope", &format!("v3:{digest}"), &scopes));
    assert!(!is_supported_start_receipt_identity("v3-scope", &format!("v1:{digest}"), &scopes));
    assert!(!is_supported_start_receipt_identity("v3-scope", digest, &scopes));
    assert!(!is_supported_start_receipt_identity("other-scope", &format!("v3:{digest}"), &scopes));
    assert!(!is_supported_start_receipt_identity("v3-scope", &format!("v3:{}", "G".repeat(64)), &scopes));
    assert!(!is_supported_start_receipt_identity(
        "v3-scope",
        &format!("v3:{digest}"),
        &["v3-scope".to_string(), "legacy-scope".to_string()],
    ));
}

// 启动计划只允许精确一条 Started 和一条 Entered 通知。
#[test]
fn start_notifications_reject_missing_duplicate_or_extra_intents() {
    let valid = vec![
        (ApprovalNotificationEventKind::Started, "started:instance-1".to_string()),
        (ApprovalNotificationEventKind::Entered, "entered:execution-1".to_string()),
    ];
    assert!(validate_start_notification_identities(&valid, "instance-1", "execution-1").is_ok());

    assert!(validate_start_notification_identities(&valid[..1], "instance-1", "execution-1").is_err());
    assert!(
        validate_start_notification_identities(
            &[valid[0].clone(), valid[0].clone()],
            "instance-1",
            "execution-1"
        )
        .is_err()
    );

    let mut extra = valid.clone();
    extra.push((ApprovalNotificationEventKind::Completed, "completed:instance-1".to_string()));
    assert!(validate_start_notification_identities(&extra, "instance-1", "execution-1").is_err());
}
