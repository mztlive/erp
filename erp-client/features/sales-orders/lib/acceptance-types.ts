/** W06 客户验收 — client contract types */

export type FulfillmentFactType =
    | "WAREHOUSE_SHIP"
    | "SUPPLIER_DIRECT"
    | "ELECTRONIC"
    | "SERVICE"

export type AcceptanceStatus = "DRAFT" | "POSTED" | "REVERSED"

type AllocationDirection = "APPLY" | "REVERSE"

export type AcceptanceEligibleFact = {
    deliveryId?: string
    fulfillmentLineId: string
    fulfillmentFactType: FulfillmentFactType
    fulfillmentNo: string
    salesOrderLineId: string
    lineNo: number
    itemSnapshot: string
    unitCode: string
    unitName?: string
    occurredAt: string
    /** 服务端扣除冲正后的有效履约数量 */
    netSuccessfulQuantity: string
    /** 服务端 APPLY − REVERSE 净分配 */
    netAcceptedAllocatedQuantity: string
    /** 服务端已由未作废异常/退货单释放的数量 */
    exceptionReleasedQuantity: string
    /** 服务端守恒：本次最多可验收 */
    eligibleQuantity: string
    returnableQuantity?: string
    /** 是否为售后补发/重做批次 */
    isReship: boolean
    /** 若为补发批次，指向来源异常/退货处理单 */
    reshipReturnCaseId?: string
    sourcePurchaseOrderId?: string
    sourcePurchaseOrderNo?: string
    sourceSupplierName?: string
    sourceProcurementOwnerUserId?: string
    sourceProcurementOwnerName?: string
    sourcePurchaseResolutionError?: string
    trackingEntries?: Array<{
        salesOrderLineId: string
        trackingNo: string
        carrier?: string
    }>
}

type AcceptanceAllocationRecord = {
    fulfillmentLineId: string
    fulfillmentNo: string
    fulfillmentFactType: FulfillmentFactType
    salesOrderLineId: string
    direction: AllocationDirection
    allocatedQuantity: string
}

type AcceptanceLineRecord = {
    salesOrderLineId: string
    lineNo: number
    itemSnapshot: string
    unitCode: string
    unitName?: string
    acceptedQuantity: string
    reason?: string
    allocations: AcceptanceAllocationRecord[]
}

export type AcceptanceHistoryItem = {
    acceptanceId: string
    acceptanceNo: string
    status: Extract<AcceptanceStatus, "POSTED" | "REVERSED">
    acceptedAt: string
    postedAt: string
    evidenceAttachmentId?: string
    lines: AcceptanceLineRecord[]
    recordedBy: string
    version: number
    comment?: string
    reversalOfAcceptanceId?: string
    reversedByAcceptanceId?: string
}

export type AcceptanceDraftLine = {
    salesOrderLineId: string
    acceptedQuantity: string
    reason: string
    allocations: Array<{
        fulfillmentLineId: string
        fulfillmentFactType: FulfillmentFactType
        allocatedQuantity: string
    }>
}

type AcceptanceDraft = {
    acceptanceDraftId: string
    draftVersion: number
    salesOrderId: string
    acceptedAt: string
    comment: string
    lines: AcceptanceDraftLine[]
    updatedAt: string
}

export type AcceptanceSalesLineGroup = {
    salesOrderLineId: string
    lineNo: number
    itemSnapshot: string
    unitCode: string
    unitName?: string
    skuId?: string
    requiredQuantity: string
    /** 服务端净已验收 */
    netAcceptedQuantity: string
    fulfillmentFacts: AcceptanceEligibleFact[]
}

export type CustomerAcceptanceWorkspaceView = {
    salesOrder: {
        id: string
        salesOrderNo: string
        businessType: "GOODS_SERVICE" | "CARD_VOUCHER"
        customerLabel: string
        commercialStatus: string
        commercialStatusTone: string
        fulfillmentProgress: string
        collectionProgress: string
        invoiceProgress: string
        lockVersion: number
        factsUpdatedAt: string
        ownerUserId?: string
        ownerName?: string
    }
    freshness: {
        factsUpdatedAt: string
        state: "fresh" | "syncing" | "failed"
    }
    metrics: {
        eligibleFulfillmentCount: number
        eligibleQuantityByUnit: Array<{ unitCode: string; quantity: string }>
        overdueLineCount: number
    }
    salesLines: AcceptanceSalesLineGroup[]
    draft: AcceptanceDraft | null
    history: AcceptanceHistoryItem[]
    permissions: {
        allowedActions: string[]
        actionBlockers: Array<{ action: string; code: string; message: string }>
        fieldVisibility: Record<string, "full" | "masked" | "hidden">
    }
    /** 从统一工作台进入时已由前端与服务端共同校验的正式任务身份。 */
    workItem: {
        id: string
        expectedTaskVersion: number
    } | null
    /** 工作项身份、处理器或状态不满足 W06 合同时的阻断（fail-closed）。 */
    workItemConfigBlocker: string | null
}

export type PostAcceptanceInput = {
    evidenceFile?: File | null
    workItemId?: string
    expectedTaskVersion?: number
    salesOrderId: string
    acceptanceDraftId: string
    expectedDraftVersion: number
    expectedSalesOrderLockVersion: number
    idempotencyKey: string
    acceptedAt: string
    comment: string
    lines: AcceptanceDraftLine[]
}

export type PostAcceptanceResult =
    | {
          status: "succeeded"
          acceptanceNo: string
          acceptanceId: string
          remainingEligibleCount: number
          remainingEligibleByUnit: Array<{ unitCode: string; quantity: string }>
      }
    | {
          status: "unknown"
          message: string
          idempotencyKey: string
      }
    | {
          status: "failed"
          message: string
      }

export type ReverseAcceptanceInput = {
    salesOrderId: string
    acceptanceId: string
    originalAcceptanceNo: string
    expectedAcceptanceVersion: number
    reasonText: string
    idempotencyKey: string
}

export type ReverseAcceptanceResult =
    | {
          status: "succeeded"
          reverseAcceptanceNo: string
          reverseAcceptanceId: string
          originalAcceptanceNo: string
      }
    | { status: "failed"; message: string }

export type SaveAcceptanceDraftInput = {
    salesOrderId: string
    acceptanceDraftId?: string
    expectedDraftVersion?: number
    acceptedAt: string
    comment: string
    lines: AcceptanceDraftLine[]
}

export const FULFILLMENT_TYPE_LABEL: Record<FulfillmentFactType, string> = {
    WAREHOUSE_SHIP: "仓发",
    SUPPLIER_DIRECT: "代发",
    ELECTRONIC: "电子交付",
    SERVICE: "服务履约",
}

export const SKIP_DECISION = "SKIP" as const

export type AcceptanceBatchDecision = "PASS" | typeof SKIP_DECISION
