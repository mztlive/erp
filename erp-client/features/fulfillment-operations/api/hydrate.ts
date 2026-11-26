/**
 * W01 履约任务作业面 · 当前单据的明细补全（队列列表投影 → 可编辑草稿）。
 * 补全失败时保留列表投影，不让明细缺失阻断整个队列。
 */

import type { FulfillmentOperation } from "@/features/fulfillment-operations/types"
import { stripDeliveryApprovalField } from "@/features/fulfillment-operations/lib/delivery-no-approval"
import { trackingEntriesFromDto } from "@/features/fulfillment-operations/lib/tracking-entries"
import { stripPurchaseReceiptApprovalField } from "@/features/fulfillment-operations/lib/purchase-receipt-no-approval"
import {
    emptySourceLine,
    nowIso,
} from "@/features/fulfillment-operations/lib/projection"
import { apiGet } from "@/lib/api"

import {
    deliveryToOperation,
    electronicToOperation,
    serviceToOperation,
    type BackendElectronicDelivery,
    type BackendServiceFulfillment,
    receiptToOperation,
    type BackendDeliveryDetail,
    type BackendPurchaseReceiptDetail,
} from "./documents"
import { initialPacking } from "../lib/delivery-packing"
import { enrichOperationDisplay } from "./hydrate-source"

function applyPurchaseReceiptDetail(
    operation: FulfillmentOperation,
    detail: BackendPurchaseReceiptDetail,
): FulfillmentOperation {
    // PurchaseReceipt 为 NO_APPROVAL，明细补全丢弃误带的审批字段。
    const receipt = stripPurchaseReceiptApprovalField(detail.receipt)
    const lines = detail.lines.map((line) =>
        emptySourceLine({
            lineId: line.id,
            salesOrderLineId: line.purchase_order_revision_line_id,
            purchaseRevisionLineId: line.purchase_order_revision_line_id,
            remainingQuantity: line.received_quantity,
            orderedQuantity: line.received_quantity,
        }),
    )
    const draftLines = detail.lines.map((line) => ({
        purchaseRevisionLineId: line.purchase_order_revision_line_id,
        receivedQuantity: line.received_quantity,
        qualifiedQuantity: line.qualified_quantity,
        rejectedQuantity: line.rejected_quantity,
        qualityResult: line.quality_result,
    }))
    return {
        ...operation,
        editVersion: receipt.version,
        sourceVersion: String(receipt.version),
        lines,
        draft: {
            type: "RECEIPT",
            warehouseId: receipt.warehouse_id,
            warehouseLabel: "",
            occurredAt:
                operation.draft.type === "RECEIPT"
                    ? operation.draft.occurredAt
                    : nowIso().slice(0, 16),
            lines: draftLines,
        },
    }
}

function applyDeliveryDetail(
    operation: FulfillmentOperation,
    detail: BackendDeliveryDetail,
): FulfillmentOperation {
    // Delivery 为 NO_APPROVAL，明细补全丢弃误带的审批字段。
    const delivery = stripDeliveryApprovalField(detail.delivery)
    const lines = detail.lines.map((line) =>
        emptySourceLine({
            lineId: line.id,
            salesOrderLineId: line.sales_order_line_id,
            remainingQuantity: line.quantity,
            orderedQuantity: line.quantity,
            stockReservationId: line.stock_reservation_id ?? undefined,
            reservedQuantity: line.stock_reservation_id
                ? line.quantity
                : undefined,
            purchaseLineSalesAllocationId:
                line.purchase_line_sales_allocation_id ?? undefined,
        }),
    )
    if (operation.operationType === "WAREHOUSE_SHIP") {
        return {
            ...operation,
            editVersion: delivery.version,
            sourceVersion: String(delivery.version),
            lines,
            draft: {
                type: "WAREHOUSE_SHIP",
                packingUnavailableReason:
                    detail.packing_unavailable_reason ?? undefined,
                legacyTrackingNeedsAllocation:
                    !detail.packing && !!delivery.tracking_entries?.length,
                addressSnapshot: detail.address_snapshot ?? undefined,
                packing:
                    detail.packing ??
                    (detail.address_snapshot
                        ? initialPacking(detail.address_snapshot)
                        : undefined),
                warehouseId: delivery.warehouse_id ?? "",
                warehouseLabel: "",
                trackingEntries: trackingEntriesFromDto(
                    delivery.tracking_entries,
                ),
                lines: detail.lines.map((line) => ({
                    salesOrderLineId: line.sales_order_line_id,
                    stockReservationId: line.stock_reservation_id ?? "",
                    quantity: line.quantity,
                })),
            },
        }
    }
    return {
        ...operation,
        editVersion: delivery.version,
        sourceVersion: String(delivery.version),
        lines,
        draft: {
            type: "SUPPLIER_DIRECT",
            packingUnavailableReason:
                detail.packing_unavailable_reason ?? undefined,
            legacyTrackingNeedsAllocation:
                !detail.packing && !!delivery.tracking_entries?.length,
            addressSnapshot: detail.address_snapshot ?? undefined,
            packing:
                detail.packing ??
                (detail.address_snapshot
                    ? initialPacking(detail.address_snapshot)
                    : undefined),
            trackingEntries: trackingEntriesFromDto(delivery.tracking_entries),
            lines: detail.lines.map((line) => ({
                salesOrderLineId: line.sales_order_line_id,
                purchaseLineSalesAllocationId:
                    line.purchase_line_sales_allocation_id ?? "",
                quantity: line.quantity,
            })),
        },
    }
}

