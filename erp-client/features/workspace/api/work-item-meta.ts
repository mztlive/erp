/**
 * W01 今日工作台 — 任务类型的展示元数据（类型标签、家族分组、优先级与状态映射）。
 * 与请求编排 dashboard.ts 分离：这些表是纯声明式配置，不参与任何 I/O，
 * 单独存放便于按「一张表一个关注点」维护，避免撑大请求模块。
 */

import {
    DOCUMENT_TYPE_CANONICAL_LABELS,
    TASK_TYPE_CANONICAL_LABELS,
    WORK_ITEM_STATUS_META,
} from "@/lib/task-status-dictionary"
import type { WorkspaceFamilyFilter, WorkspaceWorkItem } from "../types"
import { normalizeObjectType } from "../lib/object-type"

/** 单据类型徽章色。避免复用 info / success / warning / destructive / rose，防止和状态徽章抢语义。 */
export type WorkspaceDocumentBadgeVariant =
    | "orange"
    | "teal"
    | "violet"
    | "lime"
    | "indigo"
    | "cyan"
    | "neutral"

export type WorkspaceDocumentBadgeMeta = Readonly<{
    label: string
    variant: WorkspaceDocumentBadgeVariant
}>

type TypeMeta = Readonly<{
    label: string
    family: WorkspaceFamilyFilter
    badgeLabel: string
    badgeVariant: WorkspaceDocumentBadgeVariant
    /** 跳转目标工作面的按钮文案；缺省则按单据名生成「打开销售单」。 */
    openActionLabel?: string
}>

