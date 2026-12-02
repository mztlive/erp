//! 集成证据政策、原因注册表与受控引用的唯一校验和投影。
use persistence_core::Executor;

use crate::dto::{
    ActionBlockerView, ControlledEvidenceKind, ControlledEvidenceRef, DifferenceReasonCode,
    DirectReconciliationConclusion, EvidencePolicyKey, ReconciliationReasonRegistryView,
    RegisteredReconciliationReasonView, ResolutionEvidencePolicyView, ReviewerSeparation,
};
use crate::entity::integration_ops::{
    DirectConclusion, EvidenceReferenceSet, IntegrationErrorTask, ReconciliationDifference,
    RequiredEvidenceKind, TerminalEvidencePolicy, difference_terminal_policy, error_terminal_policy,
    reconciliation_reason_registry as domain_reason_registry,
};
use crate::ports::evidence::{EvidenceSubject, IntegrationEvidenceAuthority, VerifiedEvidence};
use crate::{Error, Result};

/// 返回错误任务当前固定证据策略视图（规则归领域，此处只做 view 映射）。返回响应视图；策略身份、资金影响与类型要求来自领域策略。
pub fn error_evidence_policy(task: &IntegrationErrorTask) -> ResolutionEvidencePolicyView {
    policy_view(error_terminal_policy(task))
}

/// 返回对账差异当前固定证据策略视图（规则归领域，此处只做 view 映射）。返回响应视图；策略身份、资金影响与类型要求来自领域策略。
pub fn difference_evidence_policy(difference: &ReconciliationDifference) -> ResolutionEvidencePolicyView {
    policy_view(difference_terminal_policy(difference))
}

/// 返回无任务直接对账固定原因注册表视图（注册表归领域，此处只做 view 映射）。返回响应视图；原因、结论与类型要求来自领域注册表。
pub fn reconciliation_reason_registry() -> ReconciliationReasonRegistryView {
    let registry = domain_reason_registry();
    ReconciliationReasonRegistryView {
        reason_registry_id: registry.id.to_string(),
        reason_registry_version: registry.version,
        registered_reasons: registry
            .reasons
            .iter()
            .map(|reason| RegisteredReconciliationReasonView {
                registered_reason_id: reason.id.to_string(),
                registered_reason_version: reason.version,
                conclusion: dto_conclusion(reason.conclusion),
                label: reason.label.to_string(),
                required_evidence_kinds: reason
                    .required
                    .iter()
                    .map(|kind| ControlledEvidenceKind::from(*kind))
                    .collect(),
            })
            .collect(),
    }
}

// 将领域终态证据策略映射为响应视图。
//
// 只做词汇映射，不维护第二份类型要求。
//
// 返回响应视图；岗位分离要求恒为无（领域当前无复核分离规则）。
fn policy_view(policy: TerminalEvidencePolicy) -> ResolutionEvidencePolicyView {
    ResolutionEvidencePolicyView {
        evidence_policy_id: policy.policy_id.to_string(),
        evidence_policy_version: policy.version,
        key: EvidencePolicyKey {
            error_type: policy.error_type,
            funds_impact: policy.funds_impact.as_str().to_string(),
        },
        required_evidence_kinds: policy
            .required
            .iter()
            .map(|kind| ControlledEvidenceKind::from(*kind))
            .collect(),
        reviewer_separation: ReviewerSeparation::None,
    }
}

/// 将受控证据引用投影为领域证据类型集合。返回领域证据类型集合（顺序保留提交顺序，不去重）。
///
/// `refs` 为客户端提交或服务端发现的受控证据引用。
pub fn domain_kinds(refs: &[ControlledEvidenceRef]) -> Vec<RequiredEvidenceKind> {
    refs.iter().map(|evidence| RequiredEvidenceKind::from(evidence.kind)).collect()
}

/// 将领域动作阻断映射为响应视图。返回阻断响应视图；稳定代码与说明来自领域。
pub fn blocker_view(blocker: &crate::entity::integration_ops::ActionBlocker) -> ActionBlockerView {
    ActionBlockerView {
        action: blocker.action.as_str().to_string(),
        code: blocker.code.to_string(),
        message: blocker.message.to_string(),
    }
}

// 将领域终态结论映射为服务 DTO 结论。返回一一对应的服务 DTO 结论。
fn dto_conclusion(conclusion: DirectConclusion) -> DirectReconciliationConclusion {
    match conclusion {
        DirectConclusion::ConfirmNoError => DirectReconciliationConclusion::ConfirmNoError,
        DirectConclusion::ConfirmValidDifference => DirectReconciliationConclusion::ConfirmValidDifference,
    }
}

