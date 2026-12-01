"use client"

import { useQuery } from "@tanstack/react-query"

import {
    projectSalesReturnCase,
    type BackendSalesReturnCase,
    type BackendSalesReturnLine,
    type SalesReturnCaseRow,
    type SalesReturnCaseStatus,
    type SalesReturnCaseType,
    type SalesReturnLineRow,
    type SalesReturnResolutionMode,
    type SalesReturnRoute,
} from "@/features/sales-orders/api/sales-return-cases"
import { apiGet, type Page } from "@/lib/api"
import {
    clampZeroFixed,
    compareDecimal,
    subtractFixed,
} from "@/lib/fixed-decimal"
import { queryKeyRoots } from "@/lib/query-key-roots"

type ExtendedBackendSalesReturnLine = BackendSalesReturnLine & {
    unqualified_quantity?: string | null
    remaining_receive_quantity?: string | null
}

type ExtendedBackendSalesReturnCase = Omit<BackendSalesReturnCase, "lines"> & {
    customer_id?: string | null
    void_reason?: string | null
    inspection_note?: string | null
    completion_note?: string | null
    lines: ExtendedBackendSalesReturnLine[]
}

export type SalesReturnWorkbenchLine = SalesReturnLineRow &
    Readonly<{
        unqualifiedQuantity?: string
        remainingReceiveQuantity: string
    }>

export type SalesReturnWorkbenchRow = Omit<SalesReturnCaseRow, "lines"> &
    Readonly<{
        customerId?: string
        voidReason?: string
        inspectionNote?: string
        completionNote?: string
        lines: readonly SalesReturnWorkbenchLine[]
    }>

export type SalesReturnsWorkbenchParams = Readonly<{
    status?: SalesReturnCaseStatus
    returnNo?: string
    caseType?: SalesReturnCaseType
    resolutionMode?: SalesReturnResolutionMode
    returnRoute?: SalesReturnRoute
    page?: number
    pageSize?: number
}>

export type SalesReturnsWorkbenchResult = Readonly<{
    rows: SalesReturnWorkbenchRow[]
    total: number
    page: number
    pageSize: number
}>

function computeRemainingReceiveQuantity(
    requestedQuantity: string,
    receivedQuantity?: string | null,
    explicitRemaining?: string | null,
): string {
    if (explicitRemaining != null && explicitRemaining.trim() !== "") {
        return explicitRemaining
    }
    if (receivedQuantity == null || receivedQuantity.trim() === "") {
        return requestedQuantity
    }
    try {
        return clampZeroFixed(
            subtractFixed(requestedQuantity, receivedQuantity, {
                maxScale: 6,
                outputScale: 6,
            }),
            { maxScale: 6, outputScale: 6 },
        )
    } catch {
        return "0"
    }
}

export function hasPendingWarehouseInspection(
    row: SalesReturnWorkbenchRow,
): boolean {
    if (
        row.returnRoute !== "company_warehouse" ||
        row.creditPostedAt != null ||
        row.keepInWarehouseConfirmedAt != null ||
        (row.resolutionMode === "return_refund" &&
            (row.approvalSubjectVersion > 0 || row.creditAmount != null) &&
            row.status !== "pending_warehouse_acceptance")
    ) {
        return false
    }
    return row.lines.some((line) => {
        try {
            return compareDecimal(line.remainingReceiveQuantity, "0", 6) > 0
        } catch {
            return line.receivedQuantity == null
        }
    })
}

export function isLegacySalesReturnCase(row: SalesReturnCaseRow): boolean {
    return row.approvalSubjectVersion === 0 && row.creditAmount == null
}

function projectWorkbenchRow(
    dto: ExtendedBackendSalesReturnCase,
): SalesReturnWorkbenchRow {
    const base = projectSalesReturnCase(dto)
    const rawById = new Map(dto.lines.map((line) => [line.id, line]))
    const lines: SalesReturnWorkbenchLine[] = base.lines.map((line) => {
        const raw = rawById.get(line.id)
        return {
            ...line,
            unqualifiedQuantity: raw?.unqualified_quantity ?? undefined,
            remainingReceiveQuantity: computeRemainingReceiveQuantity(
                line.requestedQuantity,
                line.receivedQuantity,
                raw?.remaining_receive_quantity,
            ),
        }
    })
    return {
        ...base,
        customerId: dto.customer_id?.trim() || undefined,
        voidReason: dto.void_reason?.trim() || undefined,
        inspectionNote: dto.inspection_note?.trim() || undefined,
        completionNote: dto.completion_note?.trim() || undefined,
        lines,
    }
}

export async function fetchSalesReturnsWorkbench(
    params: SalesReturnsWorkbenchParams = {},
): Promise<SalesReturnsWorkbenchResult> {
    const page = await apiGet<Page<ExtendedBackendSalesReturnCase>>(
        "/admin/sales-return-cases",
        {
            status: params.status || undefined,
            return_no: params.returnNo?.trim() || undefined,
            case_type: params.caseType || undefined,
            resolution_mode: params.resolutionMode || undefined,
            return_route: params.returnRoute || undefined,
            page: params.page ?? 1,
            page_size: params.pageSize ?? 50,
            sort_by: "created_at",
            sort_dir: "desc",
        },
    )
    return {
        rows: page.items.map(projectWorkbenchRow),
        total: page.total,
        page: page.page,
        pageSize: page.page_size,
    }
}

export function useSalesReturnsWorkbenchQuery(
    params: SalesReturnsWorkbenchParams,
    enabled = true,
) {
    return useQuery({
        queryKey: [...queryKeyRoots.salesReturnCases, "workbench", params],
        queryFn: () => fetchSalesReturnsWorkbench(params),
        enabled,
    })
}
