/**
 * W06 客户验收 — 后端报文形状与前端类型之间的映射（纯函数）。
 * 从 api/acceptance.ts 拆出，供 workspace 读取与登记/冲正变更共用。
 */

import type {
    AcceptanceEligibleFact,
    AcceptanceHistoryItem,
    AcceptanceSalesLineGroup,
    AcceptanceStatus,
    FulfillmentFactType,
} from "@/features/sales-orders/lib/acceptance-types"
import { displayBusinessText } from "@/lib/display-name"
import { compareDecimal } from "@/lib/fixed-decimal"

// ─── 后端形状 ────────────────────────────────────────────────────────────────

export type BackendEligibleFact = {
    delivery_id?: string | null
    fulfillment_line_id: string
    fulfillment_fact_type: string
    /** 发货类型（仓发/直发区分；仅发货事实携带） */
    delivery_type?: string | null
    fulfillment_no: string
    sales_order_line_id: string
    line_no: number
    item_snapshot: string
    unit_code?: string | null
    occurred_at: number
    net_successful_quantity: string
    net_accepted_allocated_quantity: string
    exception_released_quantity?: string
    eligible_quantity: string
    returnable_quantity?: string | null
    is_reship?: boolean
    reship_return_case_id?: string | null
    source_purchase_order_id?: string | null
    source_purchase_order_no?: string | null
    source_supplier_name?: string | null
    source_procurement_owner_user_id?: string | null
    source_procurement_owner_name?: string | null
    source_purchase_resolution_error?: string | null
    tracking_entries?: Array<{
        sales_order_line_id: string
        tracking_no: string
        carrier?: string | null
    }>
}

export type BackendSalesLineGroup = {
    sales_order_line_id: string
    line_no: number
    item_snapshot: string
    unit_code?: string | null
    required_quantity: string
    net_accepted_quantity: string
    fulfillment_facts: BackendEligibleFact[]
}

export type BackendAcceptanceHeader = {
    id: string
    acceptance_no: string
    sales_order_id: string
    accepted_at: number
    status: string
    evidence_attachment_id?: string | null
    reversal_of_acceptance_id?: string | null
    version: number
    created_at: number
}

export type BackendEligibilityView = {
    sales_order_id: string
    sales_lines: BackendSalesLineGroup[]
    history: BackendAcceptanceHeader[]
}

export type BackendAcceptanceDetail = {
    acceptance: BackendAcceptanceHeader
    lines: Array<{
        id: string
        line_no: number
        sales_order_line_id: string
        accepted_quantity: string
        reason?: string | null
    }>
    allocations: Array<{
        id: string
        customer_acceptance_line_id: string
        fulfillment_fact_type: string
        fulfillment_line_id: string
        allocation_action: string
        allocated_quantity: string
        reverses_allocation_id?: string | null
    }>
}

// ─── 映射 ────────────────────────────────────────────────────────────────────

export function formatInstant(secs?: number | null): string {
    if (secs == null || secs <= 0) return ""
    return new Date(secs * 1000).toISOString()
}

function normalizeOptionalText(value?: string | null): string | undefined {
    const trimmed = value?.trim()
    return trimmed ? trimmed : undefined
}

export function mapFactType(
    code: string,
    deliveryType?: string | null,
): FulfillmentFactType {
    switch (code) {
        case "ELECTRONIC_DELIVERY":
            return "ELECTRONIC"
        case "SERVICE_FULFILLMENT":
            return "SERVICE"
        case "DELIVERY":
            // 后端只有 DELIVERY / ELECTRONIC / SERVICE；发货事实按 delivery_type
            // 区分仓发与直发（W06 验收区标签分别显示「仓发/代发」）
            return deliveryType === "SUPPLIER_DIRECT"
                ? "SUPPLIER_DIRECT"
                : "WAREHOUSE_SHIP"
        default:
            return "WAREHOUSE_SHIP"
    }
}

export function mapFactTypeToBackend(type: FulfillmentFactType): string {
    switch (type) {
        case "ELECTRONIC":
            return "ELECTRONIC_DELIVERY"
        case "SERVICE":
            return "SERVICE_FULFILLMENT"
        case "WAREHOUSE_SHIP":
        case "SUPPLIER_DIRECT":
            return "DELIVERY"
    }
}

