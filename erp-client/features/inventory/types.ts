/** W10 库存台账 · 客户端契约类型 */

import type { DocumentApprovalView } from "@/features/approval-workflow/types"

export type InventoryView =
    | "balance"
    | "movement"
    | "reservation"
    | "adjustment"

export type InventoryAvailability = "all" | "positive" | "zero" | "reserved"

export type InventoryQuery = {
    view: InventoryView
    q?: string
    warehouseId?: string
    skuId?: string
    salesOrderLineId?: string
    availability?: InventoryAvailability
    movementType?: string[]
    occurredFrom?: string
    occurredTo?: string
    cursor?: string
    pageSize: number
    sort: string[]
    adjustmentId?: string
    balanceId?: string
    operatorUserIds?: string
    applicantUserIds?: string
    handlerUserIds?: string
    scopeVersion?: string
}

type AllowedAction = "CREATE_ADJUSTMENT"

type ActionBlocker = Readonly<{
    action: AllowedAction | string
    code: string
    message: string
}>

export type StockBalanceRow = Readonly<{
    balanceId: string
    warehouseId: string
    warehouseCode: string
    warehouseName: string
    skuId: string
    skuCode: string
    skuName: string
    specSummary: string
    baseUnit: string
    onHandQuantity: string
    reservedQuantity: string
    availableQuantity: string
    lockVersion: string
    lastMovementId: string
    lastMovementAt: string
    lastMovementTypeLabel: string
    availability: "positive" | "zero" | "reserved"
    statusLabel: string
    statusTone: "success" | "destructive" | "warning" | "info" | "neutral"
    hasActiveReservation: boolean
    stockKind: "OWN_PHYSICAL"
    allowedActions: readonly AllowedAction[]
    actionBlockers: readonly ActionBlocker[]
}>

export type StockMovementRow = Readonly<{
    movementId: string
    balanceId: string
    warehouseId: string
    warehouseName: string
    skuId: string
    skuCode: string
    skuName: string
    baseUnit: string
    movementType: string
    movementTypeLabel: string
    direction: "increase" | "decrease"
    quantity: string
    occurredAt: string
    recordedAt: string
    recordedByLabel: string
    sourceDocumentType: string
    sourceDocumentId: string
    sourceDocumentNo: string
    sourceHref?: string
    reverseOfMovementId?: string
    reversedByMovementId?: string
}>

export type StockReservationRow = Readonly<{
    reservationId: string
    balanceId: string
    warehouseId: string
    warehouseName: string
    skuId: string
    skuCode: string
    skuName: string
    baseUnit: string
    salesOrderId: string
    salesOrderNo: string
    salesOrderLineId: string
    salesOrderLineLabel: string
    purchaseAllocationId?: string
    inboundSourceDocumentNo?: string
    establishedQuantity: string
    consumedQuantity: string
    releasedQuantity: string
    remainingQuantity: string
    status: string
    statusLabel: string
    statusTone: "success" | "warning" | "info" | "neutral" | "destructive"
    establishedAt: string
    fulfillmentHref?: string
}>

/** 合同 §4.4 库存调整生命周期。页面不得再展示旧复核旁路状态。 */
export type StockAdjustmentStatus =
    | "DRAFT"
    | "IN_APPROVAL"
    | "REJECTED"
    | "POSTED"

export type StockAdjustmentRow = Readonly<{
    adjustmentId: string
    adjustmentNo: string
    balanceId: string
    warehouseId: string
    warehouseName: string
    skuId: string
    skuCode: string
    skuName: string
    baseUnit: string
    reasonType: string
    reasonTypeLabel: string
    direction: "increase" | "decrease"
    quantity: string
    status: StockAdjustmentStatus | string
    statusLabel: string
    statusTone: "neutral" | "warning" | "info" | "success" | "destructive"
    operatorLabel: string
    applicantLabel?: string
    currentNodeLabel?: string
    currentAssigneeLabel?: string
    postedAt?: string
    createdAt: string
    note?: string
}>

type InventoryMetrics = Readonly<{
    balanceDimensionCount: number
    reservedDimensionCount: number
    zeroAvailableDimensionCount: number
    pendingAdjustmentCount: number
}>

type InventoryEmptyReason =
    | "NO_DATA"
    | "FILTER_NO_RESULT"
    | "NO_DATA_SCOPE"
    | "PERMISSION_REVOKED"

