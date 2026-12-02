import {
    compactFixed,
    compareDecimal,
    divideFixed,
    multiplyFixed,
    parseDecimal,
    subtractFixed,
} from "@/lib/fixed-decimal"
import { deliveryProgress } from "./delivery-progress"
import { feedbackLineSubtotal } from "./feedback-summary"
import {
    INQUIRY_CONCLUSION_LABEL,
    type InquiryConclusion,
    type InquiryFeedback,
    type InquiryFeedbackLine,
    type InquiryLine,
} from "../types"

export type PriceMarginInfo = Readonly<{
    marginAmount: string
    marginRatePercent: string | null
    inverted: boolean
}>

export type LineRoundDiff = Readonly<{
    priceDelta: string | null
    previousPrice: string | null
    currentPrice: string | null
    conclusionChanged: Readonly<{
        from: InquiryConclusion
        to: InquiryConclusion
        label: string
    }> | null
    quantityChanged: Readonly<{
        from: string
        to: string
    }> | null
    isNewLine: boolean
    changed: boolean
}>

export type AnalyzedInquiryProduct = Readonly<{
    index: number
    line: InquiryLine
    result?: InquiryFeedbackLine
    previousResult?: InquiryFeedbackLine
    primaryPrice: string | null
    margin: PriceMarginInfo | null
    diff: LineRoundDiff | null
    shortage: string | null
    subtotal: string | null
    hasDeliveryAttention: boolean
}>

export type ProductFilterKind =
    | "all"
    | "available"
    | "partially_available"
    | "unavailable"
    | "inverted"
    | "delivery_attention"
    | "changed"

export type ProductSortKind =
    | "default"
    | "subtotal_desc"
    | "unit_price_desc"
    | "margin_rate_asc"
    | "shortage_desc"

function validNonNegativeDecimal(
    value: string | null | undefined,
    maxScale = 6,
): string | null {
    const trimmed = value?.trim() ?? ""
    if (!trimmed) return null
    try {
        parseDecimal(trimmed, { maxScale })
        return trimmed
    } catch {
        return null
    }
}

/** 计算单价维度的毛利额、毛利率（%）与价格倒挂标记，全程使用定点数。 */
export function computePriceMargin(
    referencePriceGross: string | null | undefined,
    supplyPriceGross: string | null | undefined,
): PriceMarginInfo | null {
    const reference = validNonNegativeDecimal(referencePriceGross, 6)
    const supply = validNonNegativeDecimal(supplyPriceGross, 6)
    if (!reference || !supply) return null

    const rawMargin = subtractFixed(reference, supply, {
        maxScale: 6,
        outputScale: 4,
    })
    const marginAmount = compactFixed(rawMargin)
    const inverted = compareDecimal(supply, reference, 6) > 0

    let marginRatePercent: string | null = null
    if (compareDecimal(reference, "0", 6) > 0) {
        const isNegative = compareDecimal(rawMargin, "0", 6) < 0
        const absMargin = isNegative ? rawMargin.slice(1) : rawMargin
        const scaled = multiplyFixed(absMargin, "100", {
            leftMaxScale: 6,
            rightMaxScale: 0,
            outputScale: 6,
        })
        const absRate = divideFixed(scaled, reference, {
            numeratorMaxScale: 6,
            denominatorMaxScale: 6,
            outputScale: 2,
        })
        marginRatePercent =
            isNegative && compareDecimal(absRate, "0", 2) > 0
                ? `-${absRate}`
                : absRate
    }

    return {
        marginAmount,
        marginRatePercent,
        inverted,
    }
}

/** 从历史反馈中找到紧邻当前轮次的上一轮反馈。 */
export function findPreviousFeedback(
    feedbacks: readonly InquiryFeedback[],
    currentRound: number,
): InquiryFeedback | undefined {
    return feedbacks
        .filter((item) => item.round < currentRound)
        .sort((left, right) => right.round - left.round)[0]
}

function primarySupplyPrice(
    result: InquiryFeedbackLine | undefined,
): string | null {
    if (!result || result.conclusion === "unavailable") return null
    return validNonNegativeDecimal(result.prices[0]?.unit_price_gross, 6)
}

function quantitiesDiffer(
    previousQuantity: string,
    currentQuantity: string,
    scale: number,
): boolean {
    try {
        return (
            compareDecimal(
                previousQuantity.trim(),
                currentQuantity.trim(),
                Math.max(scale, 6),
            ) !== 0
        )
    } catch {
        return previousQuantity.trim() !== currentQuantity.trim()
    }
}

/** 计算单行反馈相对于上一轮反馈的价差、结论及可供数量变更。 */
export function diffInquiryLine(
    line: InquiryLine,
    currentResult: InquiryFeedbackLine | undefined,
    previousResult: InquiryFeedbackLine | undefined,
    hasPreviousFeedback: boolean,
): LineRoundDiff | null {
    if (!hasPreviousFeedback || !currentResult) return null

    if (!previousResult) {
        return {
            priceDelta: null,
            previousPrice: null,
            currentPrice: primarySupplyPrice(currentResult),
            conclusionChanged: null,
            quantityChanged: null,
            isNewLine: true,
            changed: true,
        }
    }

    const previousPrice = primarySupplyPrice(previousResult)
    const currentPrice = primarySupplyPrice(currentResult)

    let priceDelta: string | null = null
    if (previousPrice && currentPrice) {
        const rawDelta = subtractFixed(currentPrice, previousPrice, {
            maxScale: 6,
            outputScale: 4,
        })
        if (compareDecimal(rawDelta, "0", 6) !== 0) {
            priceDelta = compactFixed(rawDelta)
        }
    }

    const conclusionChanged =
        previousResult.conclusion !== currentResult.conclusion
            ? {
                  from: previousResult.conclusion,
                  to: currentResult.conclusion,
                  label: `${INQUIRY_CONCLUSION_LABEL[previousResult.conclusion]} → ${INQUIRY_CONCLUSION_LABEL[currentResult.conclusion]}`,
              }
            : null

    const quantityChanged = quantitiesDiffer(
        previousResult.available_quantity,
        currentResult.available_quantity,
        line.quantity_scale,
    )
        ? {
              from: compactFixed(previousResult.available_quantity.trim()),
              to: compactFixed(currentResult.available_quantity.trim()),
          }
        : null

    return {
        priceDelta,
        previousPrice,
        currentPrice,
        conclusionChanged,
        quantityChanged,
        isNewLine: false,
        changed: Boolean(priceDelta || conclusionChanged || quantityChanged),
    }
}

