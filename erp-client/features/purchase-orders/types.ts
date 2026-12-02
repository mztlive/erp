import type { SalesLinePrices } from "@/lib/sales-line-prices"
import type { SourceImpactReasonView } from "@/features/purchase-orders/lib/source-impact"
/** W08 采购单 · 客户端契约类型（对齐工作面文档 §5/§8）。 */

import type { StatusTone } from "@/components/ui/status-badge"
import type { DocumentApprovalView } from "@/features/approval-workflow/types"

export type PurchaseType = "PHYSICAL" | "VIRTUAL" | "SERVICE" | "EXPENSE"

export type FulfillmentResponsibility =
    | "WAREHOUSE"
    | "SUPPLIER_DIRECT"
    | "ELECTRONIC"
    | "SERVICE"
    | "NONE"

export type PurchaseOrderStatus =
    | "DRAFT"
    | "REJECTED"
    | "PENDING_REVIEW"
    | "EFFECTIVE"
    | "PARTIAL"
    | "COMPLETED"
    | "VOID"

export type PurchaseReviewStatus = "NONE" | "PENDING" | "APPROVED" | "REJECTED"

export type PaymentGateState = "SATISFIED" | "BLOCKED" | "NOT_APPLICABLE"

export type PurchaseOrderStatusFilter = "all" | PurchaseOrderStatus

export type PurchaseOrderMetricFilter =
    | "all"
    | "pending_create"
    | "draft"
    | "review"
    | "fulfill"
    | "gate_blocked"

export const PO_STATUS_FILTER_LABEL: Record<PurchaseOrderStatusFilter, string> =
    {
        all: "全部状态",
        DRAFT: "草稿",
        REJECTED: "已驳回",
        PENDING_REVIEW: "审批中",
        EFFECTIVE: "已生效",
        PARTIAL: "部分执行",
        COMPLETED: "已完成",
        VOID: "已作废",
    }

type ActionBlocker = {
    action: string
    code: string
    message: string
}

export type PurchaseDeliveryAllocation = {
    recipient: string
    phone: string
    /** 收货地区（行政区划最末级代码），沿用销售冻结值。 */
    region_code: string
    /** 地区完整名称，由服务端按代码生成。 */
    region_name?: string
    address: string
    quantity: string
}

/** 采购单冻结的价格依据与逐行配送判定。 */
export type PurchaseDeliverySummary = Readonly<{
    priceBasis: SupplyPriceBasis
    lines: readonly Readonly<{
        salesOrderLineId: string
        templateName?: string
        freightExtra: boolean
        /** 运费另计且尚未追加物流费用采购或标记供应商不收运费。 */
        freightPending: boolean
        waiver?: Readonly<{
            reason: string
            waivedBy: string
            waivedAt: string
        }>
    }>[]
}>

export const SUPPLY_PRICE_BASIS_LABEL: Record<SupplyPriceBasis, string> = {
    DROPSHIP: "代发",
    BULK: "集采",
}

/** 发往某地区的配送判定：代发为配送/不配送，集采为包邮/运费另计/不配送。 */
export type DeliveryTerm =
    | "FREIGHT_INCLUDED"
    | "FREIGHT_EXTRA"
    | "NOT_DELIVERABLE"

/** 采购单价依据。 */
export type SupplyPriceBasis = "DROPSHIP" | "BULK"

/** 一条依据行在本方案下的配送判定。 */
export type BasisLineDelivery = Readonly<{
    /** 供给生效配送模板名称；未设置模板时为空。 */
    templateName?: string
    /** 直发方案按销售收货地区代码的判定。 */
    regionTerms: Readonly<Record<string, DeliveryTerm>>
    /** 集采入仓方案按启用仓库的判定。 */
    warehouseTerms: readonly Readonly<{
        warehouseId: string
        regionName: string
        term: DeliveryTerm
    }>[]
    /** 集采直发要求的集采起订量。 */
    bulkMinimumOrderQuantity?: string
    /** 本行供给，用于按供给汇总起订量。 */
    supplierOfferingId?: string
}>