export const TYPE_META: Record<string, TypeMeta> = {
    APPROVAL_REWORK: {
        label: "驳回待处理",
        family: "approval",
        badgeLabel: "驳回待处理",
        badgeVariant: "orange",
        openActionLabel: "修改原单",
    },
    SALES_INQUIRY_PROCESSING: {
        label: TASK_TYPE_CANONICAL_LABELS.SALES_INQUIRY_PROCESSING.label,
        family: "procurement",
        badgeLabel:
            TASK_TYPE_CANONICAL_LABELS.SALES_INQUIRY_PROCESSING.shortLabel,
        badgeVariant: "lime",
        openActionLabel: "处理询价",
    },
    SUPPLIER_PORTAL_REVIEW: {
        label: "供应商申请确认",
        family: "procurement",
        badgeLabel: "供应商申请",
        badgeVariant: "lime",
        openActionLabel: "去确认供应商申请",
    },
    DOCUMENT_APPROVAL: {
        label: "单据审批",
        family: "approval",
        badgeLabel: "单据",
        badgeVariant: "indigo",
    },
    PROCUREMENT_ORDER_CREATION: {
        label: TASK_TYPE_CANONICAL_LABELS.PROCUREMENT_ORDER_CREATION.label,
        family: "procurement",
        badgeLabel:
            TASK_TYPE_CANONICAL_LABELS.PROCUREMENT_ORDER_CREATION.shortLabel,
        badgeVariant: "lime",
        openActionLabel: "去安排采购",
    },
    PURCHASE_PAYMENT_ARRANGEMENT: {
        label: "采购付款待安排",
        family: "procurement",
        badgeLabel: "付款安排",
        badgeVariant: "lime",
        openActionLabel: "安排采购付款",
    },
    PURCHASE_SOURCE_UPDATE: {
        label: TASK_TYPE_CANONICAL_LABELS.PURCHASE_SOURCE_UPDATE.label,
        family: "procurement",
        badgeLabel:
            TASK_TYPE_CANONICAL_LABELS.PURCHASE_SOURCE_UPDATE.shortLabel,
        badgeVariant: "orange",
        openActionLabel: "去处理采购单",
    },
    FULFILLMENT_OPERATION: {
        label: "履约处理",
        family: "fulfillment",
        badgeLabel: "收发履约",
        badgeVariant: "teal",
    },
    CUSTOMER_ACCEPTANCE_REGISTRATION: {
        label: "客户验收登记",
        family: "fulfillment",
        badgeLabel: "待客户验收",
        badgeVariant: "teal",
        openActionLabel: "去登记客户验收",
    },
    PURCHASE_DIRECT_RETURN: {
        label: "客户直退确认",
        family: "procurement",
        badgeLabel: "确认直退",
        badgeVariant: "orange",
        openActionLabel: "核实供应商收货",
    },
    PURCHASE_RETURN_ARRANGE: {
        label: "采购退货安排",
        family: "procurement",
        badgeLabel: "退货安排",
        badgeVariant: "orange",
        openActionLabel: "安排采购退货",
    },
    SALES_RETURN_WAREHOUSE_INSPECTION: {
        label: "退货入仓验收",
        family: "fulfillment",
        badgeLabel: "退货验收",
        badgeVariant: "teal",
        openActionLabel: "执行退货验收",
    },
    SALES_RETURN_RESHIP_EXECUTION: {
        label: "履约异常补发",
        family: "fulfillment",
        badgeLabel: "异常补发",
        badgeVariant: "teal",
        openActionLabel: "执行补发 / 重做",
    },
    SALES_RETURN_CUSTOMER_REFUND: {
        label: "销售退货退款",
        family: "finance",
        badgeLabel: "退货退款",
        badgeVariant: "cyan",
        openActionLabel: "处理客户退款",
    },
    SALES_RETURN_RED_INVOICE: {
        label: "销售退货红票",
        family: "finance",
        badgeLabel: "退货红票",
        badgeVariant: "violet",
        openActionLabel: "处理销项红票",
    },
    PURCHASE_RETURN_OUTBOUND: {
        label: "采购退货出库",
        family: "fulfillment",
        badgeLabel: "退货出库",
        badgeVariant: "orange",
        openActionLabel: "执行退货出库",
    },
    PURCHASE_RETURN_REFUND: {
        label: "退货款处理",
        family: "finance",
        badgeLabel: "待处理款项",
        badgeVariant: "cyan",
        openActionLabel: "处理退货款",
    },
    PURCHASE_RETURN_INVOICE: {
        label: "退货进项红票",
        family: "finance",
        badgeLabel: "待红票",
        badgeVariant: "violet",
        openActionLabel: "登记进项红票",
    },
    SUPPLIER_PAYMENT_EXECUTION: {
        label: "待执行采购付款",
        family: "finance",
        badgeLabel: "待付款",
        badgeVariant: "cyan",
        openActionLabel: "去登记付款",
    },
    SALES_INVOICE_EXECUTION: {
        label: "销项开票处理",
        family: "finance",
        badgeLabel: "待开票",
        badgeVariant: "violet",
        openActionLabel: "去登记销项发票",
    },
    SUPPLIER_SETTLEMENT_REVIEW: {
        label: "供应商结算复核",
        family: "finance",
        badgeLabel: "供应商结算",
        badgeVariant: "cyan",
        openActionLabel: "去复核供应商结算",
    },
    IMPORT_BUSINESS_CONFIRMATION: {
        label: "导入业务确认",
        family: "exception",
        badgeLabel: "导入确认",
        badgeVariant: "orange",
        openActionLabel: "去确认导入范围",
    },
    INTEGRATION_RESULT_UNKNOWN: {
        label: TASK_TYPE_CANONICAL_LABELS.INTEGRATION_RESULT_UNKNOWN.label,
        family: "exception",
        badgeLabel:
            TASK_TYPE_CANONICAL_LABELS.INTEGRATION_RESULT_UNKNOWN.shortLabel,
        badgeVariant: "violet",
        openActionLabel: "去核对同步状态",
    },
    BUSINESS_EXCEPTION: {
        label: "业务异常",
        family: "exception",
        badgeLabel: "业务异常",
        badgeVariant: "neutral",
        openActionLabel: "去处理业务异常",
    },
}

type DocumentMeta = Readonly<{
    approvalLabel: string
    badgeLabel: string
    /** 按钮里的单据全称；缺省用徽章短名。 */
    documentName?: string
    badgeVariant: WorkspaceDocumentBadgeVariant
}>