/** 汇总所有需求行的毛利、缺口、小计、配送待核对与上轮对比数据。 */
export function analyzeInquiryProducts(
    lines: readonly InquiryLine[],
    feedback?: InquiryFeedback,
    previousFeedback?: InquiryFeedback,
): AnalyzedInquiryProduct[] {
    const currentById = new Map(
        feedback?.data.lines.map((item) => [item.line_id, item]),
    )
    const previousById = new Map(
        previousFeedback?.data.lines.map((item) => [item.line_id, item]),
    )
    const hasPreviousFeedback = Boolean(feedback && previousFeedback)

    return lines.map((line, index) => {
        const result = currentById.get(line.line_id)
        const previousResult = previousById.get(line.line_id)
        const primaryPrice = primarySupplyPrice(result)
        const margin = computePriceMargin(
            line.sales_reference_price_gross,
            primaryPrice,
        )
        const diff = diffInquiryLine(
            line,
            result,
            previousResult,
            hasPreviousFeedback,
        )

        let shortage: string | null = null
        if (result) {
            try {
                if (
                    compareDecimal(
                        line.quantity,
                        result.available_quantity,
                        line.quantity_scale,
                    ) > 0
                ) {
                    shortage = subtractFixed(
                        line.quantity,
                        result.available_quantity,
                        {
                            maxScale: line.quantity_scale,
                            outputScale: line.quantity_scale,
                        },
                    )
                }
            } catch {
                shortage = null
            }
        }

        const subtotal = result ? feedbackLineSubtotal(result, line) : null
        const progress = deliveryProgress(line)
        const hasDeliveryAttention =
            !progress.complete || Boolean(progress.overAllocated)

        return {
            index,
            line,
            result,
            previousResult,
            primaryPrice,
            margin,
            diff,
            shortage,
            subtotal,
            hasDeliveryAttention,
        }
    })
}

function compareNullableDecimalDesc(
    left: string | null,
    right: string | null,
    maxScale: number,
): number {
    if (left == null && right == null) return 0
    if (left == null) return 1
    if (right == null) return -1
    return compareDecimal(right, left, maxScale)
}

function compareMarginAsc(
    left: AnalyzedInquiryProduct,
    right: AnalyzedInquiryProduct,
): number {
    if (left.margin == null && right.margin == null) return 0
    if (left.margin == null) return 1
    if (right.margin == null) return -1
    if (left.margin.inverted !== right.margin.inverted) {
        return left.margin.inverted ? -1 : 1
    }
    if (
        left.margin.marginRatePercent != null &&
        right.margin.marginRatePercent != null
    ) {
        const cmp = compareDecimal(
            left.margin.marginRatePercent,
            right.margin.marginRatePercent,
            2,
        )
        if (cmp !== 0) return cmp
    } else if (left.margin.marginRatePercent != null) {
        return -1
    } else if (right.margin.marginRatePercent != null) {
        return 1
    }
    return compareDecimal(
        left.margin.marginAmount,
        right.margin.marginAmount,
        6,
    )
}

export function matchesProductFilter(
    item: AnalyzedInquiryProduct,
    filter: ProductFilterKind,
): boolean {
    switch (filter) {
        case "all":
            return true
        case "available":
            return item.result?.conclusion === "available"
        case "partially_available":
            return item.result?.conclusion === "partially_available"
        case "unavailable":
            return item.result?.conclusion === "unavailable"
        case "inverted":
            return item.margin?.inverted === true
        case "delivery_attention":
            return item.hasDeliveryAttention
        case "changed":
            return item.diff?.changed === true
    }
}

export function filterAndSortInquiryProducts(
    items: readonly AnalyzedInquiryProduct[],
    options: {
        filter: ProductFilterKind
        search: string
        sort: ProductSortKind
    },
): AnalyzedInquiryProduct[] {
    const needle = options.search.trim().toLowerCase()
    const filtered = items.filter((item) => {
        if (!matchesProductFilter(item, options.filter)) return false
        if (!needle) return true
        return (
            item.line.product_name.toLowerCase().includes(needle) ||
            item.line.sku_code.toLowerCase().includes(needle) ||
            item.line.specification.toLowerCase().includes(needle)
        )
    })

    if (options.sort === "default") return filtered

    return [...filtered].sort((left, right) => {
        let cmp = 0
        switch (options.sort) {
            case "subtotal_desc":
                cmp = compareNullableDecimalDesc(
                    left.subtotal,
                    right.subtotal,
                    2,
                )
                break
            case "unit_price_desc":
                cmp = compareNullableDecimalDesc(
                    left.primaryPrice,
                    right.primaryPrice,
                    6,
                )
                break
            case "margin_rate_asc":
                cmp = compareMarginAsc(left, right)
                break
            case "shortage_desc":
                cmp = compareNullableDecimalDesc(
                    left.shortage,
                    right.shortage,
                    6,
                )
                break
        }
        return cmp !== 0 ? cmp : left.index - right.index
    })
}