export type PurchaseInquiryQuoteSource = Readonly<{
    inquiry_id: string
    inquiry_no?: string | null
    requirement_version: number
    feedback_round: number
    inquiry_line_id: string
    quote_id: string
    quote_revision_id: string
    quote_revision_no: number
    adopted_quantity: string | null
}>

type PurchaseOrderLineView = Readonly<{
    deliveryAllocations?: PurchaseDeliveryAllocation[]
    lineId: string
    lineType: "ITEM_SERVICE" | "LOGISTICS_FEE"
    procurementConfirmationLineId?: string
    inquiryQuoteSource?: PurchaseInquiryQuoteSource
    itemName: string
    itemSku?: string
    skuId?: string
    quantity?: string
    returnedQuantity?: string
    netEffectiveQuantity?: string
    unit?: string
    unitName?: string
    unitCostGross: string
    inputTaxRate: string
    /** 服务端按行舍入到分后的金额 */
    grossAmount: string
    netAmount: string
    taxAmount: string
    expectedDeliveryDate?: string
    /** 销售稳定行；用于对应可调整的交付安排范围。 */
    salesOrderLineId?: string
    logisticsFeeReason?: string
    salesAllocationLabel?: string
    /** 精确关联销售版本行的客户成交含税单价；未关联时缺省。 */
    salesUnitPriceGross?: string
    /** 费用行内容；商品行缺省。 */
    expense?: PurchaseExpenseDetail
    /** 费用行已确认发生时的记录。 */
    expenseOccurrence?: PurchaseExpenseOccurrence
}>

export type PurchaseExpenseCategory =
    | "logistics"
    | "printing"
    | "storage"
    | "delivery"
    | "platform_tech"
    | "offline_service"
    | "other"

export const PURCHASE_EXPENSE_CATEGORY_LABEL: Record<
    PurchaseExpenseCategory,
    string
> = {
    logistics: "物流",
    printing: "印刷",
    storage: "仓储",
    delivery: "配送",
    platform_tech: "平台技术",
    offline_service: "线下服务",
    other: "其他",
}

export type PurchaseExpenseDetail = Readonly<{
    expenseLineId: string
    category: PurchaseExpenseCategory
    description: string
    salesOrderLineId?: string
}>

export type PurchaseExpenseOccurrence = Readonly<{
    occurredOn: string
    confirmedBy: string
    evidenceAttachmentId: string
    grossAmount: string
}>

export type PurchaseSourceSalesMaterialView = Readonly<{
    fileAssetId: string
    kind: string
    fileName: string
    contentType: string
    byteSize: number
}>

/** 采购范围内可读的关联销售版本；不授予普通销售单或合同详情访问。 */
export type PurchaseSourceSalesOrderView = Readonly<{
    salesOrderId: string
    salesOrderNo: string
    statusLabel: string
    statusTone: StatusTone
    revisionId: string
    revisionNo: number
    customerName: string
    salesOwnerName?: string
    contractNo?: string
    totals: { gross: string; net: string; tax: string }
    lines: readonly Readonly<{
        salesPrices?: SalesLinePrices
        salesOrderRevisionLineId: string
        salesOrderLineId: string
        lineNo: number
        itemName: string
        specification?: string
        deliveryAllocations?: {
            recipient: string
            phone: string
            region_code?: string
            region_name?: string
            address: string
            quantity: string
        }[]
        quantity: string
        unit: string
        unitName?: string
        unitPriceGross: string
        grossAmount: string
    }>[]
    materials: readonly PurchaseSourceSalesMaterialView[]
    /** 文件包不可读取时保留销售版本和成交价，材料区独立提示。 */
    materialsUnavailable?: boolean
}>

