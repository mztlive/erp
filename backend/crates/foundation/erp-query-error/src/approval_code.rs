use application_core::ErrorClass;

/// 合同冻结的结构化审批错误码。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    ResourceAuthorizationNotReady,
    ApprovalPolicyNotRegistered,
    ApprovalProcessNotConfigured,
    ApprovalDraftSourceNotAvailable,
    ApprovalDefinitionNotDraft,
    ApprovalDefinitionVersionConflict,
    ApprovalDefinitionInvalid,
    ApprovalDefinitionBindingCorrupted,
    ApprovalAlreadyStarted,
    ApprovalTaskNotOpen,
    ApprovalTaskNotAssignedToActor,
    ApprovalTaskVersionConflict,
    ApprovalInstanceVersionConflict,
    ApprovalExecutionVersionConflict,
    ApprovalSubjectVersionConflict,
    ApprovalRejectReasonRequired,
    ApprovalInstanceBlocked,
    ApprovalResumeNotAllowedForBlocker,
    ApprovalCurrentApproverNotRecovered,
    ApprovalBlockedCancelNotAllowed,
    ApprovalGenericWorkItemMutationForbidden,
    ApprovalIdempotencyPayloadConflict,
}

impl ErrorCode {
    /// 审批合同冻结的全部结构化错误码。
    pub const ALL: [Self; 22] = [
        Self::ResourceAuthorizationNotReady,
        Self::ApprovalPolicyNotRegistered,
        Self::ApprovalProcessNotConfigured,
        Self::ApprovalDraftSourceNotAvailable,
        Self::ApprovalDefinitionNotDraft,
        Self::ApprovalDefinitionVersionConflict,
        Self::ApprovalDefinitionInvalid,
        Self::ApprovalDefinitionBindingCorrupted,
        Self::ApprovalAlreadyStarted,
        Self::ApprovalTaskNotOpen,
        Self::ApprovalTaskNotAssignedToActor,
        Self::ApprovalTaskVersionConflict,
        Self::ApprovalInstanceVersionConflict,
        Self::ApprovalExecutionVersionConflict,
        Self::ApprovalSubjectVersionConflict,
        Self::ApprovalRejectReasonRequired,
        Self::ApprovalInstanceBlocked,
        Self::ApprovalResumeNotAllowedForBlocker,
        Self::ApprovalCurrentApproverNotRecovered,
        Self::ApprovalBlockedCancelNotAllowed,
        Self::ApprovalGenericWorkItemMutationForbidden,
        Self::ApprovalIdempotencyPayloadConflict,
    ];

    /// 取得机器可读的稳定码。
    /// 返回合同冻结的大写稳定码。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ResourceAuthorizationNotReady => "RESOURCE_AUTHORIZATION_NOT_READY",
            Self::ApprovalPolicyNotRegistered => "APPROVAL_POLICY_NOT_REGISTERED",
            Self::ApprovalProcessNotConfigured => "APPROVAL_PROCESS_NOT_CONFIGURED",
            Self::ApprovalDraftSourceNotAvailable => "APPROVAL_DRAFT_SOURCE_NOT_AVAILABLE",
            Self::ApprovalDefinitionNotDraft => "APPROVAL_DEFINITION_NOT_DRAFT",
            Self::ApprovalDefinitionVersionConflict => "APPROVAL_DEFINITION_VERSION_CONFLICT",
            Self::ApprovalDefinitionInvalid => "APPROVAL_DEFINITION_INVALID",
            Self::ApprovalDefinitionBindingCorrupted => "APPROVAL_DEFINITION_BINDING_CORRUPTED",
            Self::ApprovalAlreadyStarted => "APPROVAL_ALREADY_STARTED",
            Self::ApprovalTaskNotOpen => "APPROVAL_TASK_NOT_OPEN",
            Self::ApprovalTaskNotAssignedToActor => "APPROVAL_TASK_NOT_ASSIGNED_TO_ACTOR",
            Self::ApprovalTaskVersionConflict => "APPROVAL_TASK_VERSION_CONFLICT",
            Self::ApprovalInstanceVersionConflict => "APPROVAL_INSTANCE_VERSION_CONFLICT",
            Self::ApprovalExecutionVersionConflict => "APPROVAL_EXECUTION_VERSION_CONFLICT",
            Self::ApprovalSubjectVersionConflict => "APPROVAL_SUBJECT_VERSION_CONFLICT",
            Self::ApprovalRejectReasonRequired => "APPROVAL_REJECT_REASON_REQUIRED",
            Self::ApprovalInstanceBlocked => "APPROVAL_INSTANCE_BLOCKED",
            Self::ApprovalResumeNotAllowedForBlocker => "APPROVAL_RESUME_NOT_ALLOWED_FOR_BLOCKER",
            Self::ApprovalCurrentApproverNotRecovered => "APPROVAL_CURRENT_APPROVER_NOT_RECOVERED",
            Self::ApprovalBlockedCancelNotAllowed => "APPROVAL_BLOCKED_CANCEL_NOT_ALLOWED",
            Self::ApprovalGenericWorkItemMutationForbidden => "APPROVAL_GENERIC_WORK_ITEM_MUTATION_FORBIDDEN",
            Self::ApprovalIdempotencyPayloadConflict => "APPROVAL_IDEMPOTENCY_PAYLOAD_CONFLICT",
        }
    }

    /// 返回不依赖 HTTP 的服务错误分类。
    /// 未登记策略为内部错误，审批人未指派为禁止，定义无效或缺少驳回原因为业务规则，其余为冲突。
    pub const fn class(self) -> ErrorClass {
        match self {
            Self::ApprovalPolicyNotRegistered => ErrorClass::Internal,
            Self::ApprovalTaskNotAssignedToActor => ErrorClass::Forbidden,
            Self::ApprovalDefinitionInvalid | Self::ApprovalRejectReasonRequired => ErrorClass::BusinessRule,
            _ => ErrorClass::Conflict,
        }
    }

    /// 返回冲突后刷新并重试是否安全。
    /// 定义、任务、实例、执行或主体版本冲突时返回 `true`，其余稳定码返回 `false`。
    pub const fn retryable(self) -> bool {
        matches!(
            self,
            Self::ResourceAuthorizationNotReady
                | Self::ApprovalDefinitionVersionConflict
                | Self::ApprovalTaskVersionConflict
                | Self::ApprovalInstanceVersionConflict
                | Self::ApprovalExecutionVersionConflict
                | Self::ApprovalSubjectVersionConflict
        )
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