const DOCUMENT_META: Record<string, DocumentMeta> = {
    sales_order: {
        approvalLabel: "销售单审批",
        badgeLabel: "销售单",
        badgeVariant: "indigo",
    },
    voucher_sales_order: {
        approvalLabel: "卡券销售单审批",
        badgeLabel: "卡券销售",
        documentName: "卡券销售单",
        badgeVariant: "violet",
    },
    sales_change_order: {
        approvalLabel: "销售变更单审批",
        badgeLabel: "销售变更",
        badgeVariant: "indigo",
    },
    purchase_order: {
        approvalLabel: "采购单审批",
        badgeLabel: "采购单",
        badgeVariant: "orange",
    },
    purchase_change_order: {
        approvalLabel: "采购变更单审批",
        badgeLabel: "采购变更",
        badgeVariant: "lime",
    },
    purchase_payment_request: {
        approvalLabel: "付款申请",
        badgeLabel: "付款申请",
        documentName: "采购付款申请",
        badgeVariant: "cyan",
    },
    stock_adjustment: {
        approvalLabel: "库存调整单审批",
        badgeLabel: "库存调整",
        documentName: "库存调整单",
        badgeVariant: "teal",
    },
    customer_receipt: {
        approvalLabel: "回款复核",
        badgeLabel: "回款",
        documentName: "回款单",
        badgeVariant: "cyan",
    },
    payable_account: {
        approvalLabel: "供应商付款处理",
        badgeLabel: "待付款",
        documentName: "应付账户",
        badgeVariant: "cyan",
    },
    receivable_account: {
        approvalLabel: "销项开票处理",
        badgeLabel: "待开票",
        documentName: "应收账户",
        badgeVariant: "violet",
    },
    sales_invoice_request: {
        approvalLabel: `${DOCUMENT_TYPE_CANONICAL_LABELS.sales_invoice_request.label}审批`,
        badgeLabel:
            DOCUMENT_TYPE_CANONICAL_LABELS.sales_invoice_request.shortLabel,
        documentName:
            DOCUMENT_TYPE_CANONICAL_LABELS.sales_invoice_request.label,
        badgeVariant: "violet",
    },
    customer_refund: {
        approvalLabel: "客户退款审批",
        badgeLabel: "客户退款",
        badgeVariant: "cyan",
    },
    supplier_refund: {
        approvalLabel: "供应商退款审批",
        badgeLabel: "供应商退款",
        badgeVariant: "violet",
    },
    receipt_reversal: {
        approvalLabel: "回款冲正审批",
        badgeLabel: "回款冲正",
        badgeVariant: "indigo",
    },
    payment_reversal: {
        approvalLabel: "付款冲正审批",
        badgeLabel: "付款冲正",
        badgeVariant: "lime",
    },
    purchase_receipt: {
        approvalLabel: "采购收货单审批",
        badgeLabel: "采购收货",
        badgeVariant: "orange",
    },
    delivery: {
        approvalLabel: "仓发单审批",
        badgeLabel: "仓发",
        documentName: "仓发单",
        badgeVariant: "teal",
    },
    electronic_delivery: {
        approvalLabel: "电子交付单审批",
        badgeLabel: "电子交付",
        documentName: "电子交付单",
        badgeVariant: "cyan",
    },
    service_fulfillment: {
        approvalLabel: "服务履约单审批",
        badgeLabel: "服务履约",
        documentName: "服务履约单",
        badgeVariant: "teal",
    },
    sales_return_case: {
        approvalLabel: "销售售后单审批",
        badgeLabel: "销售售后",
        documentName: "销售售后单",
        badgeVariant: "orange",
    },
    purchase_return_order: {
        approvalLabel: "采购退货单审批",
        badgeLabel: "采购退货",
        documentName: "采购退货单",
        badgeVariant: "orange",
    },
}

const DOCUMENT_TYPED_WORK_ITEMS = new Set([
    "DOCUMENT_APPROVAL",
    "APPROVAL_INSTANCE",
])

/**
 * 按业务对象种类查找单据展示元数据。
 *
 * @param businessObjectType 业务对象种类，允许 PascalCase 或 snake_case。
 * @returns 命中时返回单据文案与徽章色，否则 undefined。
 */
function documentMetaOf(businessObjectType: string): DocumentMeta | undefined {
    const exact = DOCUMENT_META[businessObjectType]
    if (exact) return exact
    return DOCUMENT_META[normalizeObjectType(businessObjectType)]
}

