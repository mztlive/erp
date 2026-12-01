import type { WorkspaceSearchOptions } from "@/lib/workspace-search"
/**
 * 通用审批区的前端稳定合同。
 *
 * 页面只消费服务端投影与 `allowed_actions` / `recovery_options`，
 * 不得根据单据状态、角色名或 BPM 内部事件推导责任、下一节点或恢复动作。
 */

/** 单据或实例上由服务端授权的动作。 */
export type ApprovalAllowedAction =
    | "APPROVE"
    | "REJECT"
    | "OPEN_DOCUMENT"
    | "VIEW"
    | "SUBMIT"
    | "CANCEL"
    | "CANCEL_APPROVAL"
    | "UPGRADE_BINDING"
    | "RESUME_CURRENT_APPROVER"
    | "CANCEL_BLOCKED_APPROVAL"

/** 受阻实例的唯一合法恢复动作。 */
export type RecoveryOption = "RESUME_CURRENT_APPROVER" | "CANCEL_BLOCKED"

/** 实例状态。付款申请驳回结束本次审批，其它单据沿用重新审批政策。 */
export type ApprovalInstanceStatus =
    | "RUNNING"
    | "APPROVED"
    | "REJECTED"
    | "CANCELLED"
    | "BLOCKED"

/** 决定值。 */
export type ApprovalDecision = "APPROVE" | "REJECT"

/** 命令结果类别。 */
export type ApprovalCommandOutcome = "APPLIED" | "BLOCKED" | "IDEMPOTENT_REPLAY"

/** 实例列表固定视图。 */
export type ApprovalInstanceListView =
    | "mine"
    | "started"
    | "managed"
    | "blocked"

/** 决定请求只允许这五个字段。 */
export const DECISION_REQUEST_KEYS = [
    "work_item_id",
    "decision",
    "reason",
    "expected_task_version",
    "idempotency_key",
] as const

/** 决定 HTTP 请求体。 */
export type SubmitDecisionRequest = Readonly<{
    work_item_id: string
    decision: ApprovalDecision
    reason?: string | null
    expected_task_version: string
    idempotency_key: string
}>

/** 恢复当前审批人请求。不得带目标用户或恢复动作枚举。 */
export type ResumeApproverRequest = Readonly<{
    expected_instance_version: string
    expected_execution_version: string
    expected_assignment_version: string
    expected_closed_task_version?: string | null
    idempotency_key: string
}>

/** 受阻取消请求。blocker 由服务端推导。 */
export type CancelBlockedRequest = Readonly<{
    reason: string
    expected_instance_version: string
    expected_execution_version: string
    expected_task_version?: string | null
    idempotency_key: string
}>

/** 升级未提交绑定请求。不得提交定义 ID。 */
export type UpgradeBindingRequest = Readonly<{
    reason: string
    expected_document_version: string
    expected_approval_binding_version: string
    idempotency_key: string
}>

/** 审批绑定升级结果类别。 */
export type UpgradeBindingOutcome = "APPLIED" | "REPLAY"

/** 后端返回的升级后冻结绑定。 */
export type UpgradeBindingViewDto = Readonly<{
    approval_process_definition_id: string
    approval_definition_version: number
    approval_binding_version: string
    approval_definition_bound_at: number
}>

/** 可重试绑定升级命令的专用响应，不得伪装成审批实例视图。 */
export type UpgradeBindingResultViewDto = Readonly<{
    document_type: string
    document_id: string
    original_business_object_version: string
    new_binding: UpgradeBindingViewDto
    action_id: string
    outcome: UpgradeBindingOutcome
}>

/** 页面消费的不可变绑定升级结果。 */
export type UpgradeBindingResultView = Readonly<{
    documentType: string
    documentId: string
    originalBusinessObjectVersion: string
    newBinding: Readonly<{
        approvalProcessDefinitionId: string
        approvalDefinitionVersion: number
        approvalBindingVersion: string
        approvalDefinitionBoundAt: number
    }>
    actionId: string
    outcome: UpgradeBindingOutcome
}>

/** 业务撤回请求。走单据资源接口。 */
export type CancelApprovalRequest = Readonly<{
    reason: string
    expected_instance_version: string
    expected_execution_version: string
    expected_task_version?: string | null
    idempotency_key: string
}>