type PrepaymentGateView = Readonly<{
    state: PaymentGateState
    message: string
    required: string
    allocated: string
    gap: string
    updatedAt: string
}>

type PayableSummaryView = Readonly<{
    payableAccountId?: string
    payableOpenAmount: string
    paidAllocatedAmount: string
    overSettledTotal: string
    returnRefundAvailableTotal?: string
    purchaseInvoiceAllocatedAmount: string
    overInvoicedTotal: string
}>

export type PurchaseReturnRefundRecord = Readonly<{
    id: string
    refundNo: string
    supplierPaymentId: string
    amount: string
    settlementMode: string
    status: string
    createdAt: string
}>

type FulfillmentSummaryView = Readonly<{
    progressLabel: string
    progressTone: StatusTone
    inboundQty: string
    shippedQty: string
    remainingQty: string
    note?: string
}>

type RelatedChangeView = Readonly<{
    changeId: string
    label: string
    statusLabel: string
    tone: StatusTone
    baseRevisionNo?: number
    createdAt?: string
}>

export type PurchaseChangeOrderSummary = Readonly<{
    id: string
    purchaseOrderId: string
    statusLabel: string
    statusTone: StatusTone
    /** 服务端状态码；审批相位只读此值与审批投影，不按仓配影响推导。 */
    statusCode: string
    /** 乐观锁版本；提交审批必须携带。 */
    version: number
    reason: string
    baseRevisionId: string
    createdAt: string
    /** 统一只读审批结构。缺省表示列表行尚未补详情。 */
    approval?: DocumentApprovalView
    /** 在途改单按当前提交预判的销售覆盖变化；未提交或终态为空。 */
    coverageEffects: readonly PurchaseChangeCoverageEffect[]
}>

/** 采购改单一行数量变化对销售覆盖的影响。 */
export type PurchaseChangeCoverageEffect = Readonly<{
    salesOrderLineId: string
    lineNo: number
    itemName: string
    baseQuantity: string
    targetQuantity: string
    salesQuantity: string
    otherCoveredQuantity: string
    /** 改后该销售行仍待覆盖数量，生效后回到供给分配。 */
    gapQuantity: string
    excessQuantity: string
}>

export type PurchaseReturnLineRow = Readonly<{
    id: string
    purchaseOrderRevisionLineId: string
    returnQuantity: string
    warehouseId?: string
    referenceUnitCostGross?: string
    lineDebitAmount?: string
}>

export type PurchaseReturnOrderRow = Readonly<{
    purchaseReturnOrderId: string
    purchaseReturnNo: string
    purchaseOrderId: string
    purchaseOrderNo?: string
    supplierName?: string
    salesReturnCaseId?: string
    salesReturnNo?: string
    returnMode: string
    returnModeLabel: string
    status: string
    statusLabel: string
    statusTone: StatusTone
    version: number
    createdAt: string
    voidReason?: string
    outboundNote?: string
    completionNote?: string
    approvalSubjectVersion: number
    debitAmount?: string
    amountAdjustmentReason?: string
    supplierConfirmation?: string
    debitPostedAmount?: string
    debitPostedAt?: number
    approval?: DocumentApprovalView
    allowedActions: readonly string[]
    lines: readonly PurchaseReturnLineRow[]
}>

type WorkflowActionView = Readonly<{
    id: string
    actionLabel: string
    actorLabel: string
    at: string
    comment?: string
}>

