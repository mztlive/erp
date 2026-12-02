import {
    compactFixed,
    compareDecimal,
    divideFixed,
    multiplyFixed,
    parseDecimal,
} from "@/lib/fixed-decimal"
import {
    changeFeedbackConclusion,
    newFeedbackPrice,
    type FeedbackTerms,
} from "./feedback-editing"
import type {
    InquiryConclusion,
    InquiryFeedbackLine,
    InquiryLine,
} from "../types"

export type ParsedPasteRow = {
    rowKey: string
    sourceRowNumber: number
    rawSku: string
    lineId: string | null
    productName: string
    demandQuantity: string | null
    unitPriceGross: string | null
    taxRate: string | null
    availableQuantity: string | null
    nextConclusion: InquiryConclusion | null
    error: string | null
    warning: string | null
}

export type PasteParseResult = {
    rows: ParsedPasteRow[]
    validCount: number
    errorCount: number
}

function splitPasteColumns(line: string): string[] {
    if (line.includes("\t")) {
        return line.split("\t").map((cell) => cell.trim())
    }
    if (line.includes(",")) {
        return line.split(",").map((cell) => cell.trim())
    }
    return line.trim().split(/\s+/)
}

function isHeaderRow(columns: string[]): boolean {
    if (columns.length < 2) return false
    const first = columns[0].toLowerCase()
    const second = columns[1]
    const looksLikeSkuHeader =
        first === "sku" ||
        first === "sku_code" ||
        first.includes("sku") ||
        first.includes("编码") ||
        first.includes("货号")
    if (!looksLikeSkuHeader) return false
    try {
        parseDecimal(second.replace(/[¥￥,\s]/g, ""), { maxScale: 4 })
        return false
    } catch {
        return true
    }
}

function parsePriceCell(raw: string): string {
    const cleaned = raw.trim().replace(/[¥￥,\s]/g, "")
    if (!cleaned) throw new Error("含税单价不能为空")
    try {
        parseDecimal(cleaned, { maxScale: 4 })
    } catch {
        throw new Error("含税单价格式无效（最多 4 位小数）")
    }
    if (compareDecimal(cleaned, "0", 4) < 0) {
        throw new Error("含税单价不能为负数")
    }
    return compactFixed(cleaned)
}

function parseTaxRateCell(raw: string): string | null {
    const trimmed = raw.trim()
    if (!trimmed) return null
    const hasPercent = trimmed.endsWith("%")
    const cleaned = (hasPercent ? trimmed.slice(0, -1) : trimmed)
        .trim()
        .replace(/,/g, "")
    if (!cleaned) return null
    try {
        parseDecimal(cleaned, { maxScale: 6 })
    } catch {
        throw new Error("税率格式无效")
    }
    if (compareDecimal(cleaned, "0", 6) < 0) {
        throw new Error("税率不能为负数")
    }
    if (compareDecimal(cleaned, "100", 6) > 0) {
        throw new Error("税率不能超过 100%")
    }
    if (hasPercent) {
        return compactFixed(
            divideFixed(cleaned, "100", {
                numeratorMaxScale: 4,
                denominatorMaxScale: 0,
                outputScale: 6,
            }),
        )
    }
    if (
        compareDecimal(cleaned, "0", 6) > 0 &&
        compareDecimal(cleaned, "1", 6) < 0
    ) {
        return compactFixed(cleaned)
    }
    if (compareDecimal(cleaned, "0", 6) === 0) {
        return "0"
    }
    return compactFixed(
        divideFixed(cleaned, "100", {
            numeratorMaxScale: 4,
            denominatorMaxScale: 0,
            outputScale: 6,
        }),
    )
}

function parseQuantityCell(
    raw: string,
    demandLine: InquiryLine,
): { quantity: string; conclusion: InquiryConclusion } {
    const cleaned = raw.trim().replace(/,/g, "")
    try {
        parseDecimal(cleaned, { maxScale: demandLine.quantity_scale })
    } catch {
        throw new Error(
            `可供数量格式无效（最多 ${demandLine.quantity_scale} 位小数）`,
        )
    }
    if (compareDecimal(cleaned, "0", demandLine.quantity_scale) <= 0) {
        throw new Error("可供数量须大于 0，不供应请在表格中设为不供应")
    }
    const compared = compareDecimal(
        cleaned,
        demandLine.quantity,
        demandLine.quantity_scale,
    )
    if (compared > 0) {
        throw new Error(`可供数量超过需求量 ${demandLine.quantity}`)
    }
    return {
        quantity: compactFixed(cleaned),
        conclusion: compared < 0 ? "partially_available" : "available",
    }
}

export function formatPasteTaxPercent(rate: string): string {
    try {
        return `${compactFixed(
            multiplyFixed(rate, "100", {
                leftMaxScale: 6,
                rightMaxScale: 0,
                outputScale: 4,
            }),
        )}%`
    } catch {
        return rate
    }
}