/// 受控证据类型双向映射对照表（1:1，wire 代码不变；新增类型只改此处）。
///
/// 三处转换（两个 `From` 与结论映射外的类型翻译）由同一表生成，
/// 不再各自手写 5 臂 match。
macro_rules! evidence_kind_table {
    ($($variant:ident),*) => {
        impl From<ControlledEvidenceKind> for RequiredEvidenceKind {
            // 将服务受控证据类型转换为领域证据类型。返回一一对应的领域证据类型。
            fn from(kind: ControlledEvidenceKind) -> Self {
                match kind {
                    $(ControlledEvidenceKind::$variant => Self::$variant,)*
                }
            }
        }

        impl From<RequiredEvidenceKind> for ControlledEvidenceKind {
            // 将领域证据类型转换为服务受控证据类型。返回一一对应的服务受控证据类型。
            fn from(kind: RequiredEvidenceKind) -> Self {
                match kind {
                    $(RequiredEvidenceKind::$variant => Self::$variant,)*
                }
            }
        }
    };
}

evidence_kind_table!(
    ExternalCaseResult,
    BusinessObjectVerification,
    FinancialReconciliation,
    CompensationResult,
    DistinctReview
);

/// 校验任务完成命令引用的策略身份、键与证据类型集合。
///
/// 身份、版本、键一致且提交类型覆盖全部必需类型时成功。策略身份、版本或键不一致时返回 `ConflictError`；必需证据类型未覆盖时返回
/// `BusinessLogicError`。
///
/// `expected` 为当前业务项的固定策略视图。
pub fn ensure_completion_policy(
    submitted_id: &str,
    submitted_version: u64,
    submitted_key: &EvidencePolicyKey,
    submitted_refs: &[ControlledEvidenceRef],
    expected: &ResolutionEvidencePolicyView,
) -> Result<()> {
    if submitted_id != expected.evidence_policy_id
        || submitted_version != expected.evidence_policy_version
        || submitted_key != &expected.key
    {
        return Err(Error::ConflictError(
            crate::error::messages::evidence::SUBMITTED_ID_EXPECTED_EVIDENCE_POLICY_ID_CONFLICT.to_string(),
        ));
    }

    kinds_subset(
        &domain_kinds(submitted_refs),
        &expected
            .required_evidence_kinds
            .iter()
            .map(|kind| RequiredEvidenceKind::from(*kind))
            .collect::<Vec<_>>(),
    )
}

/// 校验直接对账原因注册表身份、原因、结论与所需证据类型。
///
/// 注册原因与结论映射归领域，此处只做请求校验与错误映射。
///
/// 注册表、原因、结论与证据类型一致时成功。注册表身份或版本变化时返回 `ConflictError`；原因未注册、原因 ID 与代码不一致或结论不一致时返回
/// `ValidationError`；必需证据类型未覆盖时返回 `BusinessLogicError`。
pub fn ensure_direct_reason(
    registry_id: &str,
    registry_version: u64,
    registered_reason_id: &str,
    reason_code: DifferenceReasonCode,
    conclusion: DirectReconciliationConclusion,
    evidence_refs: &[ControlledEvidenceRef],
) -> Result<()> {
    let registry = domain_reason_registry();
    if registry_id != registry.id || registry_version != registry.version {
        return Err(Error::ConflictError(crate::error::messages::evidence::REASON_CHANGED.to_string()));
    }

    if registered_reason_id != reason_code.as_str() {
        return Err(Error::ValidationError(
            crate::error::messages::evidence::ENSURE_DIRECT_REASON_REASON_MISMATCH.to_string(),
        ));
    }
    let reason = registry.find(registered_reason_id).ok_or_else(|| {
        Error::ValidationError(crate::error::messages::evidence::REASON_NOT_REGISTERED.to_string())
    })?;
    if dto_conclusion(reason.conclusion) != conclusion {
        return Err(Error::ValidationError(crate::error::messages::evidence::REASON_MISMATCH.to_string()));
    }

    kinds_subset(&domain_kinds(evidence_refs), reason.required)
}

// 校验已提交证据类型覆盖全部必需类型（纯集合逻辑，类型要求归领域）。
//
// 全覆盖返回 `Ok(())`，否则返回业务错误。存在未覆盖的必需类型时返回 `BusinessLogicError`。
fn kinds_subset(submitted: &[RequiredEvidenceKind], required: &[RequiredEvidenceKind]) -> Result<()> {
    if required.iter().all(|kind| submitted.contains(kind)) {
        return Ok(());
    }
    Err(Error::BusinessLogicError(crate::error::messages::evidence::KINDS_SUBSET_BLOCKED.to_string()))
}