export function mapEligibleFact(
    f: BackendEligibleFact,
): AcceptanceEligibleFact {
    const fulfillmentFactType = mapFactType(
        f.fulfillment_fact_type,
        f.delivery_type,
    )
    return {
        deliveryId: f.delivery_id ?? undefined,
        fulfillmentLineId: f.fulfillment_line_id,
        fulfillmentFactType,
        fulfillmentNo:
            displayBusinessText(f.fulfillment_no) || "交付单号未提供",
        salesOrderLineId: f.sales_order_line_id,
        lineNo: f.line_no,
        itemSnapshot: f.item_snapshot,
        unitCode: f.unit_code ?? "",
        occurredAt: formatInstant(f.occurred_at),
        netSuccessfulQuantity: f.net_successful_quantity,
        netAcceptedAllocatedQuantity: f.net_accepted_allocated_quantity,
        exceptionReleasedQuantity: f.exception_released_quantity ?? "0",
        eligibleQuantity: f.eligible_quantity,
        returnableQuantity: f.returnable_quantity ?? undefined,
        isReship: Boolean(f.is_reship),
        reshipReturnCaseId: f.reship_return_case_id ?? undefined,
        sourcePurchaseOrderId: normalizeOptionalText(
            f.source_purchase_order_id,
        ),
        sourcePurchaseOrderNo: normalizeOptionalText(
            f.source_purchase_order_no,
        ),
        sourceSupplierName: normalizeOptionalText(f.source_supplier_name),
        sourceProcurementOwnerUserId: normalizeOptionalText(
            f.source_procurement_owner_user_id,
        ),
        sourceProcurementOwnerName: normalizeOptionalText(
            f.source_procurement_owner_name,
        ),
        sourcePurchaseResolutionError: normalizeOptionalText(
            f.source_purchase_resolution_error,
        ),
        trackingEntries: (f.tracking_entries ?? [])
            .filter(
                (entry) => entry.sales_order_line_id === f.sales_order_line_id,
            )
            .map((entry) => ({
                salesOrderLineId: entry.sales_order_line_id,
                trackingNo: entry.tracking_no,
                carrier: entry.carrier ?? undefined,
            })),
    }
}

/** 是否还有尚未验收完的履约事实。无交付记录时不可当作当前验收待办。 */
export function hasRemainingEligibleAcceptance(
    eligibility: BackendEligibilityView,
): boolean {
    return (eligibility.sales_lines ?? []).some((line) =>
        (line.fulfillment_facts ?? []).some(
            (fact) => compareDecimal(fact.eligible_quantity, "0", 6) > 0,
        ),
    )
}

export function mapSalesLine(
    g: BackendSalesLineGroup,
): AcceptanceSalesLineGroup {
    return {
        salesOrderLineId: g.sales_order_line_id,
        lineNo: g.line_no,
        itemSnapshot: g.item_snapshot,
        unitCode: g.unit_code ?? "",
        requiredQuantity: g.required_quantity,
        netAcceptedQuantity: g.net_accepted_quantity,
        fulfillmentFacts: (g.fulfillment_facts ?? []).map(mapEligibleFact),
    }
}

export function mapHistoryItem(
    h: BackendAcceptanceHeader,
): AcceptanceHistoryItem | null {
    const status = h.status as AcceptanceStatus
    if (status !== "POSTED" && status !== "REVERSED") return null
    return {
        acceptanceId: h.id,
        acceptanceNo: h.acceptance_no,
        status,
        acceptedAt: formatInstant(h.accepted_at),
        postedAt: formatInstant(h.created_at),
        evidenceAttachmentId: h.evidence_attachment_id ?? undefined,
        lines: [],
        recordedBy: "",
        version: h.version,
        reversedByAcceptanceId: h.reversal_of_acceptance_id ?? undefined,
    }
}

/**
 * 映射完整验收历史，并从原记录的反向引用推导“冲正记录 → 原记录”。
 * 后端字段保存在被冲正的原记录上，前端必须二次关联后才能判定反向记录。
 */
export function mapAcceptanceHistory(
    headers: BackendAcceptanceHeader[],
): AcceptanceHistoryItem[] {
    const items = headers
        .map(mapHistoryItem)
        .filter((item): item is AcceptanceHistoryItem => item != null)
    const originalByReverseId = new Map<string, AcceptanceHistoryItem>()
    for (const item of items) {
        if (item.reversedByAcceptanceId) {
            originalByReverseId.set(item.reversedByAcceptanceId, item)
        }
    }
    return items.map((item) => {
        const original = originalByReverseId.get(item.acceptanceId)
        return original
            ? { ...item, reversalOfAcceptanceId: original.acceptanceId }
            : item
    })
}
