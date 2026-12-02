import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import type {
    InquiryConclusion,
    InquiryFeedbackLine,
    InquiryFeedbackData,
    InquiryLine,
    InquiryPrice,
} from "../types"

export function newFeedbackPrice(terms?: Partial<FeedbackTerms>): InquiryPrice {
    return {
        price_id: crypto.randomUUID(),
        unit_price_gross: null,
        tax_rate: terms?.tax_rate === undefined ? "0.13" : terms.tax_rate,
    }
}

export function changeFeedbackConclusion(
    value: InquiryFeedbackLine,
    demand: InquiryLine,
    conclusion: InquiryConclusion,
    terms?: Partial<FeedbackTerms>,
    restorePrices?: InquiryPrice[],
): InquiryFeedbackLine {
    if (conclusion === "unavailable")
        return { ...value, conclusion, available_quantity: "0", prices: [] }
    const restoredPrices = value.prices.length
        ? value.prices
        : restorePrices?.length
          ? restorePrices
          : [newFeedbackPrice(terms)]
    if (conclusion === "partially_available") {
        // 切换为部分可供时清空默认 0 或全量需求，避免未输入前就误以为可供 0 并立即报错。
        const trimmed = value.available_quantity.trim()
        const hasPartialQuantity =
            trimmed !== "" && trimmed !== "0" && trimmed !== demand.quantity
        return {
            ...value,
            conclusion,
            available_quantity: hasPartialQuantity
                ? value.available_quantity
                : "",
            prices: restoredPrices,
        }
    }
    if (conclusion === "pending") {
        return {
            ...value,
            conclusion,
            available_quantity:
                value.conclusion === "unavailable"
                    ? "0"
                    : value.available_quantity,
            prices: value.prices.length
                ? value.prices
                : restorePrices?.length
                  ? restorePrices
                  : [],
        }
    }
    return {
        ...value,
        conclusion,
        available_quantity: demand.quantity,
        prices: restoredPrices,
    }
}

export type FeedbackIssue = { message: string; field: string }

export type FeedbackTerms = Pick<InquiryPrice, "tax_rate">

/** 从已保存的逐商品条件汇总统一项；不同值保持混合状态，不覆盖商品例外。 */
export function feedbackCommonTerms(lines: InquiryFeedbackLine[]) {
    const prices = lines
        .filter((line) => line.conclusion !== "unavailable")
        .flatMap((line) => line.prices)
    const first = prices[0]
    return {
        tax_rate: prices.every((price) => price.tax_rate === first?.tax_rate)
            ? first
                ? (first.tax_rate ?? "")
                : "0.13"
            : null,
    }
}

/** 统一设置只改指定条件，不改变供给结论、单价、数量及其他商品条件。 */
export function applyFeedbackTerms(
    lines: InquiryFeedbackLine[],
    demand: InquiryLine[],
    patch: Partial<FeedbackTerms>,
) {
    const common = feedbackCommonTerms(lines)
    return lines.map((value) => {
        const line = demand.find((item) => item.line_id === value.line_id)
        if (!line || value.conclusion === "unavailable") return value
        const prices = value.prices.length
            ? value.prices
            : [
                  newFeedbackPrice({
                      tax_rate: common.tax_rate ?? undefined,
                  }),
              ]
        return {
            ...value,
            prices: prices.map((price) => ({ ...price, ...patch })),
        }
    })
}

/** 所有报价字段直接定位到商品行。 */
export function feedbackFieldTarget(value: InquiryFeedbackLine, field: string) {
    if (
        field === "available-quantity" &&
        value.conclusion !== "partially_available"
    )
        return "conclusion"
    const price = value.prices.find((item) =>
        field.startsWith(`price-${toAutomationIdSegment(item.price_id)}-`),
    )
    return price
        ? field.replace(`price-${toAutomationIdSegment(price.price_id)}-`, "")
        : field
}
export type FeedbackTargetField =
    | "conclusion"
    | "available-quantity"
    | "public-note"
    | "gross-price"
    | "tax-rate"