/// 提交决定或补证前，在调用方执行器上按请求顺序逐条重验受控引用。
/// 拒绝空证据集合或不可验证引用；成功时返回原顺序的已验证证据及其可持久化引用。
pub async fn verify_evidence_refs(
    authority: &dyn IntegrationEvidenceAuthority,
    subject: &EvidenceSubject,
    refs: &[ControlledEvidenceRef],
    actor_id: &str,
    executor: &mut dyn Executor,
) -> Result<Vec<VerifiedEvidence>> {
    if refs.is_empty() {
        return Err(Error::ValidationError(crate::error::messages::evidence::REFS_INVALID.to_string()));
    }

    let mut verified = Vec::with_capacity(refs.len());
    for evidence in refs {
        verified.push(authority.verify_evidence(subject, evidence, actor_id, executor).await?);
    }
    Ok(verified)
}

/// 从验证结果派生单一稳定证据引用；多条以分号连接。
///
/// 返回领域证据集合的 wire 编码。领域证据集合构造失败时经 [`evidence_reference_grammar`] 返回 `ValidationError`。
///
/// `verified` 为已验证证据。
pub fn verified_reference(verified: &[VerifiedEvidence]) -> Result<String> {
    evidence_reference_grammar(EvidenceReferenceSet::try_from_canonical(
        verified.iter().map(|evidence| evidence.canonical_reference.clone()),
    ))
    .map(EvidenceReferenceSet::into_wire)
}

/// 把领域证据 grammar 错误映射为既有 HTTP 400 校验错误。
///
/// 不重复实现 grammar；仅保留 wire 错误类别。
///
/// 返回领域值。非法 grammar、空集合或超过 512 字节时返回 [`Error::ValidationError`]。
pub fn evidence_reference_grammar<T>(result: erp_core::Result<T>) -> Result<T> {
    result.map_err(|error| Error::ValidationError(error.to_string()))
}
#[cfg(test)]
mod tests {
    use super::{
        ensure_completion_policy, ensure_direct_reason, error_evidence_policy, reconciliation_reason_registry,
    };
    use crate::dto::{
        ControlledEvidenceKind, ControlledEvidenceRef, DifferenceReasonCode, DirectReconciliationConclusion,
    };
    use crate::entity::integration_ops::{ErrorClass, IntegrationErrorTask, IntegrationErrorTaskId};

    fn task() -> IntegrationErrorTask {
        IntegrationErrorTask::with_derived_owner_role(
            IntegrationErrorTaskId::new("task-1"),
            Some(erp_core::ids::InboxMessageId::new("message-1")),
            None,
            ErrorClass::ResultUnknown,
            "user-1".to_string(),
            "org-ops".to_string(),
        )
        .unwrap()
    }

    fn evidence(kind: ControlledEvidenceKind) -> ControlledEvidenceRef {
        ControlledEvidenceRef {
            kind,
            record_id: "inbox_message:message-1".to_string(),
            label: "result".to_string(),
        }
    }

    #[test]
    fn completion_policy_requires_exact_identity_key_and_kinds() {
        let expected = error_evidence_policy(&task());
        ensure_completion_policy(
            &expected.evidence_policy_id,
            expected.evidence_policy_version,
            &expected.key,
            &[evidence(ControlledEvidenceKind::ExternalCaseResult)],
            &expected,
        )
        .unwrap();

        assert!(
            ensure_completion_policy(
                "stale",
                expected.evidence_policy_version,
                &expected.key,
                &[evidence(ControlledEvidenceKind::ExternalCaseResult)],
                &expected,
            )
            .is_err()
        );
    }

    #[test]
    fn direct_reason_registry_binds_reason_to_conclusion_and_evidence() {
        let registry = reconciliation_reason_registry();
        let evidence = ControlledEvidenceRef {
            kind: ControlledEvidenceKind::BusinessObjectVerification,
            record_id: "mall_order_fact:fact-1".to_string(),
            label: "attributed".to_string(),
        };

        ensure_direct_reason(
            &registry.reason_registry_id,
            registry.reason_registry_version,
            "SOURCE_CORRECTED_AND_REATTRIBUTED",
            DifferenceReasonCode::SourceCorrectedAndReattributed,
            DirectReconciliationConclusion::ConfirmValidDifference,
            std::slice::from_ref(&evidence),
        )
        .unwrap();

        assert!(
            ensure_direct_reason(
                &registry.reason_registry_id,
                registry.reason_registry_version,
                "SOURCE_CORRECTED_AND_REATTRIBUTED",
                DifferenceReasonCode::SourceCorrectedAndReattributed,
                DirectReconciliationConclusion::ConfirmNoError,
                &[evidence],
            )
            .is_err()
        );
    }
}

#[cfg(test)]
mod authority_sequence_tests {
    use std::sync::Mutex;

    use persistence_core::{Executor, ReadExecutor as TestExecutor};