/** 下一开放任务摘要。 */
export type OpenTaskSummaryDto = Readonly<{
    work_item_id: string
    task_version: string
    owner_user_id: string
}>

/** 审批运行命令的统一响应。 */
export type ApprovalCommandViewDto = Readonly<{
    instance_id: string
    instance_status: string
    current_round_no: number
    current_node_key?: string | null
    current_node_name?: string | null
    current_assignee_participant_id?: string | null
    current_assignee_name?: string | null
    subject_status?: string | null
    latest_rejection_reason?: string | null
    next_open_task?: OpenTaskSummaryDto | null
    outcome: ApprovalCommandOutcome
}>

/** 定义节点只读摘要。 */
export type ApprovalDefinitionNodeDto = Readonly<{
    assignee_source?: string | null
    key: string
    name: string
    assignee_name?: string | null
}>

/** 绑定定义只读摘要。 */
export type ApprovalDefinitionBindingDto = Readonly<{
    id: string
    name: string
    version: number
    nodes: readonly ApprovalDefinitionNodeDto[]
    published_version?: number | null
    published_name?: string | null
    published_nodes?: readonly ApprovalDefinitionNodeDto[] | null
    binding_version?: string | number | null
    document_version?: string | number | null
}>

/** 运行实例只读摘要。 */
export type ApprovalRuntimeInstanceDto = Readonly<{
    id: string
    status: string
    current_round_no: number
    current_node?: string | null
    current_node_name?: string | null
    current_assignee?: string | null
    current_assignee_name?: string | null
    latest_rejection?: string | null
    latest_rejection_by?: string | null
    latest_rejection_by_name?: string | null
    subject_version?: string | number | null
    instance_version?: string | number | null
    current_execution_id?: string | null
    /** 新版单据审批投影字段；保留 execution_version 兼容既有接口。 */
    current_execution_version?: string | number | null
    execution_version?: string | number | null
    current_task_id?: string | null
    current_task_version?: string | number | null
    assignment_version?: string | number | null
    process_name?: string | null
    process_version?: string | number | null
    blocker_code?: string | null
    blocker_message?: string | null
    started_by?: string | null
}>

/** 有界历史项。 */
export type ApprovalHistoryItemDto = Readonly<{
    execution_id: string
    round_no: number
    execution_no?: number | null
    node_key: string
    node_name?: string | null
    result: string
    assignee_name?: string | null
    decided_by?: string | null
    decision_reason?: string | null
    decided_at?: number | null
}>

/** 历史分页。 */
export type ApprovalHistoryPageDto = Readonly<{
    observed_instance_version?: string | null
    items: readonly ApprovalHistoryItemDto[]
    next_cursor?: string | null
    has_more: boolean
    route?: ApprovalRouteDto | null
}>

/** 本次审批的完整冻结路线，由服务端确定各节点状态。 */
export type ApprovalRouteDto = Readonly<{
    round_no: number
    nodes: readonly Readonly<{
        node_key: string
        node_name: string
        assignee_name: string
        result: string
        skip_reason?: string | null
        execution?: ApprovalHistoryItemDto | null
    }>[]
}>

export type ApprovalRoute = Readonly<{
    roundNo: number
    nodes: readonly Readonly<{
        key: string
        name: string
        assigneeName: string
        result: string
        skipReason?: string
        execution?: ApprovalHistoryItem
    }>[]
}>

export const mapApprovalRouteDto = (dto: ApprovalRouteDto): ApprovalRoute => ({
    roundNo: dto.round_no,
    nodes: dto.nodes.map((node) => ({
        key: node.node_key,
        name: node.node_name,
        assigneeName: node.assignee_name,
        result: node.result,
        skipReason: optionalText(node.skip_reason),
        execution: node.execution
            ? mapHistoryItemDto(node.execution)
            : undefined,
    })),
})

/** 单据详情返回的统一只读审批结构。 */
export type DocumentApprovalViewDto = Readonly<{
    requirement: string
    definition?: ApprovalDefinitionBindingDto | null
    instance?: ApprovalRuntimeInstanceDto | null
    recent_history?: readonly ApprovalHistoryItemDto[] | null
    history_page?: ApprovalHistoryPageDto | null
    allowed_actions: readonly string[]
}>

