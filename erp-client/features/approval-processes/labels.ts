import type { StatusTone } from "@/components/ui/status-badge"
import { versionText } from "@/lib/ui-text"

import type {
    ApprovalRequirement,
    AssigneeSource,
    ConfigurationStatus,
    DefinitionStatus,
    DocumentType,
    EditorNode,
    MissingAssigneePolicy,
} from "./types"

/** 合同 §4.3 单据类型中文名；目录优先使用服务端 document_type_label。 */
export const DOCUMENT_TYPE_LABEL: Record<DocumentType, string> = {
    sales_order: "销售单（实物及服务）",
    voucher_sales_order: "卡券销售单",
    sales_change_order: "销售变更单",
    purchase_order: "采购单",
    purchase_change_order: "采购变更单",
    purchase_payment_request: "采购付款申请",
    stock_adjustment: "库存调整单",
    customer_receipt: "客户回款单",
    sales_invoice_request: "销项开票申请",
    supplier_payment: "供应商付款单",
    customer_refund: "客户退款单",
    supplier_refund: "供应商退款单",
    receipt_reversal: "回款冲正单",
    payment_reversal: "付款冲正单",
    purchase_receipt: "采购收货单",
    delivery: "仓发单",
    electronic_delivery: "电子交付单",
    service_fulfillment: "服务履约单",
    customer_acceptance: "客户验收单",
    invoice: "发票",
    sales_return_case: "销售退货单",
    purchase_return_order: "采购退货单",
}

/** 审批政策中文。 */
export const APPROVAL_REQUIREMENT_LABEL: Record<ApprovalRequirement, string> = {
    NO_APPROVAL: "无需审批",
    PROCESS_REQUIRED: "必须审批",
}

/** 配置状态中文。不得把配置缺失显示为无需审批。 */
export const CONFIGURATION_STATUS_LABEL: Record<ConfigurationStatus, string> = {
    NOT_APPLICABLE: "无需审批 / 不适用",
    MISSING_CONFIGURATION: "配置缺失",
    DRAFT: "有草稿",
    PUBLISHED: "已发布",
}

/** 定义状态中文。 */
export const DEFINITION_STATUS_LABEL: Record<DefinitionStatus, string> = {
    DRAFT: "草稿",
    PUBLISHED: "已发布",
    RETIRED: "已停用",
}

/**
 * 返回单据类型用户可见名称。
 *
 * @param documentType 固定单据类型
 * @param serverLabel 服务端目录/详情标签
 */
export const documentTypeLabel = (
    documentType: DocumentType,
    serverLabel?: string,
): string => {
    const trimmed = serverLabel?.trim()
    if (trimmed) return trimmed
    return DOCUMENT_TYPE_LABEL[documentType]
}

/**
 * 返回审批政策用户可见文案。
 *
 * @param requirement 审批政策
 */
export const approvalRequirementLabel = (
    requirement: ApprovalRequirement,
): string => APPROVAL_REQUIREMENT_LABEL[requirement]

/**
 * 返回配置状态用户可见文案。
 *
 * `PROCESS_REQUIRED + MISSING_CONFIGURATION` 必须显示阻断，不得写成无需审批。
 *
 * @param status 配置状态
 * @param requirement 审批政策
 */
export const configurationStatusLabel = (
    status: ConfigurationStatus,
    requirement: ApprovalRequirement,
): string => {
    if (
        requirement === "PROCESS_REQUIRED" &&
        status === "MISSING_CONFIGURATION"
    ) {
        return "配置缺失"
    }
    if (requirement === "NO_APPROVAL") {
        return "无需审批 / 不适用"
    }
    return CONFIGURATION_STATUS_LABEL[status]
}

/**
 * 返回配置状态徽章色相。配置缺失必须是阻断色，不得用中性色淡化。
 */
export const configurationStatusTone = (
    status: ConfigurationStatus,
    requirement: ApprovalRequirement,
): StatusTone => {
    if (
        requirement === "PROCESS_REQUIRED" &&
        status === "MISSING_CONFIGURATION"
    ) {
        return "destructive"
    }
    if (status === "PUBLISHED") return "success"
    if (status === "DRAFT") return "warning"
    return "neutral"
}

/**
 * 返回定义状态徽章色相。
 */
export const definitionStatusTone = (status: DefinitionStatus): StatusTone => {
    if (status === "PUBLISHED") return "success"
    if (status === "DRAFT") return "warning"
    return "void"
}

/**
 * 返回定义状态用户可见文案；未知值不回显原值。
 *
 * @param status 定义状态
 */
export const definitionStatusLabel = (status: DefinitionStatus): string =>
    DEFINITION_STATUS_LABEL[status]

/**
 * 返回业务版本展示，空值显示「—」。
 *
 * @param version 服务端业务版本（整数）
 */
export const versionLabel = (version: number | null | undefined): string => {
    if (version == null) return "—"
    return `${versionText.version} ${version}`
}

/** 所有单据统一终态驳回；重新提交建立新的审批。 */
export const REJECT_END_COPY =
    "任一节点驳回将结束本次审批，退回原提交人处理；填写重新提交说明后可重新发起审批。"

export const rejectionPolicyCopy = (): string => REJECT_END_COPY

/** 审批人来源中文。 */
export const ASSIGNEE_SOURCE_LABEL: Record<AssigneeSource, string> = {
    SPECIFIED: "指定人员",
    APPLICANT_TEAM_LEADER: "申请人的团队负责人",
    APPLICANT_DEPARTMENT_LEADER: "申请人的部门负责人",
    DOCUMENT_PROCUREMENT_OWNER: "单据原采购负责人",
}

/** 原采购单缺失时的节点处理策略中文。 */
export const MISSING_ASSIGNEE_POLICY_LABEL: Record<
    MissingAssigneePolicy,
    string
> = {
    AUTO_SKIP: "自动跳过该节点（仅自有库存无采购单时跳过）",
    FALLBACK_USER: "转交指定兜底审批人",
}

export const assigneeSourceLabel = (source: AssigneeSource): string =>
    ASSIGNEE_SOURCE_LABEL[source]

/** 返回单据原采购负责人节点的缺失策略摘要，其它来源返回 null。 */
export const missingAssigneePolicySummary = (
    node: Pick<
        EditorNode,
        | "assignee_source"
        | "missing_assignee_policy"
        | "fallback_assignee_user_id"
        | "fallback_assignee_name"
    >,
): string | null => {
    if (node.assignee_source !== "DOCUMENT_PROCUREMENT_OWNER") return null
    if ((node.missing_assignee_policy ?? "AUTO_SKIP") === "FALLBACK_USER") {
        if (!node.fallback_assignee_user_id) {
            return "无原采购单时：待选择兜底审批人"
        }
        return `无原采购单时：转交 ${node.fallback_assignee_name || "已指定兜底审批人"}`
    }
    return "无原采购单时：自动跳过"
}