    use super::verify_evidence_refs;
    use crate::Error;
    use crate::dto::{ControlledEvidenceKind, ControlledEvidenceRef};
    use crate::entity::integration_ops::CanonicalEvidenceReference;
    use crate::ports::evidence::{
        EvidenceFuture, EvidenceSubject, IntegrationEvidenceAuthority, OriginalResultFact, VerifiedEvidence,
    };
    #[derive(Default)]
    struct RecordingAuthority {
        calls: Mutex<Vec<(String, usize)>>,
        fail: Option<&'static str>,
    }
    impl IntegrationEvidenceAuthority for RecordingAuthority {
        fn query_original<'a>(
            &'a self,
            _: &'a EvidenceSubject,
            _: &'a mut dyn Executor,
        ) -> EvidenceFuture<'a, OriginalResultFact> {
            Box::pin(async { Err(Error::Internal("unexpected query".into())) })
        }
        fn replay_original<'a>(
            &'a self,
            _: &'a EvidenceSubject,
            _: &'a mut dyn Executor,
        ) -> EvidenceFuture<'a, String> {
            Box::pin(async { Err(Error::Internal("unexpected replay".into())) })
        }
        fn verify_reattribution<'a>(
            &'a self,
            _: &'a EvidenceSubject,
            _: &'a mut dyn Executor,
        ) -> EvidenceFuture<'a, String> {
            Box::pin(async { Err(Error::Internal("unexpected reattribution".into())) })
        }
        fn discover_evidence<'a>(
            &'a self,
            _: &'a EvidenceSubject,
            _: &'a mut dyn Executor,
        ) -> EvidenceFuture<'a, Vec<ControlledEvidenceRef>> {
            Box::pin(async { Err(Error::Internal("unexpected discover".into())) })
        }
        fn verify_evidence<'a>(
            &'a self,
            _: &'a EvidenceSubject,
            evidence: &'a ControlledEvidenceRef,
            _: &'a str,
            executor: &'a mut dyn Executor,
        ) -> EvidenceFuture<'a, VerifiedEvidence> {
            Box::pin(async move {
                self.calls
                    .lock()
                    .unwrap()
                    .push((evidence.record_id.clone(), executor as *mut dyn Executor as *mut () as usize));
                if self.fail == Some(evidence.record_id.as_str()) {
                    return Err(Error::BusinessLogicError(evidence.record_id.clone()));
                }
                Ok(VerifiedEvidence {
                    reference: evidence.clone(),
                    canonical_reference: CanonicalEvidenceReference::verified(
                        "inbox_message",
                        &evidence.record_id,
                        Some(1),
                        "processed",
                    )?,
                })
            })
        }
    }
    fn subject() -> EvidenceSubject {
        EvidenceSubject {
            item_id: "task".into(),
            message_id: None,
            business_object_type: None,
            business_object_id: None,
            fact_references: vec![],
        }
    }
    fn refs() -> Vec<ControlledEvidenceRef> {
        ["first", "second", "third"]
            .into_iter()
            .map(|id| ControlledEvidenceRef {
                kind: ControlledEvidenceKind::ExternalCaseResult,
                record_id: id.into(),
                label: id.into(),
            })
            .collect()
    }
    #[tokio::test]
    async fn evidence_verification_keeps_request_order_and_executor() {
        let authority = RecordingAuthority::default();
        let mut executor = TestExecutor::default();
        let id = &mut executor as *mut TestExecutor as usize;

        let verified =
            verify_evidence_refs(&authority, &subject(), &refs(), "actor", &mut executor).await.unwrap();
        assert_eq!(
            verified.iter().map(|e| e.reference.record_id.as_str()).collect::<Vec<_>>(),
            ["first", "second", "third"]
        );
        assert_eq!(
            *authority.calls.lock().unwrap(),
            [("first".into(), id), ("second".into(), id), ("third".into(), id)]
        );
    }
    #[tokio::test]
    async fn evidence_verification_preserves_first_error_and_stops() {
        let authority = RecordingAuthority { fail: Some("second"), ..Default::default() };
        let mut executor = TestExecutor::default();
        let result = verify_evidence_refs(&authority, &subject(), &refs(), "actor", &mut executor).await;
        assert!(matches!(result,Err(Error::BusinessLogicError(message)) if message=="second"));
        assert_eq!(
            authority.calls.lock().unwrap().iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            ["first", "second"]
        );
    }
    #[tokio::test]
    async fn empty_evidence_is_rejected_before_authority_reads() {
        let authority = RecordingAuthority::default();
        let mut executor = TestExecutor::default();
        let result = verify_evidence_refs(&authority, &subject(), &[], "actor", &mut executor).await;
        assert!(matches!(result,Err(Error::ValidationError(message)) if message=="必须提供受控证据引用"));
        assert!(authority.calls.lock().unwrap().is_empty());
    }
}