/** 把采购收货详情直接投影为 W01 可执行作业。 */
export async function receiptDetailToOperation(
    detail: BackendPurchaseReceiptDetail,
    sourcePermissions?: readonly string[],
): Promise<FulfillmentOperation> {
    return enrichOperationDisplay(
        applyPurchaseReceiptDetail(receiptToOperation(detail.receipt), detail),
        sourcePermissions,
    )
}

/** 把发货详情直接投影为 W01 可执行作业。 */
export async function deliveryDetailToOperation(
    detail: BackendDeliveryDetail,
    sourcePermissions?: readonly string[],
): Promise<FulfillmentOperation> {
    return enrichOperationDisplay(
        applyDeliveryDetail(deliveryToOperation(detail.delivery), detail),
        sourcePermissions,
    )
}

/**
 * 按作业类型补全当前单据明细。所有履约单据均为 NO_APPROVAL，明细不得携带审批绑定。
 *
 * @param operation 队列列表投影。
 * @returns 可编辑草稿；补全失败时返回查询错误，禁止把列表摘要当成可编辑草稿。
 */
export async function hydrateOperationDetail(
    operation: FulfillmentOperation,
): Promise<FulfillmentOperation> {
    if (operation.operationType === "RECEIPT") {
        const detail = await apiGet<BackendPurchaseReceiptDetail>(
            `/admin/purchase-receipts/${encodeURIComponent(operation.operationId)}`,
        )
        assertTaskMaterial(operation, detail.receipt)
        return enrichOperationDisplay(
            applyPurchaseReceiptDetail(operation, detail),
        )
    }
    if (
        operation.operationType === "WAREHOUSE_SHIP" ||
        operation.operationType === "SUPPLIER_DIRECT"
    ) {
        const detail = await apiGet<BackendDeliveryDetail>(
            `/admin/deliveries/${encodeURIComponent(operation.operationId)}`,
        )
        assertTaskMaterial(operation, detail.delivery)
        return enrichOperationDisplay(applyDeliveryDetail(operation, detail))
    }
    if (operation.operationType === "ELECTRONIC") {
        const material = await apiGet<BackendElectronicDelivery>(
            `/admin/electronic-deliveries/${encodeURIComponent(operation.operationId)}`,
        )
        assertTaskMaterial(operation, material)
        return enrichOperationDisplay({
            ...electronicToOperation(material),
            gate: operation.gate,
        })
    }
    if (operation.operationType === "SERVICE") {
        const material = await apiGet<BackendServiceFulfillment>(
            `/admin/service-fulfillments/${encodeURIComponent(operation.operationId)}`,
        )
        assertTaskMaterial(operation, material)
        return enrichOperationDisplay({
            ...serviceToOperation(material),
            gate: operation.gate,
        })
    }
    return enrichOperationDisplay(operation)
}

/** 精确任务读取不能用业务接口返回的新版本覆盖任务绑定版本。 */
function assertTaskMaterial(
    operation: FulfillmentOperation,
    material: { id: string; version: number },
) {
    if (
        material.id !== operation.operationId ||
        String(material.version) !== operation.sourceVersion
    )
        throw new Error("关联履约资料版本已变化，请刷新任务后重试")
}