export type PurchaseOrderListItem = Readonly<{
    purchaseOrderId: string
    purchaseNo?: string
    draftLabel?: string
    revisionNo?: number
    status: PurchaseOrderStatus
    statusLabel: string
    statusTone: StatusTone
    reviewStatus: PurchaseReviewStatus
    reviewLabel: string
    salesOrderId: string
    salesOrderNo: string
    salesOwnerName?: string
    customerName?: string
    supplierId: string
    supplierName: string
    purchaseType: PurchaseType
    fulfillmentResponsibility: FulfillmentResponsibility
    paymentTermCode: string
    paymentTermLabel: string
    ownerUserId?: string
    ownerName: string
    /** 服务端汇总；无成本权限时为掩码标记 */
    grossAmount: string
    netAmount: string
    taxAmount: string
    costMasked: boolean
    paymentProgress: string
    invoiceProgress: string
    fulfillmentProgress: string
    payableOverSettledTotal?: string
    payableOverInvoicedTotal?: string
    paymentGate: PaymentGateState
    expectedDate?: string
    updatedAt: string
    allowedActions: readonly string[]
    actionBlockers: readonly ActionBlocker[]
}>

export type PurchaseOrderCenterView = Readonly<{
    identity: {
        purchaseOrderId: string
        purchaseNo?: string
        draftLabel?: string
        status: PurchaseOrderStatus
        statusLabel: string
        statusTone: StatusTone
        reviewStatus: PurchaseReviewStatus
        reviewLabel: string
        lockVersion: number
        currentSubmissionId?: string
        currentRevisionId?: string
        revisionNo?: number
        subjectHash?: string
    }
    header: {
        salesOrderId: string
        salesOrderNo: string
        supplierId: string
        supplierSnapshot: string
        purchaseType: PurchaseType
        fulfillmentResponsibility: FulfillmentResponsibility
        paymentTermCode: string
        paymentTermLabel: string
        ownerUserId: string
        ownerName: string
        targetWarehouseId?: string
        targetWarehouseName?: string
        submittedBy?: string
        submittedAt?: string
        expectedDate?: string
        createdAt?: string
        creationBasisId?: string
    }
    progress: {
        payment: string
        invoice: string
        fulfillment: string
        prepaymentGate: PrepaymentGateView
    }
    currentContent: {
        source: "DRAFT" | "SUBMISSION" | "REVISION"
        version: number
        subjectHash?: string
        lines: readonly PurchaseOrderLineView[]
        totals: { gross: string; net: string; tax: string }
        costMasked: boolean
    }
    allocations: readonly {
        lineId: string
        salesOrderLineLabel: string
        allocatedQuantity: string
    }[]
    sourceSalesOrder?: PurchaseSourceSalesOrderView
    /** 来源销售变更对本采购的影响；无需提示时缺省。 */
    sourceUpdate?: PurchaseSourceUpdateView
    pendingDirectReturnNumbers?: readonly string[]
    /** 选源时冻结的价格依据与配送判定；费用采购单缺省。 */
    delivery?: PurchaseDeliverySummary
    payableSummary?: PayableSummaryView
    returnRefundRecords: readonly PurchaseReturnRefundRecord[]
    fulfillmentSummary: FulfillmentSummaryView
    apiExecutions?: readonly Readonly<{
        orderId: string
        orderNo: string
        detailAvailable: boolean
        stage: string
        blocker: string | null
        currentOrderCount: number
        confirmedOrderCount: number
    }>[]
    fulfillmentQuantities?: readonly Readonly<{
        lineId: string
        productName: string | null
        unit: string | null
        unitName?: string
        orderedQuantity: string | null
        inboundQuantity: string | null
        shippedQuantity: string | null
        remainingQuantity: string | null
        blocker: string | null
    }>[]
    apiExecutionFunds?: readonly PurchaseApiExecutionFunds[]
    changes: readonly RelatedChangeView[]
    workflow: readonly WorkflowActionView[]
    allowedActions: readonly string[]
    actionBlockers: readonly ActionBlocker[]
    fieldVisibility: Record<string, "full" | "masked" | "hidden">
    /** 统一只读审批投影；缺省表示服务端未返回绑定。 */
    approval?: DocumentApprovalView
    /** 当前进行中的采购变更单；缺省表示无在途改单。 */
    activeChangeOrder?: PurchaseChangeOrderSummary | null
    /** 变更列表角色无有效范围时为 `no_scope`。 */
    emptyReason?: string | null
    /** 跨页必须回传的采购变更范围版本。 */
    scopeVersion?: string
}>