/** 将单行全部校验问题按控件目标聚合，供单元格就地报错展示。 */
export function groupFeedbackIssuesByTarget(
    value: InquiryFeedbackLine,
    issues: readonly FeedbackIssue[],
): Partial<Record<FeedbackTargetField, string>> {
    const grouped: Partial<Record<FeedbackTargetField, string>> = {}
    for (const issue of issues) {
        const target = feedbackFieldTarget(
            value,
            issue.field,
        ) as FeedbackTargetField
        grouped[target] = grouped[target]
            ? `${grouped[target]}；${issue.message}`
            : issue.message
    }
    return grouped
}

/** 发布前定位常见缺项；最终权限、跨商品及费用校验仍由发布接口执行。 */
export function feedbackIssues(
    value: InquiryFeedbackLine,
    demand: InquiryLine,
): FeedbackIssue[] {
    const issues: FeedbackIssue[] = []
    const add = (message: string, field: string) =>
        issues.push({ message, field })
    if (value.conclusion === "pending") add("请选择最终供给结论", "conclusion")
    if (value.conclusion === "unavailable" && !value.public_note.trim())
        add("请填写不可供原因", "public-note")
    if (value.conclusion === "partially_available" && !value.public_note.trim())
        add("请填写缺货原因", "public-note")
    if (
        value.conclusion === "partially_available" &&
        !value.available_quantity.trim()
    ) {
        add("请填写部分可供数量", "available-quantity")
    } else if (
        value.conclusion === "available" &&
        !value.available_quantity.trim()
    ) {
        add("可供数量须等于需求；不足时请选择部分可供", "available-quantity")
    } else {
        try {
            const qty = compareDecimal(
                value.available_quantity,
                "0",
                demand.quantity_scale,
            )
            const wanted = compareDecimal(
                value.available_quantity,
                demand.quantity,
                demand.quantity_scale,
            )
            if (value.conclusion === "available" && wanted !== 0)
                add(
                    wanted > 0
                        ? `可供数量不能超过需求量 ${demand.quantity}`
                        : "可供数量须等于需求；不足时请选择部分可供",
                    "available-quantity",
                )
            if (
                value.conclusion === "partially_available" &&
                (qty <= 0 || wanted >= 0)
            )
                add("部分可供数量须大于零且少于需求", "available-quantity")
            if (
                value.conclusion === "unavailable" &&
                (qty !== 0 || value.prices.length > 0)
            )
                add("不可供商品不能保留数量或报价", "conclusion")
        } catch {
            add("请检查可供数量的格式和精度", "available-quantity")
        }
    }
    if (value.conclusion !== "unavailable" && value.conclusion !== "pending") {
        if (!value.prices.length) add("请填写供给单价", "gross-price")
        if (value.prices.length > 1)
            add("每件商品仅支持一条报价，请重新填写", "gross-price")
    }
    if (value.conclusion === "unavailable") return issues
    for (const price of value.prices) {
        const field = `price-${toAutomationIdSegment(price.price_id)}`
        try {
            if (compareDecimal(price.unit_price_gross ?? "", "0", 4) < 0)
                throw new Error()
        } catch {
            add("请填写有效的含税供给单价", `${field}-gross-price`)
        }
        try {
            if (
                compareDecimal(price.tax_rate ?? "", "0", 6) < 0 ||
                compareDecimal(price.tax_rate ?? "", "1", 6) > 0
            )
                add("税率须在 0% 至 100% 之间", `${field}-tax-rate`)
        } catch {
            add("请填写有效税率", `${field}-tax-rate`)
        }
    }
    return issues
}

export type FeedbackLineState = "complete" | "pending" | "unpriced" | "error"

/**
 * 区分「正常待定价（空单价/空税率）」与「真正存在校验错误（超量、格式错、缺必填原因等）」，
 * 避免未报价行被当成红/黄异常污染整页。
 */
export function classifyFeedbackLine(
    value: InquiryFeedbackLine,
    demand: InquiryLine,
    issues: readonly FeedbackIssue[] = feedbackIssues(value, demand),
): FeedbackLineState {
    if (issues.length === 0) return "complete"
    if (value.conclusion === "pending") return "pending"
    if (value.conclusion === "unavailable") return "error"
    const onlyBlankPriceOrTax = issues.every((issue) => {
        const target = feedbackFieldTarget(value, issue.field)
        if (target === "gross-price") {
            return !(value.prices[0]?.unit_price_gross?.trim() ?? "")
        }
        if (target === "tax-rate") {
            return !(value.prices[0]?.tax_rate?.trim() ?? "")
        }
        return false
    })
    return onlyBlankPriceOrTax ? "unpriced" : "error"
}