/** 实例列表行。 */
export type ApprovalDocumentSummaryDto = Readonly<{
    root_business_object_id?: string | null
    counterparty_label?: string | null
    impact_summary?: string | null
    list_summary: string
    summary_sections: readonly Readonly<{
        label: string
        value: string
        numeric?: boolean
        object_id?: string | null
    }>[]
    brief_lines: readonly Readonly<{
        title: string
        quantity?: string | null
        due_label?: string | null
    }>[]
    brief_more_count: number
}>

export type ApprovalDocumentSummary = Readonly<{
    rootBusinessObjectId?: string
    counterpartyName?: string
    impactSummary?: string
    listSummary: string
    summarySections: readonly Readonly<{
        label: string
        value: string
        numeric?: boolean
        objectId?: string
    }>[]
    briefLines: readonly Readonly<{
        title: string
        quantity?: string
        dueLabel?: string
    }>[]
    briefMoreCount: number
}>

/** 两种工作台视角共享服务端单据摘要，动作仍由任务授权决定。 */
function mapApprovalDocumentSummary(
    dto: ApprovalDocumentSummaryDto,
): ApprovalDocumentSummary {
    return {
        rootBusinessObjectId: optionalText(dto.root_business_object_id),
        counterpartyName: optionalText(dto.counterparty_label),
        impactSummary: optionalText(dto.impact_summary),
        listSummary: dto.list_summary,
        summarySections: dto.summary_sections.map((section) => ({
            label: section.label,
            value: section.value,
            numeric: section.numeric,
            objectId: optionalText(section.object_id),
        })),
        briefLines: dto.brief_lines.map((line) => ({
            title: line.title,
            quantity: optionalText(line.quantity),
            dueLabel: optionalText(line.due_label),
        })),
        briefMoreCount: dto.brief_more_count,
    }
}

export type ApprovalInstanceListItemDto = Readonly<{
    search_matches?: string[]
    subject_version?: number | null
    document_summary?: ApprovalDocumentSummaryDto | null
    instance_id: string
    status: string
    current_round_no: number
    current_node_key?: string | null
    current_node_name?: string | null
    current_assignee_participant_id?: string | null
    current_assignee_name?: string | null
    document_type?: string | null
    document_id?: string | null
    document_label?: string | null
    total_amount?: string | null
    process_name?: string | null
    process_version?: string | number | null
    blocker_code?: string | null
    started_at?: number | null
    latest_rejection_summary?: string | null
}>

/** 实例列表页。 */
export type ApprovalInstanceListPageDto = Readonly<{
    filter_options?: WorkspaceSearchOptions
    document_type_counts?: Readonly<Record<string, number>> | null
    items: readonly ApprovalInstanceListItemDto[]
    next_cursor?: string | null
    total?: number | null
}>

/** 恢复选项。 */
export type RecoveryOptionsDto = Readonly<{
    instance_id: string
    actions: readonly string[]
}>

export type OpenTaskSummary = Readonly<{
    workItemId: string
    taskVersion: string
    ownerUserId: string
}>

export type ApprovalCommandView = Readonly<{
    instanceId: string
    instanceStatus: ApprovalInstanceStatus | string
    currentRoundNo: number
    currentNodeKey?: string
    currentNodeName?: string
    currentAssigneeId?: string
    currentAssigneeName?: string
    subjectStatus?: string
    latestRejectionReason?: string
    nextOpenTask?: OpenTaskSummary
    outcome: ApprovalCommandOutcome
}>

export type ApprovalDefinitionNode = Readonly<{
    assigneeSource?: string
    key: string
    name: string
    assigneeName?: string
}>

export type ApprovalDefinitionBinding = Readonly<{
    id: string
    name: string
    version: number
    nodes: readonly ApprovalDefinitionNode[]
    publishedVersion?: number
    publishedName?: string
    publishedNodes: readonly ApprovalDefinitionNode[]
    bindingVersion?: string
    documentVersion?: string
}>

export type ApprovalRuntimeInstance = Readonly<{
    id: string
    status: ApprovalInstanceStatus | string
    currentRoundNo: number
    currentNode?: string
    currentNodeName?: string
    currentAssignee?: string
    currentAssigneeName?: string
    latestRejection?: string
    latestRejectionBy?: string
    latestRejectionByName?: string
    subjectVersion?: string
    instanceVersion?: string
    currentExecutionId?: string
    executionVersion?: string
    currentTaskId?: string
    currentTaskVersion?: string
    assignmentVersion?: string
    processName?: string
    processVersion?: string
    blockerCode?: string
    blockerMessage?: string
    startedBy?: string
}>