/**
 * 工作台列表用的任务类型文案。通用单据审批按对象种类细分，避免全部显示 DOCUMENT_APPROVAL。
 *
 * @param workItemType 任务类型码。
 * @param businessObjectType 业务对象种类。
 * @param status 当前任务状态。
 * @returns 类型标签，例如「销售单审批」。
 */
export function workspaceTypeLabel(
    workItemType: string,
    businessObjectType: string,
    status: WorkspaceWorkItem["status"] = "OPEN",
): string {
    if (
        workItemType === "SUPPLIER_PAYMENT_EXECUTION" &&
        normalizeObjectType(businessObjectType) === "purchase_payment_request"
    ) {
        return status === "OPEN" ? "待执行采购付款" : "采购付款"
    }
    if (DOCUMENT_TYPED_WORK_ITEMS.has(workItemType)) {
        return (
            documentMetaOf(businessObjectType)?.approvalLabel ??
            TYPE_META.DOCUMENT_APPROVAL.label
        )
    }
    return TYPE_META[workItemType]?.label ?? workItemType
}

/**
 * 工作台单据类型徽章。通用审批按单据种类着色，其它任务按任务类型着色。
 *
 * @param workItemType 任务类型码。
 * @param businessObjectType 业务对象种类。
 * @param fallbackLabel 未知类型时的兜底文案，通常是已算好的 `workItemTypeLabel`。
 * @param status 当前任务状态。
 * @returns 短标签与徽章色，供队列和详情扫读。
 */
export function workspaceDocumentBadge(
    workItemType: string,
    businessObjectType: string,
    fallbackLabel?: string,
    status: WorkspaceWorkItem["status"] = "OPEN",
): WorkspaceDocumentBadgeMeta {
    if (
        DOCUMENT_TYPED_WORK_ITEMS.has(workItemType) ||
        workItemType === "APPROVAL_REWORK"
    ) {
        const documentMeta = documentMetaOf(businessObjectType)
        if (documentMeta) {
            return {
                label: documentMeta.badgeLabel,
                variant: documentMeta.badgeVariant,
            }
        }
    }
    const typeMeta = TYPE_META[workItemType]
    if (typeMeta) {
        return {
            label:
                workItemType === "SUPPLIER_PAYMENT_EXECUTION" &&
                normalizeObjectType(businessObjectType) ===
                    "purchase_payment_request" &&
                status !== "OPEN"
                    ? workspaceTypeLabel(
                          workItemType,
                          businessObjectType,
                          status,
                      )
                    : typeMeta.badgeLabel,
            variant: typeMeta.badgeVariant,
        }
    }
    const label =
        fallbackLabel?.trim() ||
        workspaceTypeLabel(workItemType, businessObjectType)
    return { label, variant: "neutral" }
}

/**
 * 按钮里使用的单据全称，例如「销售单」「卡券销售单」。
 */
export function workspaceDocumentName(
    businessObjectType: string,
): string | undefined {
    const meta = documentMetaOf(businessObjectType)
    if (!meta) return undefined
    return meta.documentName ?? meta.badgeLabel
}

/**
 * 页内纸质预览按钮。按单据命名，如「查看销售单」。
 */
export function workspaceReadActionLabel(businessObjectType: string): string {
    const name = workspaceDocumentName(businessObjectType)
    return name ? `查看${name}` : "查看单据"
}

/**
 * 跳转目标工作面的按钮。专项任务使用对应业务动作；通用审批使用「打开销售单」。
 */
export function workspaceOpenActionLabel(
    workItemType: string,
    businessObjectType: string,
): string {
    const taskLabel = TYPE_META[workItemType]?.openActionLabel
    if (taskLabel) return taskLabel
    const name = workspaceDocumentName(businessObjectType)
    return name ? `打开${name}` : "打开单据"
}

export const PRIORITY_RANK: Record<string, number> = {
    urgent: 1,
    high: 2,
    normal: 3,
    low: 4,
}

export const STATUS_LABEL: Record<
    WorkspaceWorkItem["status"],
    { label: string; tone: WorkspaceWorkItem["statusTone"] }
> = {
    OPEN: WORK_ITEM_STATUS_META.OPEN,
    COMPLETED: WORK_ITEM_STATUS_META.COMPLETED,
    CLOSED: WORK_ITEM_STATUS_META.CLOSED,
}
