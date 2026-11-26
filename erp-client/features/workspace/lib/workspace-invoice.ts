import { runDataTransfer } from "@/lib/data-transfer"
import { normalizeFixed, subtractFixed } from "@/lib/fixed-decimal"
import type { TodayWorkspaceQuery, WorkspaceWorkItem } from "../types"

const INVOICE_EXECUTION_TYPE = "SALES_INVOICE_EXECUTION"
const INVOICE_EXECUTION_CATEGORY = `task:${INVOICE_EXECUTION_TYPE}`

export function invoiceExecutionExportQuery(query: TodayWorkspaceQuery) {
    const scope =
        query.view === "inbox"
            ? "mine"
            : query.view === "history"
              ? "history"
              : undefined
    if (
        !scope ||
        query.filters?.item_types?.length !== 1 ||
        query.filters.item_types[0] !== INVOICE_EXECUTION_CATEGORY
    ) {
        return undefined
    }

    return {
        scope,
        work_item_type: INVOICE_EXECUTION_TYPE,
        family: query.family,
        due: query.due,
        filters: JSON.stringify({
            ...query.filters,
            blocked: query.blocked || query.filters.blocked,
            include_options: undefined,
            option_query: undefined,
        }),
        q: query.query,
        handler_user_ids: query.handlerUserIds,
        sales_order_ids: query.salesOrderIds,
        purchase_order_ids: query.purchaseOrderIds,
        sort: query.sort,
        timezone: query.timezone,
    }
}

export function exportWorkspaceInvoiceTasksExcel(
    query: NonNullable<ReturnType<typeof invoiceExecutionExportQuery>>,
) {
    return runDataTransfer("workbench_invoice_execution_excel", query)
}

const INVOICE_REASON_CODES = new Set([
    "SALES_INVOICE_REQUEST_APPROVED",
    "RECEIVABLE_INVOICE_REQUIRED",
    "INVOICEABLE_REOPENED_BY_RED_INVOICE",
    "INVOICEABLE_REOPENED_BY_SALES_CHANGE",
])

export type WorkspaceInvoiceDescriptor = Readonly<{
    receivableAccountId: string
}>

/**
 * 把 W01 开票任务的服务端身份解析为唯一应收对象。
 * 任务类型、处理器、对象类型、责任角色与原因码任一不一致时失败关闭。
 */
export function workspaceInvoiceDescriptor(
    item: Pick<
        WorkspaceWorkItem,
        | "workItemType"
        | "handlerKey"
        | "businessObjectType"
        | "businessObjectId"
        | "ownerRole"
        | "reasonCode"
    >,
): WorkspaceInvoiceDescriptor | null {
    if (
        item.workItemType !== "SALES_INVOICE_EXECUTION" ||
        item.handlerKey !== "sales_invoice_execution"
    ) {
        return null
    }

    const objectType = item.businessObjectType.trim().toLowerCase()
    const receivableAccountId = item.businessObjectId.trim()
    if (
        objectType !== "receivable_account" ||
        item.ownerRole !== "role-finance" ||
        !INVOICE_REASON_CODES.has(item.reasonCode ?? "") ||
        !receivableAccountId
    ) {
        return null
    }

    return { receivableAccountId }
}

export function remainingApprovedInvoiceAmount(
    amount: string,
    invoiced: string,
): string | null {
    const currencyScale = { maxScale: 2, outputScale: 2 }
    try {
        return subtractFixed(
            normalizeFixed(amount, currencyScale),
            normalizeFixed(invoiced, currencyScale),
            currencyScale,
        )
    } catch {
        return null
    }
}

/** 只在本次正式开票覆盖提交前全部待开票金额时离开当前任务。 */
export function invoiceExecutionIsComplete(
    allocatedTotal: string,
    openInvoiceableTotalBeforePost: string,
): boolean {
    const allocated = amountInCents(allocatedTotal)
    const openBefore = amountInCents(openInvoiceableTotalBeforePost)
    return (
        allocated !== null &&
        openBefore !== null &&
        openBefore !== "0" &&
        (allocated.length > openBefore.length ||
            (allocated.length === openBefore.length &&
                allocated.localeCompare(openBefore) >= 0))
    )
}

function amountInCents(value: string): string | null {
    const match = /^(\d+)(?:\.(\d{1,2}))?$/.exec(value.trim())
    if (!match) return null
    const fraction = (match[2] ?? "").padEnd(2, "0")
    return `${match[1]}${fraction}`.replace(/^0+(?=\d)/, "")
}