export function parseFeedbackPasteText(
    text: string,
    demand: readonly InquiryLine[],
    currentLines: readonly InquiryFeedbackLine[],
): PasteParseResult {
    const rawLines = text
        .replace(/\r\n/g, "\n")
        .replace(/\r/g, "\n")
        .split("\n")
        .map((line) => line.trimEnd())
        .filter((line) => line.trim().length > 0)

    if (rawLines.length === 0) {
        return { rows: [], validCount: 0, errorCount: 0 }
    }

    const byExactSku = new Map<string, InquiryLine[]>()
    const byLowerSku = new Map<string, InquiryLine[]>()
    for (const item of demand) {
        const exactKey = item.sku_code.trim()
        const lowerKey = exactKey.toLowerCase()
        byExactSku.set(exactKey, [...(byExactSku.get(exactKey) ?? []), item])
        byLowerSku.set(lowerKey, [...(byLowerSku.get(lowerKey) ?? []), item])
    }
    const existingByLineId = new Map(
        currentLines.map((line) => [line.line_id, line]),
    )

    const rows: ParsedPasteRow[] = []
    rawLines.forEach((rawLine, index) => {
        const columns = splitPasteColumns(rawLine)
        if (index === 0 && isHeaderRow(columns)) return

        const sourceRowNumber = index + 1
        const rawSku = (columns[0] ?? "").trim()
        if (!rawSku) {
            rows.push({
                rowKey: `row-${sourceRowNumber}`,
                sourceRowNumber,
                rawSku: "",
                lineId: null,
                productName: "—",
                demandQuantity: null,
                unitPriceGross: null,
                taxRate: null,
                availableQuantity: null,
                nextConclusion: null,
                error: "SKU 编码不能为空",
                warning: null,
            })
            return
        }

        const matchedLines =
            byExactSku.get(rawSku) ?? byLowerSku.get(rawSku.toLowerCase()) ?? []

        if (matchedLines.length === 0) {
            rows.push({
                rowKey: `row-${sourceRowNumber}`,
                sourceRowNumber,
                rawSku,
                lineId: null,
                productName: "未匹配到商品",
                demandQuantity: null,
                unitPriceGross: null,
                taxRate: null,
                availableQuantity: null,
                nextConclusion: null,
                error: `当前需求中未找到 SKU「${rawSku}」`,
                warning: null,
            })
            return
        }

        let unitPriceGross: string | null = null
        let taxRate: string | null = null
        let parseError: string | null = null
        try {
            unitPriceGross = parsePriceCell(columns[1] ?? "")
            if (columns.length >= 3 && columns[2].trim() !== "") {
                taxRate = parseTaxRateCell(columns[2])
            }
        } catch (failure) {
            parseError =
                failure instanceof Error ? failure.message : "数值格式无效"
        }

        matchedLines.forEach((demandLine, matchIdx) => {
            const existing = existingByLineId.get(demandLine.line_id)
            let rowError = parseError
            let availableQuantity: string | null = null
            let nextConclusion: InquiryConclusion | null = null
            let warning: string | null = null

            if (!rowError && columns.length >= 4 && columns[3].trim() !== "") {
                try {
                    const parsedQty = parseQuantityCell(columns[3], demandLine)
                    availableQuantity = parsedQty.quantity
                    nextConclusion = parsedQty.conclusion
                } catch (failure) {
                    rowError =
                        failure instanceof Error
                            ? failure.message
                            : "可供数量无效"
                }
            }

            if (!rowError) {
                if (existing?.conclusion === "unavailable") {
                    warning = "当前为不供应，回填后将改为可供应"
                } else if (nextConclusion === "partially_available") {
                    warning = "部分可供，回填后请补充缺货原因"
                } else if (matchedLines.length > 1) {
                    warning = "同 SKU 匹配到多条需求行"
                }
            }

            rows.push({
                rowKey: `row-${sourceRowNumber}-${matchIdx}-${demandLine.line_id}`,
                sourceRowNumber,
                rawSku,
                lineId: demandLine.line_id,
                productName: demandLine.product_name,
                demandQuantity: demandLine.quantity,
                unitPriceGross,
                taxRate,
                availableQuantity,
                nextConclusion,
                error: rowError,
                warning,
            })
        })
    })

    const validCount = rows.filter((row) => !row.error && row.lineId).length
    const errorCount = rows.filter((row) => Boolean(row.error)).length
    return { rows, validCount, errorCount }
}

export function applyParsedPasteRows(
    lines: readonly InquiryFeedbackLine[],
    demand: readonly InquiryLine[],
    parsedRows: readonly ParsedPasteRow[],
    options: {
        markPendingAvailable: boolean
        defaultTerms?: Partial<FeedbackTerms>
    },
): { nextLines: InquiryFeedbackLine[]; appliedCount: number } {
    const demandById = new Map(demand.map((item) => [item.line_id, item]))
    const validByLineId = new Map<string, ParsedPasteRow>()
    for (const row of parsedRows) {
        if (!row.error && row.lineId && row.unitPriceGross !== null) {
            validByLineId.set(row.lineId, row)
        }
    }

    let appliedCount = 0
    const nextLines = lines.map((line) => {
        const patch = validByLineId.get(line.line_id)
        const demandLine = demandById.get(line.line_id)
        if (!patch || !demandLine || patch.unitPriceGross === null) return line

        appliedCount += 1
        let updated = line
        const targetConclusion: InquiryConclusion | null =
            patch.nextConclusion ??
            (updated.conclusion === "unavailable" ||
            (options.markPendingAvailable && updated.conclusion === "pending")
                ? "available"
                : null)

        if (targetConclusion) {
            updated = changeFeedbackConclusion(
                updated,
                demandLine,
                targetConclusion,
                options.defaultTerms,
            )
            if (
                targetConclusion === "partially_available" &&
                patch.availableQuantity !== null
            ) {
                updated = {
                    ...updated,
                    available_quantity: patch.availableQuantity,
                }
            }
        }

        const existingPrice =
            updated.prices[0] ?? newFeedbackPrice(options.defaultTerms)
        const nextTaxRate =
            patch.taxRate !== null ? patch.taxRate : existingPrice.tax_rate

        return {
            ...updated,
            prices: [
                {
                    ...existingPrice,
                    unit_price_gross: patch.unitPriceGross,
                    tax_rate: nextTaxRate,
                },
            ],
        }
    })

    return { nextLines, appliedCount }
}