/** 由财务实际占用和资金流水生成；无权限时服务端省略整个区块。 */
export type PurchaseApiExecutionFunds = Readonly<{
    executionGroupId: string
    status:
        | "not_reserved"
        | "reserved"
        | "awaiting_debit_verification"
        | "debit_pending_settlement"
        | "partially_settled"
        | "settled"
        | "partially_returned"
        | "returned"
        | "released"
    reconciliationRequired: boolean
    approvedAmount: string
    reservedAmount: string
    verifiedDebitAmount: string
    settledAmount: string
    returnedAmount: string
    pendingReturnAmount: string | null
}>

export type SupplySourceType = "PURCHASE" | "EXISTING_STOCK"

export type InquirySourcingSource = Readonly<{
    inquiry_id: string
    requirement_version: number
    feedback_round: number
    inquiry_line_id: string
    quote_revision_id: string
    quote_revision_no: number
    valid_to: string | null
    expected_delivery_date: string
}>

export type PurchaseCreationBasis = Readonly<{
    basisId: string
    sourceType: SupplySourceType
    inquirySource?: InquirySourcingSource
    hasSourceInquiry?: boolean
    recommendationReason?: string
    workItemId: string
    salesOrderId: string
    salesOrderNo: string
    customerName: string
    contractNumber?: string
    salesOwnerName?: string
    salesOrderRevisionId: string
    supplierId: string
    supplierName: string
    stockBalanceId?: string
    warehouseId?: string
    warehouseName?: string
    sourceAvailableQuantity?: string
    purchaseType: PurchaseType
    fulfillmentResponsibility: FulfillmentResponsibility
    paymentTermCode: string
    paymentTermLabel: string
    /** 供应商经营类目；优先来自商务资料独立字段，兼容旧付款条件快照。 */
    businessCategory?: string
    /** 价格依据；现有库存为空。 */
    priceBasis?: SupplyPriceBasis
    /** 可拆入本单的销售当前版本行 */
    lines: readonly {
        salesPrices?: SalesLinePrices
        salesOrderLineId: string
        salesOrderRevisionLineId: string
        itemName: string
        itemSku?: string
        salesQuantity: string
        coveredQuantity: string
        remainingQuantity: string
        maxCreateQuantity: string
        unit: string
        unitName?: string
        quantityScale?: number | null
        unitCostGross: string
        inputTaxRate: string
        expectedDeliveryDate: string
        /** 销售对客户承诺的最晚交付日。 */
        salesDeliveryDeadline: string
        deliveryAllocations: PurchaseDeliveryAllocation[]
        assignedDeliveryAllocations: PurchaseDeliveryAllocation[]
        delivery: BasisLineDelivery
        salesAllocationLabel: string
    }[]
    estimatedGross: string
    consumed: boolean
}>

export type SavePurchaseOrderDraftInput = {
    purchaseOrderId: string
    expectedLockVersion: number
    draftEditToken: string
    paymentTermCode: string
    lines: Array<{
        lineId: string
        lineType: "ITEM_SERVICE" | "LOGISTICS_FEE"
        quantity?: string
        unitCostGross?: string
        inputTaxRate: string
        logisticsFeeReason?: string
        /** 调整后的预计交付日；未调整时缺省。 */
        expectedDeliveryDate?: string
        /** 调整后的收件分配；未调整时缺省。 */
        deliveryAllocations?: PurchaseDeliveryAllocation[]
    }>
    idempotencyKey: string
}

export type VoidPurchaseOrderInput = {
    purchaseOrderId: string
    expectedLockVersion: number
    reason: string
    idempotencyKey: string
}

