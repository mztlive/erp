export type AssigneeSource =
    | "SPECIFIED"
    | "APPLICANT_TEAM_LEADER"
    | "APPLICANT_DEPARTMENT_LEADER"
    | "DOCUMENT_PROCUREMENT_OWNER"

/** 原采购单缺失时的节点处理策略（仅 DOCUMENT_PROCUREMENT_OWNER 使用）。 */
export type MissingAssigneePolicy = "AUTO_SKIP" | "FALLBACK_USER"

/**
 * 审批流程配置（W24）与阶段 06 HTTP DTO 对齐的线协议类型。
 *
 * 版本字段保持字符串，避免 JS 不安全整数。不得复用卡券审批 DTO，
 * 也不得建模 ProcessKind、SubjectRef、TransitionPlan 或内部 BPM 事件。
 */

/** 固定单据类型（snake_case 线协议值）。 */
export const DOCUMENT_TYPES = [
    "sales_order",
    "voucher_sales_order",
    "sales_change_order",
    "purchase_order",
    "purchase_change_order",
    "purchase_payment_request",
    "stock_adjustment",
    "customer_receipt",
    "sales_invoice_request",
    "supplier_payment",
    "customer_refund",
    "supplier_refund",
    "receipt_reversal",
    "payment_reversal",
    "purchase_receipt",
    "delivery",
    "electronic_delivery",
    "service_fulfillment",
    "customer_acceptance",
    "invoice",
    "sales_return_case",
    "purchase_return_order",
] as const

export type DocumentType = (typeof DOCUMENT_TYPES)[number]

/** 合同签署为无需审批的 7 个类型。 */
export const NO_APPROVAL_DOCUMENT_TYPES = [
    "supplier_payment",
    "purchase_receipt",
    "delivery",
    "electronic_delivery",
    "service_fulfillment",
    "customer_acceptance",
    "invoice",
] as const satisfies readonly DocumentType[]

/** 合同签署为必须审批的单据类型。 */
export const PROCESS_REQUIRED_DOCUMENT_TYPES = [
    "sales_order",
    "voucher_sales_order",
    "sales_change_order",
    "purchase_order",
    "purchase_change_order",
    "purchase_payment_request",
    "stock_adjustment",
    "customer_receipt",
    "sales_invoice_request",
    "customer_refund",
    "supplier_refund",
    "receipt_reversal",
    "payment_reversal",
    "sales_return_case",
    "purchase_return_order",
] as const satisfies readonly DocumentType[]

/** 审批政策。 */
export const APPROVAL_REQUIREMENTS = [
    "NO_APPROVAL",
    "PROCESS_REQUIRED",
] as const

export type ApprovalRequirement = (typeof APPROVAL_REQUIREMENTS)[number]

/** 目录配置状态。 */
export const CONFIGURATION_STATUSES = [
    "NOT_APPLICABLE",
    "MISSING_CONFIGURATION",
    "DRAFT",
    "PUBLISHED",
] as const

export type ConfigurationStatus = (typeof CONFIGURATION_STATUSES)[number]

/** 当前用户对某类型允许的定义管理动作。 */
export const DEFINITION_ALLOWED_ACTIONS = [
    "CREATE_DRAFT",
    "REPLACE_NODES",
    "PUBLISH",
    "RETIRE",
] as const

export type DefinitionAllowedAction =
    (typeof DEFINITION_ALLOWED_ACTIONS)[number]

/** 定义生命周期状态。 */
export const DEFINITION_STATUSES = ["DRAFT", "PUBLISHED", "RETIRED"] as const

export type DefinitionStatus = (typeof DEFINITION_STATUSES)[number]

/** 草稿创建来源。 */
export const DRAFT_SOURCES = ["EMPTY", "CURRENT_PUBLISHED"] as const

export type DraftSource = (typeof DRAFT_SOURCES)[number]

/** 固定单据类型目录行。 */
export type DefinitionCatalogItem = {
    document_type: DocumentType
    document_type_label: string
    approval_requirement: ApprovalRequirement
    /** 当前已发布业务版本。响应为整数，没有发布版本时为 null。 */
    published_version: number | null
    /** 活动草稿业务版本。响应为整数，没有草稿时为 null。 */
    draft_version: number | null
    configuration_status: ConfigurationStatus
    allowed_actions: DefinitionAllowedAction[]
}