export type InventoryListView = Readonly<{
    view: InventoryView
    metrics: InventoryMetrics
    balances: readonly StockBalanceRow[]
    movements: readonly StockMovementRow[]
    reservations: readonly StockReservationRow[]
    adjustments: readonly StockAdjustmentRow[]
    total: number
    /** 当前服务端快照中的游标；空字符串表示第一页。 */
    cursor: string
    nextCursor?: string
    previousCursor?: string
    pageSize: number
    sort: readonly string[]
    filterSummary: string
    permissionVersion: string
    dataWatermark: string
    lastMovementWatermark: string
    queriedAt: string
    /** 仅由目标库存视图请求成功与否确认，不得从仓库选项目录推断。 */
    hasWarehouseScope: boolean
    scopeVersion?: string
    moduleAllowed: boolean
    canExport: boolean
    emptyReason?: InventoryEmptyReason
    excludedKindsNote: string
    openingStockNote: string
}>

export type BalanceDetailView = Readonly<{
    balance: StockBalanceRow
    recentMovements: readonly StockMovementRow[]
    reservations: readonly StockReservationRow[]
    sourceDocuments: readonly {
        documentType: string
        documentId: string
        documentNo: string
        label: string
        href?: string
        workspaceId?: string
    }[]
    pendingAdjustments: readonly StockAdjustmentRow[]
    queriedAt: string
}>

export type AdjustmentReasonType =
    | "COUNT_GAIN"
    | "COUNT_LOSS"
    | "DAMAGE"
    | "OTHER"

/** 库存调整普通撤回的服务端运行时令牌。禁止从实例摘要拼装或转换版本。 */
export type StockAdjustmentCancelCommand = Readonly<{
    expectedVersion: string
    approvalProcessInstanceId: string
    expectedSubjectVersion: string
    expectedInstanceVersion: string
    expectedExecutionVersion: string
    expectedTaskVersion: string | null
}>

/** 库存调整草稿提交的服务端令牌。 */
export type StockAdjustmentSubmitCommand = Readonly<{
    expectedVersion: string
    expectedSubjectVersion: string
}>

export type StockAdjustmentApprovalView = DocumentApprovalView &
    Readonly<{
        submitCommand?: StockAdjustmentSubmitCommand
        cancelCommand?: StockAdjustmentCancelCommand
    }>

export type AdjustmentDraftView = Readonly<{
    stockAdjustmentId: string
    lineId: string
    adjustmentNo: string
    balanceId: string
    warehouseId: string
    warehouseName: string
    skuId: string
    skuCode: string
    skuName: string
    baseUnit: string
    reasonType: AdjustmentReasonType
    reasonTypeLabel: string
    direction: "increase" | "decrease"
    quantity: string
    note: string
    occurredAt: string
    status: string
    statusLabel: string
    balanceLockVersion: string
    operatorLabel: string
    segregationNote: string
    approval?: StockAdjustmentApprovalView
}>

export type AdjustmentDetailView = Readonly<{
    adjustment: StockAdjustmentRow
    approval: StockAdjustmentApprovalView
    queriedAt: string
}>

export type CancelStockAdjustmentApprovalResult = Readonly<{
    stockAdjustmentId: string
    status: string
}>

export type AdjustmentSubmitResponse =
    | {
          status: "succeeded"
          outcome: {
              kind: "SUBMITTED_FOR_APPROVAL"
              stockAdjustmentId: string
              adjustmentNo: string
              nextResponsible?: string
              currentNodeLabel?: string
              reference: string
              submittedAt: string
              balanceLockVersion?: string
          }
      }
    | {
          status: "failed"
          code: string
          message: string
          latestLockVersion?: string
      }
    | {
          status: "unknown"
          message: string
          idempotencyKey: string
      }

export const REASON_TYPE_OPTIONS: readonly {
    value: AdjustmentReasonType
    label: string
    direction: "increase" | "decrease"
}[] = [
    { value: "COUNT_GAIN", label: "盘盈", direction: "increase" },
    { value: "COUNT_LOSS", label: "盘亏", direction: "decrease" },
    { value: "DAMAGE", label: "损坏", direction: "decrease" },
    { value: "OTHER", label: "其他", direction: "decrease" },
] as const

export const AVAILABILITY_LABEL: Record<InventoryAvailability, string> = {
    all: "全部",
    positive: "有可用",
    zero: "零可用",
    reserved: "有预占",
}

export const VIEW_LABEL: Record<InventoryView, string> = {
    balance: "余额",
    movement: "流水",
    reservation: "销售预占",
    adjustment: "调整记录",
}

/** 流水类型枚举 → 中文（界面与导出摘要共用，禁止原值上屏）。 */
export const MOVEMENT_TYPE_LABEL: Record<string, string> = {
    PURCHASE_RECEIPT: "采购入库",
    WAREHOUSE_DISPATCH: "仓库发出",
    SALES_RETURN_IN: "销售退货入库",
    PURCHASE_RETURN_OUT: "采购退货出库",
    RESERVATION_ESTABLISH: "建立预占",
    RESERVATION_CONSUME: "消耗预占",
    STOCK_ADJUSTMENT: "库存调整",
    OPENING_IMPORT: "期初导入",
}
