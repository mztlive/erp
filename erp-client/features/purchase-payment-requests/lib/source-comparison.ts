import {
    clampZeroFixed,
    compactFixed,
    compareDecimal,
    divideFixed,
    minFixed,
    multiplyFixed,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import type {
    PaymentRequest,
    PurchaseSnapshot,
    PurchaseSnapshotItem,
    RequestLine,
    RequestMaterials,
    SalesFinancialSummary,
    SalesSnapshot,
} from "../types"
import {
    earliestDueDate,
    isPrepayPaymentLine,
    isUnfulfilledProgress,
} from "./review"

const MONEY_SCALE = {
    maxScale: 4,
    outputScale: 4,
    allowNegative: true,
} as const
const POSITIVE_MONEY = { maxScale: 4, outputScale: 4 } as const

export type MatchedSalesLineSummary = Readonly<{
    salesOrderId: string
    salesOrderNo: string
    salesRevisionId: string
    salesLineNo: number
    itemName: string
    specification?: string | null
    quantity: string
    unit: string
    unitPriceGross: string
    grossAmount: string
}>

export type PurchaseLineComparison = Readonly<{
    purchaseOrderId: string
    purchaseOrderNo: string
    payableAccountId: string
    item: PurchaseSnapshotItem
    matchedSalesLine: MatchedSalesLineSummary | null
    /** 销售含税单价 − 采购含税单价；为空表示费用行或未匹配到销售商品行。 */
    unitPriceDelta: string | null
    /** 采购含税单价高于对应销售含税单价（单价倒挂）。 */
    unitPriceInverted: boolean
    /** 本采购行数量大于对应销售行数量。 */
    quantityExceedsSales: boolean
}>

export type PaymentPurchaseSourceEntry = Readonly<{
    payableAccountId: string
    purchaseOrderId: string
    purchaseOrderNo: string
    version: number
    line: RequestLine
    snapshot: PurchaseSnapshot
    prepayment: boolean
    unfulfilled: boolean
    unfulfilledNonPrepay: boolean
    dueDates: readonly string[]
    earliestDueDate: string | null
    earlyBeforeDueDate: boolean
    invoiceableTotal: string | null
    invoicedTotal: string | null
    openInvoiceableTotal: string | null
    invoicedRatePercent: string | null
    uninvoiced: boolean
    linkedSales: readonly {
        salesOrderId: string
        salesRevisionId: string
        salesOrderNo: string
        revisionNo: number
        customerName: string
    }[]
    lineComparisons: readonly PurchaseLineComparison[]
    invertedLineCount: number
}>

export type PaymentSalesSourceEntry = Readonly<{
    salesOrderId: string
    salesOrderNo: string
    revisionId: string
    revisionNo: number
    customerName: string
    salesOwnerName: string | null
    contractNo: string | null
    status: string | null
    totals: { gross: string; net: string; tax: string }
    materials: SalesSnapshot["materials"]
    snapshot: SalesSnapshot
    financial: SalesFinancialSummary | null
    paymentTermName: string | null
    hasReceivableAccounts: boolean
    receivableGrossTotal: string | null
    receivedTotal: string | null
    receivableOpenTotal: string | null
    receivedRatePercent: string | null
    salesInvoicedTotal: string | null
    uncollected: boolean
    linkedPurchaseOrderIds: readonly string[]
    linkedPurchaseNos: readonly string[]
    linkedPurchaseGrossTotal: string
    linkedRequestedTotal: string
    purchaseToSalesRatioPercent: string | null
}>

export type PaymentSourceComparisonSummary = Readonly<{
    purchaseCount: number
    salesCount: number
    totalPurchaseGross: string
    totalRequestedAmount: string
    totalSalesGross: string | null
    estimatedMarginGross: string | null
    estimatedMarginRatePercent: string | null
    hasReceivableData: boolean
    totalReceivableGross: string
    totalCustomerReceived: string
    totalReceivableOpen: string
    customerReceivedRatePercent: string | null
    totalSalesInvoiced: string
    hasInvoiceData: boolean
    totalInvoiceable: string
    totalInvoiced: string
    totalOpenInvoiceable: string
    invoicedRatePercent: string | null
    invertedLineCount: number
    unfulfilledNonPrepayCount: number
    earlyDueDateCount: number
    uncollectedSalesCount: number
    uninvoicedPurchaseCount: number
    noContractSalesCount: number
    attentionCount: number
    hasSevereAttention: boolean
}>

export type PaymentSourceComparisonModel = Readonly<{
    purchases: readonly PaymentPurchaseSourceEntry[]
    sales: readonly PaymentSalesSourceEntry[]
    lineComparisons: readonly PurchaseLineComparison[]
    summary: PaymentSourceComparisonSummary
}>

export function safeRatePercent(
    numerator: string,
    denominator: string,
): string | null {
    try {
        if (compareDecimal(denominator, "0", 4) <= 0) return null
        const nonNegative = clampZeroFixed(numerator, POSITIVE_MONEY)
        const percent = divideFixed(
            multiplyFixed(nonNegative, "100", {
                leftMaxScale: 4,
                rightMaxScale: 0,
                outputScale: 4,
            }),
            denominator,
            {
                numeratorMaxScale: 4,
                denominatorMaxScale: 4,
                outputScale: 1,
            },
        )
        return minFixed(percent, "100.0", { maxScale: 1, outputScale: 1 })
    } catch {
        return null
    }
}

export function safeSignedRatePercent(
    numerator: string,
    denominator: string,
): string | null {
    try {
        if (compareDecimal(denominator, "0", 4) <= 0) return null
        const trimmed = numerator.trim()
        const negative = trimmed.startsWith("-")
        const unsigned = negative ? trimmed.slice(1) : trimmed
        const magnitude = divideFixed(
            multiplyFixed(unsigned, "100", {
                leftMaxScale: 4,
                rightMaxScale: 0,
                outputScale: 4,
            }),
            denominator,
            {
                numeratorMaxScale: 4,
                denominatorMaxScale: 4,
                outputScale: 1,
            },
        )
        if (negative && compareDecimal(magnitude, "0", 1) > 0) {
            return `-${magnitude}`
        }
        return magnitude
    } catch {
        return null
    }
}

export function formatInputTaxRate(rate?: string | null): string | null {
    const trimmed = rate?.trim()
    if (!trimmed) return null
    try {
        // 后端税率可能为小数（如 0.13）或百分数（如 13）。
        const isFraction = compareDecimal(trimmed, "1", 4) <= 0
        const value = isFraction
            ? multiplyFixed(trimmed, "100", {
                  leftMaxScale: 4,
                  rightMaxScale: 0,
                  outputScale: 2,
              })
            : trimmed
        return `${compactFixed(value)}%`
    } catch {
        return trimmed
    }
}

export function purchaseTypeLabel(value?: string | null): string | null {
    const normalized = value?.trim().toLowerCase()
    if (!normalized) return null
    const map: Record<string, string> = {
        goods: "实物采购",
        goods_service: "实物与服务",
        service: "服务采购",
        voucher: "卡券采购",
        expense: "纯费用采购",
        logistics_fee: "物流费用",
    }
    return map[normalized] ?? value ?? null
}

export function fulfillmentResponsibilityLabel(
    value?: string | null,
): string | null {
    const normalized = value?.trim().toLowerCase()
    if (!normalized) return null
    const map: Record<string, string> = {
        warehouse_inbound: "集采入仓",
        warehouse_receive: "集采入仓",
        supplier_direct: "供应商直发",
        supplier_direct_ship: "供应商直发",
        electronic_delivery: "电子交付",
        service_delivery: "服务交付",
    }
    return map[normalized] ?? value ?? null
}

export function salesStatusLabel(value?: string | null): string | null {
    const normalized = value?.trim().toLowerCase()
    if (!normalized) return null
    const map: Record<string, string> = {
        draft: "草稿",
        in_approval: "审批中",
        effective: "已生效",
        active: "已生效",
        in_execution: "履约中",
        partially_fulfilled: "部分履约",
        completed: "已完成",
        closed: "已结案",
        cancelled: "已取消",
    }
    return map[normalized] ?? value ?? null
}

function fallbackPurchaseSnapshot(
    request: PaymentRequest,
    line: RequestLine,
): PurchaseSnapshot {
    return {
        supplier_name: line.supplier_name || request.supplier_name,
        our_company_name: line.our_company_name || request.our_company_name,
        payment_term_name: line.payment_term_name,
        purchase_type: line.purchase_type,
        fulfillment_responsibility: line.fulfillment_responsibility,
        total_amount: line.total_amount,
        totals: line.purchase_totals,
        items: line.purchase_items,
    }
}

export function buildPaymentSourceComparisonModel(
    request: PaymentRequest,
    materials?: RequestMaterials | null,
): PaymentSourceComparisonModel {
    const purchasePreviewById = new Map<
        string,
        RequestMaterials["purchases"][number]
    >()
    for (const preview of request.purchase_previews ?? []) {
        purchasePreviewById.set(preview.purchase_order_id, preview)
    }
    for (const preview of materials?.purchases ?? []) {
        if (!purchasePreviewById.has(preview.purchase_order_id)) {
            purchasePreviewById.set(preview.purchase_order_id, preview)
        }
    }

    const salesPreviewMap = new Map<string, SalesSnapshot>()
    for (const sales of request.sales_previews ?? []) {
        salesPreviewMap.set(
            `${sales.sales_order_id}:${sales.revision_id}`,
            sales,
        )
    }
    for (const sales of materials?.sales ?? []) {
        const key = `${sales.sales_order_id}:${sales.revision_id}`
        if (!salesPreviewMap.has(key)) {
            salesPreviewMap.set(key, sales)
        }
    }

    const salesSummaryMap = new Map<string, SalesFinancialSummary>()
    for (const summary of request.sales_summaries ?? []) {
        salesSummaryMap.set(
            `${summary.sales_order_id}:${summary.sales_revision_id}`,
            summary,
        )
    }

    // 按行索引所有关联销售单的商品行，用于精确单价/数量对照。
    const salesLineByRevisionLineId = new Map<string, MatchedSalesLineSummary>()
    const salesLineByStableLineId = new Map<string, MatchedSalesLineSummary>()
    for (const sales of salesPreviewMap.values()) {
        for (const sLine of sales.lines) {
            const summary: MatchedSalesLineSummary = {
                salesOrderId: sales.sales_order_id,
                salesOrderNo: sales.sales_order_no,
                salesRevisionId: sales.revision_id,
                salesLineNo: sLine.line_no,
                itemName: sLine.item_name,
                specification: sLine.specification,
                quantity: sLine.quantity,
                unit: sLine.unit,
                unitPriceGross: sLine.unit_price_gross,
                grossAmount: sLine.gross_amount,
            }
            salesLineByRevisionLineId.set(
                sLine.sales_order_revision_line_id,
                summary,
            )
            if (sLine.sales_order_line_id) {
                salesLineByStableLineId.set(sLine.sales_order_line_id, summary)
            }
        }
    }

    const reviewLineByAccount = new Map(
        (request.review_lines ?? []).map((item) => [
            item.payable_account_id,
            item,
        ]),
    )

    const salesLinkedPurchases = new Map<
        string,
        { ids: string[]; nos: string[]; gross: string[]; requested: string[] }
    >()
    const allSalesPreviews = Array.from(salesPreviewMap.values())
    const allLineComparisons: PurchaseLineComparison[] = []

    const purchases: PaymentPurchaseSourceEntry[] = request.lines.map(
        (line) => {
            const previewEntry = purchasePreviewById.get(line.purchase_order_id)
            const snapshot =
                previewEntry?.snapshot ??
                fallbackPurchaseSnapshot(request, line)
            const prepayment = isPrepayPaymentLine(line)
            const unfulfilled = isUnfulfilledProgress(line.current_fulfillment)
            const unfulfilledNonPrepay = !prepayment && unfulfilled
            const reviewLine = reviewLineByAccount.get(line.payable_account_id)
            const dueDates = reviewLine?.due_dates ?? []
            const firstDue = earliestDueDate(dueDates)
            const earlyBeforeDueDate = Boolean(
                firstDue &&
                request.desired_payment_date &&
                request.desired_payment_date < firstDue,
            )

            const invoiceableTotal = line.current_invoiceable_total ?? null
            const invoicedTotal = line.current_invoiced_total ?? null
            const openInvoiceableTotal =
                line.current_open_invoiceable_total ?? null
            const invoicedRatePercent =
                invoiceableTotal != null && invoicedTotal != null
                    ? safeRatePercent(invoicedTotal, invoiceableTotal)
                    : null
            const uninvoiced = Boolean(
                invoiceableTotal != null &&
                invoicedTotal != null &&
                compareDecimal(invoiceableTotal, "0", 4) > 0 &&
                compareDecimal(invoicedTotal, "0", 4) === 0,
            )

            const linkedSales: {
                salesOrderId: string
                salesRevisionId: string
                salesOrderNo: string
                revisionNo: number
                customerName: string
            }[] = []
            const seenSalesKeys = new Set<string>()
            const explicitSources = line.sales_sources ?? []
            if (explicitSources.length > 0) {
                for (const src of explicitSources) {
                    const key = `${src.sales_order_id}:${src.sales_revision_id}`
                    if (seenSalesKeys.has(key)) continue
                    seenSalesKeys.add(key)
                    const matched = salesPreviewMap.get(key)
                    linkedSales.push({
                        salesOrderId: src.sales_order_id,
                        salesRevisionId: src.sales_revision_id,
                        salesOrderNo:
                            matched?.sales_order_no ??
                            src.sales_order_no ??
                            src.sales_order_id,
                        revisionNo:
                            matched?.revision_no ?? src.revision_no ?? 1,
                        customerName:
                            matched?.customer_name ?? src.customer_name ?? "",
                    })
                }
            } else if (allSalesPreviews.length === 1) {
                // 历史提交或单销售来源兜底。
                const only = allSalesPreviews[0]!
                const key = `${only.sales_order_id}:${only.revision_id}`
                seenSalesKeys.add(key)
                linkedSales.push({
                    salesOrderId: only.sales_order_id,
                    salesRevisionId: only.revision_id,
                    salesOrderNo: only.sales_order_no,
                    revisionNo: only.revision_no,
                    customerName: only.customer_name,
                })
            }

            for (const s of linkedSales) {
                const key = `${s.salesOrderId}:${s.salesRevisionId}`
                const bucket = salesLinkedPurchases.get(key) ?? {
                    ids: [],
                    nos: [],
                    gross: [],
                    requested: [],
                }
                bucket.ids.push(line.purchase_order_id)
                bucket.nos.push(line.purchase_order_no)
                bucket.gross.push(
                    line.current_total_amount ?? line.total_amount,
                )
                bucket.requested.push(line.requested_amount)
                salesLinkedPurchases.set(key, bucket)
            }

            const lineComparisons: PurchaseLineComparison[] =
                snapshot.items.map((item) => {
                    const matchedSalesLine =
                        (item.sales_order_revision_line_id
                            ? salesLineByRevisionLineId.get(
                                  item.sales_order_revision_line_id,
                              )
                            : undefined) ??
                        (item.sales_order_line_id
                            ? salesLineByStableLineId.get(
                                  item.sales_order_line_id,
                              )
                            : undefined) ??
                        null
                    let unitPriceDelta: string | null = null
                    let unitPriceInverted = false
                    let quantityExceedsSales = false
                    if (matchedSalesLine && item.unit_price) {
                        try {
                            unitPriceDelta = subtractFixed(
                                matchedSalesLine.unitPriceGross,
                                item.unit_price,
                                MONEY_SCALE,
                            )
                            unitPriceInverted =
                                compareDecimal(
                                    item.unit_price,
                                    matchedSalesLine.unitPriceGross,
                                    4,
                                ) > 0
                        } catch {
                            unitPriceDelta = null
                        }
                        try {
                            const qty = item.allocated_quantity || item.quantity
                            quantityExceedsSales =
                                compareDecimal(
                                    qty,
                                    matchedSalesLine.quantity,
                                    4,
                                ) > 0
                        } catch {
                            quantityExceedsSales = false
                        }
                    }
                    const entry: PurchaseLineComparison = {
                        purchaseOrderId: line.purchase_order_id,
                        purchaseOrderNo: line.purchase_order_no,
                        payableAccountId: line.payable_account_id,
                        item,
                        matchedSalesLine,
                        unitPriceDelta,
                        unitPriceInverted,
                        quantityExceedsSales,
                    }
                    allLineComparisons.push(entry)
                    return entry
                })

            const invertedLineCount = lineComparisons.filter(
                (entry) => entry.unitPriceInverted,
            ).length

            return {
                payableAccountId: line.payable_account_id,
                purchaseOrderId: line.purchase_order_id,
                purchaseOrderNo: line.purchase_order_no,
                version: previewEntry?.version ?? line.purchase_version,
                line,
                snapshot,
                prepayment,
                unfulfilled,
                unfulfilledNonPrepay,
                dueDates,
                earliestDueDate: firstDue,
                earlyBeforeDueDate,
                invoiceableTotal,
                invoicedTotal,
                openInvoiceableTotal,
                invoicedRatePercent,
                uninvoiced,
                linkedSales,
                lineComparisons,
                invertedLineCount,
            }
        },
    )

    const sales: PaymentSalesSourceEntry[] = allSalesPreviews.map((snap) => {
        const key = `${snap.sales_order_id}:${snap.revision_id}`
        const financial = salesSummaryMap.get(key) ?? null
        const bucket = salesLinkedPurchases.get(key)
        const linkedPurchaseGrossTotal = bucket?.gross.length
            ? sumFixed(bucket.gross, POSITIVE_MONEY)
            : "0.0000"
        const linkedRequestedTotal = bucket?.requested.length
            ? sumFixed(bucket.requested, POSITIVE_MONEY)
            : "0.0000"
        const hasReceivableAccounts = Boolean(
            financial?.has_receivable_accounts,
        )
        const receivableGrossTotal = financial?.receivable_gross_total ?? null
        const receivedTotal = financial?.received_total ?? null
        const receivableOpenTotal = financial?.receivable_open_total ?? null
        const receivedRatePercent =
            hasReceivableAccounts &&
            receivableGrossTotal != null &&
            receivedTotal != null
                ? safeRatePercent(receivedTotal, receivableGrossTotal)
                : null
        const uncollected = Boolean(
            hasReceivableAccounts &&
            receivableGrossTotal != null &&
            receivedTotal != null &&
            compareDecimal(receivableGrossTotal, "0", 4) > 0 &&
            compareDecimal(receivedTotal, "0", 4) === 0,
        )
        const purchaseToSalesRatioPercent = bucket?.gross.length
            ? safeRatePercent(linkedPurchaseGrossTotal, snap.totals.gross)
            : null

        return {
            salesOrderId: snap.sales_order_id,
            salesOrderNo: snap.sales_order_no,
            revisionId: snap.revision_id,
            revisionNo: snap.revision_no,
            customerName: snap.customer_name,
            salesOwnerName: snap.sales_owner_name ?? null,
            contractNo: snap.contract_no?.trim() || null,
            status: snap.status ?? null,
            totals: snap.totals,
            materials: snap.materials ?? [],
            snapshot: snap,
            financial,
            paymentTermName: financial?.payment_term_name ?? null,
            hasReceivableAccounts,
            receivableGrossTotal,
            receivedTotal,
            receivableOpenTotal,
            receivedRatePercent,
            salesInvoicedTotal: financial?.sales_invoiced_total ?? null,
            uncollected,
            linkedPurchaseOrderIds: bucket?.ids ?? [],
            linkedPurchaseNos: bucket?.nos ?? [],
            linkedPurchaseGrossTotal,
            linkedRequestedTotal,
            purchaseToSalesRatioPercent,
        }
    })

    const totalPurchaseGross = sumFixed(
        purchases.map(
            (p) => p.line.current_total_amount ?? p.line.total_amount,
        ),
        POSITIVE_MONEY,
    )
    const totalRequestedAmount = request.total_amount
    const totalSalesGross =
        sales.length > 0
            ? sumFixed(
                  sales.map((s) => s.totals.gross),
                  POSITIVE_MONEY,
              )
            : null

    let estimatedMarginGross: string | null = null
    let estimatedMarginRatePercent: string | null = null
    if (
        totalSalesGross != null &&
        compareDecimal(totalSalesGross, "0", 4) > 0
    ) {
        try {
            estimatedMarginGross = subtractFixed(
                totalSalesGross,
                totalPurchaseGross,
                MONEY_SCALE,
            )
            estimatedMarginRatePercent = safeSignedRatePercent(
                estimatedMarginGross,
                totalSalesGross,
            )
        } catch {
            estimatedMarginGross = null
            estimatedMarginRatePercent = null
        }
    }

    const salesWithReceivable = sales.filter((s) => s.hasReceivableAccounts)
    const hasReceivableData = salesWithReceivable.length > 0
    const totalReceivableGross = hasReceivableData
        ? sumFixed(
              salesWithReceivable.map((s) => s.receivableGrossTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const totalCustomerReceived = hasReceivableData
        ? sumFixed(
              salesWithReceivable.map((s) => s.receivedTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const totalReceivableOpen = hasReceivableData
        ? sumFixed(
              salesWithReceivable.map((s) => s.receivableOpenTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const totalSalesInvoiced = hasReceivableData
        ? sumFixed(
              salesWithReceivable.map((s) => s.salesInvoicedTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const customerReceivedRatePercent = hasReceivableData
        ? safeRatePercent(totalCustomerReceived, totalReceivableGross)
        : null

    const purchasesWithInvoice = purchases.filter(
        (p) => p.invoiceableTotal != null && p.invoicedTotal != null,
    )
    const hasInvoiceData = purchasesWithInvoice.length > 0
    const totalInvoiceable = hasInvoiceData
        ? sumFixed(
              purchasesWithInvoice.map((p) => p.invoiceableTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const totalInvoiced = hasInvoiceData
        ? sumFixed(
              purchasesWithInvoice.map((p) => p.invoicedTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const totalOpenInvoiceable = hasInvoiceData
        ? sumFixed(
              purchasesWithInvoice.map((p) => p.openInvoiceableTotal ?? "0"),
              POSITIVE_MONEY,
          )
        : "0.0000"
    const invoicedRatePercent = hasInvoiceData
        ? safeRatePercent(totalInvoiced, totalInvoiceable)
        : null

    const invertedLineCount = allLineComparisons.filter(
        (entry) => entry.unitPriceInverted,
    ).length
    const unfulfilledNonPrepayCount = purchases.filter(
        (p) => p.unfulfilledNonPrepay,
    ).length
    const earlyDueDateCount = purchases.filter(
        (p) => p.earlyBeforeDueDate,
    ).length
    const uncollectedSalesCount = sales.filter((s) => s.uncollected).length
    const uninvoicedPurchaseCount = purchases.filter((p) => p.uninvoiced).length
    const noContractSalesCount = sales.filter((s) => !s.contractNo).length

    const attentionCount =
        (invertedLineCount > 0 ? 1 : 0) +
        (unfulfilledNonPrepayCount > 0 ? 1 : 0) +
        (earlyDueDateCount > 0 ? 1 : 0) +
        (uncollectedSalesCount > 0 ? 1 : 0) +
        (uninvoicedPurchaseCount > 0 ? 1 : 0) +
        (noContractSalesCount > 0 ? 1 : 0)
    const hasSevereAttention = invertedLineCount > 0

    return {
        purchases,
        sales,
        lineComparisons: allLineComparisons,
        summary: {
            purchaseCount: purchases.length,
            salesCount: sales.length,
            totalPurchaseGross,
            totalRequestedAmount,
            totalSalesGross,
            estimatedMarginGross,
            estimatedMarginRatePercent,
            hasReceivableData,
            totalReceivableGross,
            totalCustomerReceived,
            totalReceivableOpen,
            customerReceivedRatePercent,
            totalSalesInvoiced,
            hasInvoiceData,
            totalInvoiceable,
            totalInvoiced,
            totalOpenInvoiceable,
            invoicedRatePercent,
            invertedLineCount,
            unfulfilledNonPrepayCount,
            earlyDueDateCount,
            uncollectedSalesCount,
            uninvoicedPurchaseCount,
            noContractSalesCount,
            attentionCount,
            hasSevereAttention,
        },
    }
}