export type ApprovalHistoryItem = Readonly<{
    executionId: string
    roundNo: number
    executionNo: number
    nodeKey: string
    nodeName: string
    result: string
    assigneeName?: string
    decidedBy?: string
    decisionReason?: string
    decidedAt?: number
}>

export type DocumentApprovalView = Readonly<{
    requirement: string
    definition?: ApprovalDefinitionBinding
    instance?: ApprovalRuntimeInstance
    recentHistory: readonly ApprovalHistoryItem[]
    historyNextCursor?: string
    historyHasMore: boolean
    allowedActions: readonly ApprovalAllowedAction[]
}>

export type ApprovalInstanceListItem = Readonly<{
    searchMatches?: string[]
    subjectVersion?: string
    documentSummary?: ApprovalDocumentSummary
    documentSummaryResolved?: boolean
    instanceId: string
    status: string
    currentRoundNo: number
    currentNodeKey?: string
    currentNodeName?: string
    currentAssigneeId?: string
    currentAssigneeName?: string
    documentType?: string
    documentId?: string
    documentLabel?: string
    totalAmount?: string
    processName?: string
    processVersion?: string
    blockerCode?: string
    startedAt?: number
    latestRejectionSummary?: string
}>

export type ApprovalInstanceListPage = Readonly<{
    filterOptions?: WorkspaceSearchOptions
    documentTypeCounts?: Readonly<Record<string, number>>
    items: readonly ApprovalInstanceListItem[]
    nextCursor?: string
    total?: number
}>

export type RecoveryOptions = Readonly<{
    instanceId: string
    actions: readonly RecoveryOption[]
}>

const KNOWN_ALLOWED_ACTIONS = new Set<ApprovalAllowedAction>([
    "APPROVE",
    "REJECT",
    "OPEN_DOCUMENT",
    "VIEW",
    "SUBMIT",
    "CANCEL",
    "CANCEL_APPROVAL",
    "UPGRADE_BINDING",
    "RESUME_CURRENT_APPROVER",
    "CANCEL_BLOCKED_APPROVAL",
])

const KNOWN_RECOVERY_OPTIONS = new Set<RecoveryOption>([
    "RESUME_CURRENT_APPROVER",
    "CANCEL_BLOCKED",
])

/**
 * 只保留合同白名单动作；未知码丢弃，禁止前端补默认动作。
 */
export const filterAllowedActions = (
    actions: readonly string[] | undefined,
): readonly ApprovalAllowedAction[] =>
    (actions ?? []).filter((action): action is ApprovalAllowedAction =>
        KNOWN_ALLOWED_ACTIONS.has(action as ApprovalAllowedAction),
    )

/**
 * 合并单据与当前任务的服务端动作白名单。只做并集过滤，不补默认动作。
 *
 * @param documentActions 单据 `allowed_actions`。
 * @param workItemActions 当前任务 `allowed_actions`。
 */
export const mergeDocumentAllowedActions = (
    documentActions?: readonly ApprovalAllowedAction[] | readonly string[],
    workItemActions?: readonly string[],
): readonly ApprovalAllowedAction[] =>
    filterAllowedActions([
        ...(documentActions ?? []),
        ...(workItemActions ?? []),
    ])

/**
 * 只保留服务端恢复选项。人员失效只给恢复，其它 blocker 只给受阻取消。
 */
export const filterRecoveryOptions = (
    actions: readonly string[] | undefined,
): readonly RecoveryOption[] =>
    (actions ?? []).flatMap((action) => {
        if (KNOWN_RECOVERY_OPTIONS.has(action as RecoveryOption)) {
            return [action as RecoveryOption]
        }
        if (action === "CANCEL_BLOCKED_APPROVAL") return ["CANCEL_BLOCKED"]
        return []
    })

const optionalText = (value?: string | null): string | undefined => {
    const text = value?.trim()
    return text ? text : undefined
}

const optionalVersion = (
    value?: string | number | null,
): string | undefined => {
    if (value == null) return undefined
    const text = String(value).trim()
    return text ? text : undefined
}