/** 历史版本摘要。 */
export type DefinitionVersionItem = {
    definition_id: string
    /** 业务版本，响应为整数。 */
    definition_version: number
    status: DefinitionStatus
    name: string
    /** 定义锁版本，响应为整数；写请求要转成十进制字符串。 */
    definition_lock_version: number
}

/** 定义节点详情。 */
export type DefinitionNodeView = {
    node_id: string
    node_key: string
    node_name: string
    node_type: string
    node_purpose: string | null
    display_order: number
    assignee_source: AssigneeSource
    assignee_user_id: string
    assignee_name_snapshot: string
    additional_assignees?: { participant_id: string; name: string }[]
    missing_assignee_policy?: MissingAssigneePolicy | null
    fallback_assignee_user_id?: string | null
    fallback_assignee_name_snapshot?: string | null
}

/** 定义详情。 */
export type DefinitionDetailView = {
    copy_rules?: ApprovalCopyRule[]
    copy_recipient_names?: Record<string, string>
    definition_id: string
    document_type: DocumentType
    document_type_label: string
    name: string
    /** 业务版本，响应为整数。 */
    definition_version: number
    status: DefinitionStatus
    entry_node_key: string
    /** 定义锁版本，响应为整数；写请求要转成十进制字符串。 */
    definition_lock_version: number
    nodes: DefinitionNodeView[]
    created_by: string
    published_by: string | null
    published_at: number | null
    retired_by: string | null
    retired_at: number | null
}

/** 定义期可选审批人。 */
export type EligibleAssignee = {
    user_id: string
    name: string
}

/** 创建草稿请求。不得携带源定义 ID。 */
export type CreateDefinitionDraftRequest = {
    document_type: DocumentType
    name: string
    draft_source: DraftSource
    idempotency_key: string
}

/** 草稿节点写请求。只允许定位、名称、顺序和指定审批人。 */
export type DefinitionNodeWrite = {
    additional_assignee_user_ids?: string[]
    node_id?: string
    node_name: string
    display_order: number
    assignee_source: AssigneeSource
    assignee_user_id: string
    missing_assignee_policy?: MissingAssigneePolicy
    fallback_assignee_user_id?: string
}

/** 整组替换草稿节点的 HTTP 请求体。 */
export type ReplaceDefinitionNodesRequest = {
    copy_rules?: ApprovalCopyRule[]
    expected_definition_lock_version: string
    nodes: DefinitionNodeWrite[]
    idempotency_key: string
}

/** 整组替换草稿节点的 Mutation 命令。 */
export type ReplaceDefinitionNodesCommand = {
    definitionId: string
    request: ReplaceDefinitionNodesRequest
}

/** 发布或退役请求体。 */
export type DefinitionLockRequest = {
    expected_definition_lock_version: string
    idempotency_key: string
}

/** 编辑器本地节点（含未保存槽位）。 */
export type EditorNode = {
    client_id: string
    node_id: string | null
    node_name: string
    assignee_source: AssigneeSource
    assignee_user_id: string
    assignee_name: string
    additional_assignees: EligibleAssignee[]
    missing_assignee_policy: MissingAssigneePolicy | null
    fallback_assignee_user_id: string
    fallback_assignee_name: string
    node_purpose: string | null
    unsaved_purpose_slot: boolean
}

/** 目录 URL 状态。 */
export type CatalogUrlState = {
    policy: ApprovalRequirement | "ALL"
    status: ConfigurationStatus | "HAS_DRAFT" | "ALL"
    q: string
    page: number
}

/** 详情 URL 状态。 */
export type DetailView = "current" | "draft" | "history"

export type DetailUrlState = {
    view: DetailView
    version?: string
}

export type CopyTrigger =
    | "STARTED"
    | "NODE_APPROVED"
    | "APPROVED"
    | "REJECTED"
    | "CANCELLED"
export type ApprovalCopyRule = {
    trigger: CopyTrigger
    node_order: number | null
    recipient_user_ids: string[]
}
export type EditorCopyRule = {
    trigger: CopyTrigger
    nodeClientId: string | null
    recipients: EligibleAssignee[]
}