/** 根据常驻「可供数量」输入自动推导供给结论，并通知调用方是否在切为不供前暂存原报价。 */
export function applyAvailableQuantityChange(
    value: InquiryFeedbackLine,
    demand: InquiryLine,
    rawInput: string,
    options?: {
        terms?: Partial<FeedbackTerms>
        restorePrices?: InquiryPrice[]
    },
): { next: InquiryFeedbackLine; shouldStashPrices: boolean } {
    const cleaned = rawInput.replaceAll(",", "").trimStart()
    const trimmed = cleaned.trim()
    if (trimmed === "") {
        return {
            next: { ...value, available_quantity: "" },
            shouldStashPrices: false,
        }
    }
    if (demand.quantity_scale > 0 && trimmed.endsWith(".")) {
        return {
            next: { ...value, available_quantity: cleaned },
            shouldStashPrices: false,
        }
    }
    try {
        parseDecimal(trimmed, { maxScale: demand.quantity_scale })
    } catch {
        return {
            next: { ...value, available_quantity: cleaned },
            shouldStashPrices: false,
        }
    }
    const cmpZero = compareDecimal(trimmed, "0", demand.quantity_scale)
    const cmpDemand = compareDecimal(
        trimmed,
        demand.quantity,
        demand.quantity_scale,
    )
    if (cmpZero === 0) {
        if (demand.quantity_scale === 0) {
            return {
                next: {
                    ...value,
                    conclusion: "unavailable",
                    available_quantity: "0",
                    prices: [],
                },
                shouldStashPrices: value.prices.length > 0,
            }
        }
        return {
            next: { ...value, available_quantity: cleaned },
            shouldStashPrices: false,
        }
    }
    const restoredPrices = value.prices.length
        ? value.prices
        : options?.restorePrices?.length
          ? options.restorePrices
          : [newFeedbackPrice(options?.terms)]
    if (cmpZero > 0 && cmpDemand < 0) {
        return {
            next: {
                ...value,
                conclusion: "partially_available",
                available_quantity: cleaned,
                prices: restoredPrices,
            },
            shouldStashPrices: false,
        }
    }
    if (cmpDemand === 0) {
        return {
            next: {
                ...value,
                conclusion: "available",
                available_quantity: demand.quantity,
                prices: restoredPrices,
            },
            shouldStashPrices: false,
        }
    }
    return {
        next: {
            ...value,
            conclusion:
                value.conclusion === "unavailable" ||
                value.conclusion === "pending"
                    ? "available"
                    : value.conclusion,
            available_quantity: cleaned,
            prices: restoredPrices,
        },
        shouldStashPrices: false,
    }
}

export function finalizeAvailableQuantityBlur(
    value: InquiryFeedbackLine,
    demand: InquiryLine,
): { next: InquiryFeedbackLine; shouldStashPrices: boolean } | null {
    const trimmed = value.available_quantity.trim()
    if (!trimmed) return null
    try {
        if (
            compareDecimal(trimmed, "0", demand.quantity_scale) === 0 &&
            value.conclusion !== "unavailable"
        ) {
            return {
                next: {
                    ...value,
                    conclusion: "unavailable",
                    available_quantity: "0",
                    prices: [],
                },
                shouldStashPrices: value.prices.length > 0,
            }
        }
    } catch {
        return null
    }
    return null
}

/** 旧本地草稿的空字符串按未填写提交，非空金额仍由服务端定点数类型校验。 */
export function feedbackRequestData(
    value: InquiryFeedbackData,
): InquiryFeedbackData {
    return {
        ...value,
        fees: value.fees.map((fee) => ({
            fee_id: fee.fee_id,
            line_ids: fee.line_ids,
            public_note: fee.public_note,
            name: fee.name.trim(),
            amount_gross: fee.amount_gross.trim(),
            tax_rate: fee.tax_rate.trim(),
        })),
        lines: value.lines.map((line) => ({
            ...line,
            available_quantity: line.available_quantity.trim() || "0",
            prices: line.prices.map((price) => ({
                price_id: price.price_id,
                unit_price_gross: price.unit_price_gross?.trim() || null,
                tax_rate: price.tax_rate?.trim() || null,
            })),
        })),
    }
}