/**
 * 把定义节点 DTO 转成页面投影。
 */
export const mapDefinitionNodeDto = (
    dto: ApprovalDefinitionNodeDto,
): ApprovalDefinitionNode => ({
    key: dto.key,
    name: dto.name,
    assigneeSource: optionalText(dto.assignee_source),
    assigneeName: optionalText(dto.assignee_name),
})

/**
 * 把绑定定义 DTO 转成只读投影，不含选择定义或换人控件所需字段。
 */
export const mapDefinitionBindingDto = (
    dto: ApprovalDefinitionBindingDto,
): ApprovalDefinitionBinding => ({
    id: dto.id,
    name: dto.name,
    version: dto.version,
    nodes: dto.nodes.map(mapDefinitionNodeDto),
    publishedVersion: dto.published_version ?? undefined,
    publishedName: optionalText(dto.published_name),
    publishedNodes: (dto.published_nodes ?? []).map(mapDefinitionNodeDto),
    bindingVersion: optionalVersion(dto.binding_version),
    documentVersion: optionalVersion(dto.document_version),
})

/**
 * 把运行实例 DTO 转成页面投影。
 */
export const mapRuntimeInstanceDto = (
    dto: ApprovalRuntimeInstanceDto,
): ApprovalRuntimeInstance => ({
    id: dto.id,
    status: dto.status,
    currentRoundNo: dto.current_round_no,
    currentNode: optionalText(dto.current_node),
    currentNodeName: optionalText(dto.current_node_name),
    currentAssignee: optionalText(dto.current_assignee),
    currentAssigneeName: optionalText(dto.current_assignee_name),
    latestRejection: optionalText(dto.latest_rejection),
    latestRejectionBy: optionalText(dto.latest_rejection_by),
    latestRejectionByName: optionalText(dto.latest_rejection_by_name),
    subjectVersion: optionalVersion(dto.subject_version),
    instanceVersion: optionalVersion(dto.instance_version),
    currentExecutionId: optionalText(dto.current_execution_id),
    executionVersion: optionalVersion(
        dto.current_execution_version ?? dto.execution_version,
    ),
    currentTaskId: optionalText(dto.current_task_id),
    currentTaskVersion: optionalVersion(dto.current_task_version),
    assignmentVersion: optionalVersion(dto.assignment_version),
    processName: optionalText(dto.process_name),
    processVersion: optionalVersion(dto.process_version),
    blockerCode: optionalText(dto.blocker_code),
    blockerMessage: optionalText(dto.blocker_message),
    startedBy: optionalText(dto.started_by),
})

/**
 * 把历史项 DTO 转成按轮次分组所需投影。不得按 node_key 去重。
 */
export const mapHistoryItemDto = (
    dto: ApprovalHistoryItemDto,
): ApprovalHistoryItem => ({
    executionId: dto.execution_id,
    roundNo: dto.round_no,
    executionNo: dto.execution_no ?? 0,
    nodeKey: dto.node_key,
    nodeName: optionalText(dto.node_name) ?? "审批节点未标注",
    result: dto.result,
    assigneeName: optionalText(dto.assignee_name),
    decidedBy: optionalText(dto.decided_by),
    decisionReason: optionalText(dto.decision_reason),
    decidedAt: dto.decided_at ?? undefined,
})

/**
 * 把单据审批区 DTO 转成通用组件投影。
 */
export const mapDocumentApprovalViewDto = (
    dto: DocumentApprovalViewDto,
): DocumentApprovalView => ({
    requirement: dto.requirement,
    definition: dto.definition
        ? mapDefinitionBindingDto(dto.definition)
        : undefined,
    instance: dto.instance ? mapRuntimeInstanceDto(dto.instance) : undefined,
    recentHistory: (dto.recent_history ?? []).map(mapHistoryItemDto),
    historyNextCursor: optionalText(dto.history_page?.next_cursor),
    historyHasMore: Boolean(dto.history_page?.has_more),
    allowedActions: filterAllowedActions(dto.allowed_actions),
})

/**
 * 把命令响应转成页面可用的最新事实。
 */
