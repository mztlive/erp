import { runDataTransfer } from "@/lib/data-transfer"
import { hasPermission } from "@/lib/permissions"
import type { TodayWorkspaceQuery } from "../types"

const PAYMENT_EXECUTION_TYPE = "SUPPLIER_PAYMENT_EXECUTION"
const PAYMENT_EXECUTION_CATEGORY = `task:${PAYMENT_EXECUTION_TYPE}`

const PAYMENT_EXPORT_PERMISSIONS = [
    "work_item:list",
    "work_item:detail",
    "purchase_payment_request:pay",
    "party_bank_account:reveal",
] as const

export type PaymentExecutionExportQuery = {
    scope: "mine"
    work_item_type: typeof PAYMENT_EXECUTION_TYPE
    family?: TodayWorkspaceQuery["family"]
    due?: TodayWorkspaceQuery["due"]
    filters: string
    q?: string
    handler_user_ids?: string
    sales_order_ids?: string
    purchase_order_ids?: string
    counterparty_ids?: string
    sort: TodayWorkspaceQuery["sort"]
    timezone: string
    work_item_ids?: string[]
}

export function canExportPaymentTasks(
    permissions: readonly string[] | undefined,
): boolean {
    return PAYMENT_EXPORT_PERMISSIONS.every((permission) =>
        hasPermission(permissions, permission),
    )
}

function buildPaymentExecutionExportQuery(
    query: TodayWorkspaceQuery,
    workItemIds?: readonly string[],
): PaymentExecutionExportQuery {
    return {
        scope: "mine",
        work_item_type: PAYMENT_EXECUTION_TYPE,
        family: query.family,
        due: query.due,
        filters: JSON.stringify({
            ...query.filters,
            item_types: [PAYMENT_EXECUTION_CATEGORY],
            blocked: query.blocked || query.filters?.blocked,
            include_options: undefined,
            option_query: undefined,
        }),
        q: query.query,
        handler_user_ids: query.handlerUserIds,
        sales_order_ids: query.salesOrderIds,
        purchase_order_ids: query.purchaseOrderIds,
        counterparty_ids: query.counterpartyIds,
        sort: query.sort,
        timezone: query.timezone,
        work_item_ids: workItemIds?.length ? [...workItemIds] : undefined,
    }
}

export function paymentExecutionExportQuery(
    query: TodayWorkspaceQuery,
): PaymentExecutionExportQuery | undefined {
    if (
        query.view !== "inbox" ||
        query.filters?.item_types?.length !== 1 ||
        query.filters.item_types[0] !== PAYMENT_EXECUTION_CATEGORY
    ) {
        return undefined
    }
    return buildPaymentExecutionExportQuery(query)
}

export function selectedPaymentExecutionExportQuery(
    query: TodayWorkspaceQuery,
    workItemIds: readonly string[],
): PaymentExecutionExportQuery | undefined {
    if (query.view !== "inbox" || workItemIds.length === 0) {
        return undefined
    }
    return buildPaymentExecutionExportQuery(query, workItemIds)
}

export function exportWorkspacePaymentTasksExcel(
    query: PaymentExecutionExportQuery,
) {
    return runDataTransfer("workbench_payment_execution_excel", query)
}