export type SubmitPurchaseOrderInput = {
    resubmissionReason?: string
    purchaseOrderId: string
    expectedLockVersion: number
    expectedDraftContentHash: string
    draftEditToken: string
    paymentTermCode: string
    lines: SavePurchaseOrderDraftInput["lines"]
    idempotencyKey: string
}

export type SubmitPurchaseOrderPayload = Omit<
    SubmitPurchaseOrderInput,
    "idempotencyKey"
>

export type CreatePurchaseOrdersFromSourcingInput = {
    workItemId: string
    salesOrderId: string
    lines: Array<{
        salesOrderLineId: string
        basisId: string
        sourceType: SupplySourceType
        targetWarehouseId?: string
        targetWarehouseName?: string
        quantity: string
        expectedDeliveryDate: string
        deliveryAllocations?: PurchaseDeliveryAllocation[]
    }>
    idempotencyKey: string
}

export type CreatedPurchaseOrderDraft = {
    purchaseOrderId: string
    draftLabel: string
    lockVersion: number
}

export type CreatedStockReservation = {
    stockReservationId: string
    salesOrderLineId: string
    stockBalanceId: string
    warehouseId: string
    quantity: string
}

export type FormalActionResponse<T = unknown> =
    | { status: "succeeded"; data: T; reference: string }
    | { status: "failed"; message: string; code: string }
    | { status: "unknown"; message: string; idempotencyKey: string }

export const PURCHASE_TYPE_LABEL: Record<PurchaseType, string> = {
    PHYSICAL: "实物",
    VIRTUAL: "虚拟",
    SERVICE: "线下服务",
    EXPENSE: "费用",
}

export const FULFILLMENT_RESPONSIBILITY_LABEL: Record<
    FulfillmentResponsibility,
    string
> = {
    WAREHOUSE: "入仓",
    SUPPLIER_DIRECT: "供应商直发",
    ELECTRONIC: "电子交付",
    SERVICE: "线下服务",
    NONE: "无需履约",
}

export const PO_STATUS_LABEL: Record<PurchaseOrderStatus, string> = {
    DRAFT: "草稿",
    REJECTED: "已驳回",
    PENDING_REVIEW: "审批中",
    EFFECTIVE: "已生效",
    PARTIAL: "部分执行",
    COMPLETED: "已完成",
    VOID: "已作废",
}

export const PO_STATUS_TONE: Record<PurchaseOrderStatus, StatusTone> = {
    DRAFT: "neutral",
    REJECTED: "destructive",
    PENDING_REVIEW: "warning",
    EFFECTIVE: "success",
    PARTIAL: "info",
    COMPLETED: "success",
    VOID: "neutral",
}

export const REVIEW_STATUS_LABEL: Record<PurchaseReviewStatus, string> = {
    NONE: "—",
    PENDING: "审批中",
    APPROVED: "已通过",
    REJECTED: "已驳回",
}

/** 采购付款条件只暴露可形成计划付款日的受控代码。 */
export { SUPPLIER_PAYMENT_TERM_OPTIONS as PAYMENT_TERM_OPTIONS } from "@/lib/business-options"

/** 来源销售变更对采购的影响（第一期 §6.3 第 10 条）。 */
export type PurchaseSourceUpdateView = {
    returnHandling?: import("./direct-return-types").DirectReturnPlan
    /** 采购依据待更新：存在未处理且仍受影响的依据更新记录。 */
    affected: boolean
    /** 草稿已按新销售版本修改，重新提交审批后处理完成。 */
    awaitingSubmission: boolean
    /** 未处理记录版本，登记维持原采购时回传。 */
    recordVersion?: number
    blocksPayment: boolean
    reasons: SourceImpactReasonView[]
    purchaseSalesRevisionNo?: number
    currentSalesRevisionNo?: number
    /** 采购引用的销售版本已不是当前版本。 */
    salesRevisionOutdated: boolean
    lastResolutionLabel?: string
    lastMaintainNote?: string
}