export const mapCommandViewDto = (
    dto: ApprovalCommandViewDto,
): ApprovalCommandView => ({
    instanceId: dto.instance_id,
    instanceStatus: dto.instance_status,
    currentRoundNo: dto.current_round_no,
    currentNodeKey: optionalText(dto.current_node_key),
    currentNodeName: optionalText(dto.current_node_name),
    currentAssigneeId: optionalText(dto.current_assignee_participant_id),
    currentAssigneeName: optionalText(dto.current_assignee_name),
    subjectStatus: optionalText(dto.subject_status),
    latestRejectionReason: optionalText(dto.latest_rejection_reason),
    nextOpenTask:
        dto.next_open_task &&
        isCanonicalPositiveU64(dto.next_open_task.task_version)
            ? {
                  workItemId: dto.next_open_task.work_item_id,
                  taskVersion: dto.next_open_task.task_version,
                  ownerUserId: dto.next_open_task.owner_user_id,
              }
            : undefined,
    outcome: dto.outcome,
})

/**
 * 把绑定升级专用响应映射为页面投影；结果只取不可变动作所证明的绑定事实。
 */
export const mapUpgradeBindingResultViewDto = (
    dto: UpgradeBindingResultViewDto,
): UpgradeBindingResultView => ({
    documentType: dto.document_type,
    documentId: dto.document_id,
    originalBusinessObjectVersion: dto.original_business_object_version,
    newBinding: {
        approvalProcessDefinitionId:
            dto.new_binding.approval_process_definition_id,
        approvalDefinitionVersion: dto.new_binding.approval_definition_version,
        approvalBindingVersion: dto.new_binding.approval_binding_version,
        approvalDefinitionBoundAt: dto.new_binding.approval_definition_bound_at,
    },
    actionId: dto.action_id,
    outcome: dto.outcome,
})

function isCanonicalPositiveU64(value: unknown): value is string {
    const maximum = "18446744073709551615"
    return (
        typeof value === "string" &&
        /^[1-9]\d*$/.test(value) &&
        (value.length < maximum.length ||
            (value.length === maximum.length && value <= maximum))
    )
}

/**
 * 把实例列表行转成工作台/只读摘要投影。
 */
export const mapInstanceListItemDto = (
    dto: ApprovalInstanceListItemDto,
): ApprovalInstanceListItem => ({
    searchMatches: dto.search_matches,
    documentSummaryResolved: dto.document_summary !== undefined,
    subjectVersion: optionalVersion(dto.subject_version),
    documentSummary: dto.document_summary
        ? mapApprovalDocumentSummary(dto.document_summary)
        : undefined,
    instanceId: dto.instance_id,
    status: dto.status,
    currentRoundNo: dto.current_round_no,
    currentNodeKey: optionalText(dto.current_node_key),
    currentNodeName: optionalText(dto.current_node_name),
    currentAssigneeId: optionalText(dto.current_assignee_participant_id),
    currentAssigneeName: optionalText(dto.current_assignee_name),
    documentType: optionalText(dto.document_type),
    documentId: optionalText(dto.document_id),
    documentLabel: optionalText(dto.document_label),
    totalAmount: optionalText(dto.total_amount),
    processName: optionalText(dto.process_name),
    processVersion: optionalVersion(dto.process_version),
    blockerCode: optionalText(dto.blocker_code),
    startedAt: typeof dto.started_at === "number" ? dto.started_at : undefined,
    latestRejectionSummary: optionalText(dto.latest_rejection_summary),
})

/**
 * 把恢复选项 DTO 转成页面投影。
 */
export const mapRecoveryOptionsDto = (
    dto: RecoveryOptionsDto,
): RecoveryOptions => ({
    instanceId: dto.instance_id,
    actions: filterRecoveryOptions(dto.actions),
})

/**
 * 构造决定请求，只输出合同 §14.3 白名单字段。
 */
export const buildDecisionRequest = (input: {
    workItemId: string
    decision: ApprovalDecision
    reason?: string
    expectedTaskVersion: string
    idempotencyKey: string
}): SubmitDecisionRequest => {
    const request: SubmitDecisionRequest = {
        work_item_id: input.workItemId,
        decision: input.decision,
        expected_task_version: input.expectedTaskVersion,
        idempotency_key: input.idempotencyKey,
    }
    const reason = input.reason?.trim()
    return reason ? { ...request, reason } : request
}

/**
 * 返回对象自有键，供测试断言请求白名单。
 */
export const requestKeysOf = (value: object): readonly string[] =>
    Object.keys(value).sort()
