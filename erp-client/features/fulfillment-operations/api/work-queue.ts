/** W09 服务端履约责任队列 Wire 合同与页面领域映射。 */

import type {
    FulfillmentOperation,
    FulfillmentOperationType,
} from "@/features/fulfillment-operations/types"
import { trackingEntriesFromDto } from "@/features/fulfillment-operations/lib/tracking-entries"
import {
    baseOperation,
    emptySourceLine,
    nowIso,
    secsToIso,
} from "@/features/fulfillment-operations/lib/projection"

export interface FulfillmentQueueWireTrackingEntry {
    sales_order_line_id: string
    tracking_no: string
    carrier?: string | null
}

export interface FulfillmentQueueWireItem {
    work_item_id: string
    task_version: string
    source_version: string
    owner_role: string
    owner_organization_id: string
    priority: "urgent" | "high" | "normal" | "low"
    reason_code: string
    impact_summary: string
    operation_id: string
    operation_type: FulfillmentOperationType
    business_object_type: string
    summary: string
    edit_version: number
    due_at: number
    sales_order_id?: string
    sales_order_no?: string
    purchase_order_id?: string
    purchase_order_no?: string
    warehouse_id?: string
    warehouse_label?: string
    sales_order_line_id?: string
    purchase_line_sales_allocation_id?: string
    quantity?: string
    result?: string
    tracking_entries?: FulfillmentQueueWireTrackingEntry[]
    gate_state: "SATISFIED" | "BLOCKED" | "NOT_APPLICABLE"
    gate_required_amount?: string
    gate_effective_paid_amount?: string
}

export interface FulfillmentQueueWireMetric {
    operation_type: FulfillmentOperationType
    count: number
}

export interface FulfillmentQueueWirePage {
    items: FulfillmentQueueWireItem[]
    total: number
    page: number
    page_size: number
    queue_context_id: string
    /** 完整授权结果及身份授权版本；后续页必须回传。 */
    scope_version?: string
    visible_types: FulfillmentOperationType[]
    metrics: FulfillmentQueueWireMetric[]
    as_of: number
}

const PRIORITY_VALUE = {
    urgent: 4,
    high: 3,
    normal: 2,
    low: 1,
} as const

const OWNER_ROLE_LABEL: Record<string, string> = {
    warehouse_inbound_handler: "仓库入库经办",
    warehouse_outbound_handler: "仓库发货经办",
    purchase_order_owner: "采购单责任人",
}

function sourceLine(row: FulfillmentQueueWireItem) {
    if (
        !row.sales_order_line_id ||
        !row.purchase_line_sales_allocation_id ||
        !row.quantity
    ) {
        return []
    }
    return [
        emptySourceLine({
            lineId: row.sales_order_line_id,
            salesOrderLineId: row.sales_order_line_id,
            purchaseLineSalesAllocationId:
                row.purchase_line_sales_allocation_id,
            orderedQuantity: row.quantity,
            remainingQuantity: row.quantity,
        }),
    ]
}

function electronicResult(
    value: string | undefined,
): "SUCCESS" | "PARTIAL" | "FAILED" {
    if (value === "PARTIAL" || value === "PARTIAL_SUCCESS") return "PARTIAL"
    if (value === "FAILED" || value === "FAILURE") return "FAILED"
    return "SUCCESS"
}

/** 将服务端责任行映射为现有 W09 页面领域模型。 */
export function fulfillmentQueueItemToOperation(
    row: FulfillmentQueueWireItem,
): FulfillmentOperation {
    const dueAt = secsToIso(row.due_at) || nowIso()
    const source = {
        purchaseOrderId: row.purchase_order_id,
        purchaseNo: row.purchase_order_no,
        salesOrderId: row.sales_order_id ?? "",
        salesOrderNo: row.sales_order_no ?? "",
        salesRevisionId: "",
        customerLabel: "",
        warehouseId: row.warehouse_id,
        warehouseLabel: row.warehouse_label,
    }
    const common = {
        operationId: row.operation_id,
        operationType: row.operation_type,
        priority: PRIORITY_VALUE[row.priority],
        dueAt,
        sourceVersion: row.source_version,
        editVersion: row.edit_version,
        responsibleLabel: OWNER_ROLE_LABEL[row.owner_role] ?? row.owner_role,
        summary: row.summary,
        impact: row.impact_summary,
        source,
        gate: {
            state: row.gate_state,
            requiredAmount: row.gate_required_amount,
            effectivePaidAmount: row.gate_effective_paid_amount,
            message:
                row.gate_state === "SATISFIED"
                    ? "预付条件已满足"
                    : row.gate_state === "BLOCKED"
                      ? "预付待完成，不影响确认实际履约"
                      : "",
        },
    } as const

    switch (row.operation_type) {
        case "RECEIPT":
            return baseOperation({
                ...common,
                operationType: "RECEIPT",
                draft: {
                    type: "RECEIPT",
                    warehouseId: row.warehouse_id ?? "",
                    warehouseLabel: row.warehouse_label ?? "",
                    occurredAt: dueAt.slice(0, 16),
                    lines: [],
                },
            })
        case "WAREHOUSE_SHIP":
            return baseOperation({
                ...common,
                operationType: "WAREHOUSE_SHIP",
                draft: {
                    type: "WAREHOUSE_SHIP",
                    warehouseId: row.warehouse_id ?? "",
                    warehouseLabel: row.warehouse_label ?? "",
                    trackingEntries: trackingEntriesFromDto(
                        row.tracking_entries,
                    ),
                    lines: [],
                },
            })
        case "SUPPLIER_DIRECT":
            return baseOperation({
                ...common,
                operationType: "SUPPLIER_DIRECT",
                draft: {
                    type: "SUPPLIER_DIRECT",
                    trackingEntries: trackingEntriesFromDto(
                        row.tracking_entries,
                    ),
                    lines: [],
                },
            })
        case "ELECTRONIC":
            return baseOperation({
                ...common,
                operationType: "ELECTRONIC",
                lines: sourceLine(row),
                draft: {
                    type: "ELECTRONIC",
                    occurredAt: dueAt.slice(0, 16),
                    recipientMasked: "",
                    result: electronicResult(row.result),
                    lines:
                        row.sales_order_line_id &&
                        row.purchase_line_sales_allocation_id &&
                        row.quantity
                            ? [
                                  {
                                      salesOrderLineId: row.sales_order_line_id,
                                      purchaseLineSalesAllocationId:
                                          row.purchase_line_sales_allocation_id,
                                      quantity: row.quantity,
                                  },
                              ]
                            : [],
                },
            })
        case "SERVICE":
            return baseOperation({
                ...common,
                operationType: "SERVICE",
                lines: sourceLine(row),
                draft: {
                    type: "SERVICE",
                    startedAt: "",
                    endedAt: "",
                    serviceLocation: "",
                    result: "",
                    completionNote: "",
                    evidenceAttachmentId: "",
                    lines:
                        row.sales_order_line_id &&
                        row.purchase_line_sales_allocation_id &&
                        row.quantity
                            ? [
                                  {
                                      salesOrderLineId: row.sales_order_line_id,
                                      purchaseLineSalesAllocationId:
                                          row.purchase_line_sales_allocation_id,
                                      quantity: row.quantity,
                                  },
                              ]
                            : [],
                },
            })
    }
}
