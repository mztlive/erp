import { clipboardRows } from "@/lib/clipboard-rows"
import { compactFixed, compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import type { InquiryLine } from "../types"
import { inquiryDateInput, inquiryDateSeconds } from "./format"

export type DemandPasteMode = "sku" | "sequence"

export type DemandSequenceField =
    | "quantity"
    | "sales_reference_price_gross"
    | "delivery_due_at"

export type DemandPastePreviewRow = {
    id: string
    sourceLineNumber: number
    rawSku?: string
    lineId?: string
    productName: string
    skuCode: string
    currentQuantity: string
    nextQuantity?: string
    currentPrice: string | null
    nextPrice?: string | null
    currentDueDate: string
    nextDueDate?: string
    nextDueAt?: number
    status: "update" | "unchanged" | "unmatched" | "error"
    error?: string
}

export type DemandPastePreview = {
    mode: DemandPasteMode
    sequenceField: DemandSequenceField
    rows: DemandPastePreviewRow[]
    updateCount: number
    unchangedCount: number
    errorCount: number
}

const DATE_CELL_RE = /^\d{4}[-/.]\d{1,2}[-/.]\d{1,2}$/

function normalizePasteDate(raw: string): { label: string; seconds: number } {
    const trimmed = raw.trim()
    const match = trimmed.match(/^(\d{4})[-/.](\d{1,2})[-/.](\d{1,2})$/)
    if (!match) {
        throw new Error("日期格式须为 YYYY-MM-DD（或 YYYY/MM/DD）")
    }
    const yyyy = match[1]!
    const mm = match[2]!.padStart(2, "0")
    const dd = match[3]!.padStart(2, "0")
    const normalized = `${yyyy}-${mm}-${dd}`
    const parsed = new Date(`${normalized}T00:00:00Z`)
    if (
        !Number.isFinite(parsed.getTime()) ||
        parsed.toISOString().slice(0, 10) !== normalized
    ) {
        throw new Error(`无效日期「${trimmed}」`)
    }
    return {
        label: normalized,
        seconds: inquiryDateSeconds(normalized),
    }
}

function normalizePositiveQuantity(raw: string, scale: number): string {
    const cleaned = raw.trim().replaceAll(",", "")
    try {
        parseDecimal(cleaned, { maxScale: scale })
        if (compareDecimal(cleaned, "0", scale) <= 0) {
            throw new Error()
        }
        return compactFixed(cleaned)
    } catch {
        throw new Error(`数量须为大于 0 的数字（最多 ${scale} 位小数）`)
    }
}

function normalizeReferencePrice(raw: string): string {
    const cleaned = raw.trim().replaceAll("¥", "").replaceAll(",", "").trim()
    try {
        parseDecimal(cleaned, { maxScale: 4 })
        return compactFixed(cleaned)
    } catch {
        throw new Error("销售价须为非负数字（最多 4 位小数）")
    }
}

function isSkuHeaderRow(cells: readonly string[]): boolean {
    const first = (cells[0] ?? "").trim().toLowerCase()
    const joined = cells.map((cell) => cell.trim()).join(" ")
    if (
        first === "sku" ||
        first === "sku编码" ||
        first === "sku 编码" ||
        first === "商品编码"
    ) {
        return true
    }
    return (
        /sku|编码/i.test(first) &&
        /(?:数量|销售价|单价|交付日|交期)/.test(joined)
    )
}

function isSequenceHeaderRow(
    cells: readonly string[],
    field: DemandSequenceField,
): boolean {
    if (cells.length !== 1) return false
    const value = cells[0]?.trim() ?? ""
    if (!value) return false
    if (field === "quantity") return /^(?:需求数量|数量)$/i.test(value)
    if (field === "sales_reference_price_gross") {
        return /^(?:销售价|销售参考价|参考单价|单价)$/i.test(value)
    }
    return /^(?:要求交付日|交付日|交期)$/i.test(value)
}

export function detectDemandPasteDefaults(text: string): {
    mode: DemandPasteMode
    sequenceField: DemandSequenceField
} {
    try {
        const rows = clipboardRows(text)
        if (rows.length === 0) {
            return { mode: "sku", sequenceField: "quantity" }
        }
        const firstCells = rows[0]!.cells.map((cell) => cell.trim())
        if (firstCells.length >= 2) {
            return { mode: "sku", sequenceField: "quantity" }
        }
        const sampleCells = rows
            .slice(0, 5)
            .map((row) => row.cells[0]?.trim() ?? "")
            .filter(Boolean)
        if (
            sampleCells.length > 0 &&
            sampleCells.every(
                (cell) =>
                    DATE_CELL_RE.test(cell) ||
                    /^(?:要求交付日|交付日|交期)$/.test(cell),
            )
        ) {
            return { mode: "sequence", sequenceField: "delivery_due_at" }
        }
        return { mode: "sequence", sequenceField: "quantity" }
    } catch {
        return { mode: "sku", sequenceField: "quantity" }
    }
}

export function buildDemandPastePreview(
    text: string,
    options: {
        mode: DemandPasteMode
        sequenceField: DemandSequenceField
        allLines: readonly InquiryLine[]
        filteredLines: readonly InquiryLine[]
    },
): DemandPastePreview {
    const trimmed = text.trim()
    if (!trimmed) {
        return {
            mode: options.mode,
            sequenceField: options.sequenceField,
            rows: [],
            updateCount: 0,
            unchangedCount: 0,
            errorCount: 0,
        }
    }

    const parsedRows = clipboardRows(trimmed)
    const previewRows: DemandPastePreviewRow[] = []

    if (options.mode === "sku") {
        const linesBySku = new Map<string, InquiryLine[]>()
        for (const line of options.allLines) {
            const key = line.sku_code.trim().toLowerCase()
            if (!key) continue
            const group = linesBySku.get(key)
            if (group) group.push(line)
            else linesBySku.set(key, [line])
        }

        const startIndex =
            parsedRows.length > 0 && isSkuHeaderRow(parsedRows[0]!.cells)
                ? 1
                : 0
        const skuCursor = new Map<string, number>()

        for (let i = startIndex; i < parsedRows.length; i += 1) {
            const row = parsedRows[i]!
            const cells = row.cells.map((cell) => cell.trim())
            const rawSku = cells[0] ?? ""
            const rawQty = cells[1] ?? ""
            const rawPrice = cells[2] ?? ""
            const rawDate = cells[3] ?? ""

            if (!rawSku) {
                previewRows.push({
                    id: `paste-${row.line}`,
                    sourceLineNumber: row.line,
                    rawSku,
                    productName: "未命名",
                    skuCode: "—",
                    currentQuantity: "—",
                    currentPrice: null,
                    currentDueDate: "—",
                    status: "error",
                    error: "第 1 列 SKU 不能为空",
                })
                continue
            }

            const candidates = linesBySku.get(rawSku.toLowerCase()) ?? []
            if (candidates.length === 0) {
                previewRows.push({
                    id: `paste-${row.line}`,
                    sourceLineNumber: row.line,
                    rawSku,
                    productName: "未匹配商品",
                    skuCode: rawSku,
                    currentQuantity: "—",
                    currentPrice: null,
                    currentDueDate: "—",
                    status: "unmatched",
                    error: `当前询价中不存在 SKU「${rawSku}」`,
                })
                continue
            }

            const usedCount = skuCursor.get(rawSku.toLowerCase()) ?? 0
            if (candidates.length > 1 && usedCount >= candidates.length) {
                previewRows.push({
                    id: `paste-${row.line}`,
                    sourceLineNumber: row.line,
                    rawSku,
                    productName: candidates[0]!.product_name,
                    skuCode: candidates[0]!.sku_code,
                    currentQuantity: "—",
                    currentPrice: null,
                    currentDueDate: "—",
                    status: "error",
                    error: `SKU「${rawSku}」仅有 ${candidates.length} 条需求行，粘贴行超出数量`,
                })
                continue
            }

            const targetLine = candidates[usedCount]!
            skuCursor.set(rawSku.toLowerCase(), usedCount + 1)

            const rowErrors: string[] = []
            let nextQuantity: string | undefined
            let nextPrice: string | null | undefined
            let nextDueDate: string | undefined
            let nextDueAt: number | undefined

            if (rawQty) {
                try {
                    nextQuantity = normalizePositiveQuantity(
                        rawQty,
                        targetLine.quantity_scale,
                    )
                } catch (error) {
                    rowErrors.push((error as Error).message)
                }
            }
            if (rawPrice) {
                try {
                    nextPrice = normalizeReferencePrice(rawPrice)
                } catch (error) {
                    rowErrors.push((error as Error).message)
                }
            }
            if (rawDate) {
                try {
                    const parsedDate = normalizePasteDate(rawDate)
                    nextDueDate = parsedDate.label
                    nextDueAt = parsedDate.seconds
                } catch (error) {
                    rowErrors.push((error as Error).message)
                }
            }

            if (!rawQty && !rawPrice && !rawDate) {
                rowErrors.push("未填写需要更新的数量、销售价或交付日")
            }

            const currentDueDate = inquiryDateInput(targetLine.delivery_due_at)
            const currentPrice =
                targetLine.sales_reference_price_gross?.trim() || null
            const changed =
                (nextQuantity !== undefined &&
                    nextQuantity !== compactFixed(targetLine.quantity)) ||
                (nextPrice !== undefined &&
                    nextPrice !==
                        (currentPrice ? compactFixed(currentPrice) : null)) ||
                (nextDueAt !== undefined &&
                    nextDueAt !== targetLine.delivery_due_at)

            previewRows.push({
                id: `paste-${row.line}`,
                sourceLineNumber: row.line,
                rawSku,
                lineId: targetLine.line_id,
                productName: targetLine.product_name,
                skuCode: targetLine.sku_code,
                currentQuantity: targetLine.quantity,
                nextQuantity,
                currentPrice,
                nextPrice,
                currentDueDate,
                nextDueDate,
                nextDueAt,
                status:
                    rowErrors.length > 0
                        ? "error"
                        : changed
                          ? "update"
                          : "unchanged",
                error: rowErrors.join("；") || undefined,
            })
        }
    } else {
        const startIndex =
            parsedRows.length > 0 &&
            isSequenceHeaderRow(parsedRows[0]!.cells, options.sequenceField)
                ? 1
                : 0
        const targetLines = options.filteredLines

        for (let i = startIndex; i < parsedRows.length; i += 1) {
            const row = parsedRows[i]!
            const targetIndex = i - startIndex
            const targetLine = targetLines[targetIndex]
            const rawCell = row.cells[0]?.trim() ?? ""

            if (!targetLine) {
                previewRows.push({
                    id: `paste-${row.line}`,
                    sourceLineNumber: row.line,
                    productName: "超出当前筛选范围",
                    skuCode: "—",
                    currentQuantity: "—",
                    currentPrice: null,
                    currentDueDate: "—",
                    status: "unmatched",
                    error: `当前筛选结果仅 ${targetLines.length} 行，此行已超出`,
                })
                continue
            }

            const currentDueDate = inquiryDateInput(targetLine.delivery_due_at)
            const currentPrice =
                targetLine.sales_reference_price_gross?.trim() || null

            if (row.cells.length > 1) {
                // 支持按行序粘贴多列：数量 + 销售价 + 交付日
                const rawQty = row.cells[0]?.trim() ?? ""
                const rawPrice = row.cells[1]?.trim() ?? ""
                const rawDate = row.cells[2]?.trim() ?? ""
                const rowErrors: string[] = []
                let nextQuantity: string | undefined
                let nextPrice: string | null | undefined
                let nextDueDate: string | undefined
                let nextDueAt: number | undefined

                if (rawQty) {
                    try {
                        nextQuantity = normalizePositiveQuantity(
                            rawQty,
                            targetLine.quantity_scale,
                        )
                    } catch (error) {
                        rowErrors.push((error as Error).message)
                    }
                }
                if (rawPrice) {
                    try {
                        nextPrice = normalizeReferencePrice(rawPrice)
                    } catch (error) {
                        rowErrors.push((error as Error).message)
                    }
                }
                if (rawDate) {
                    try {
                        const parsedDate = normalizePasteDate(rawDate)
                        nextDueDate = parsedDate.label
                        nextDueAt = parsedDate.seconds
                    } catch (error) {
                        rowErrors.push((error as Error).message)
                    }
                }
                if (!rawQty && !rawPrice && !rawDate) {
                    rowErrors.push("该行数值均为空")
                }

                const changed =
                    (nextQuantity !== undefined &&
                        nextQuantity !== compactFixed(targetLine.quantity)) ||
                    (nextPrice !== undefined &&
                        nextPrice !==
                            (currentPrice
                                ? compactFixed(currentPrice)
                                : null)) ||
                    (nextDueAt !== undefined &&
                        nextDueAt !== targetLine.delivery_due_at)

                previewRows.push({
                    id: `paste-${row.line}`,
                    sourceLineNumber: row.line,
                    lineId: targetLine.line_id,
                    productName: targetLine.product_name,
                    skuCode: targetLine.sku_code,
                    currentQuantity: targetLine.quantity,
                    nextQuantity,
                    currentPrice,
                    nextPrice,
                    currentDueDate,
                    nextDueDate,
                    nextDueAt,
                    status:
                        rowErrors.length > 0
                            ? "error"
                            : changed
                              ? "update"
                              : "unchanged",
                    error: rowErrors.join("；") || undefined,
                })
                continue
            }

            if (!rawCell) {
                previewRows.push({
                    id: `paste-${row.line}`,
                    sourceLineNumber: row.line,
                    lineId: targetLine.line_id,
                    productName: targetLine.product_name,
                    skuCode: targetLine.sku_code,
                    currentQuantity: targetLine.quantity,
                    currentPrice,
                    currentDueDate,
                    status: "unchanged",
                })
                continue
            }

            let rowError: string | undefined
            let nextQuantity: string | undefined
            let nextPrice: string | null | undefined
            let nextDueDate: string | undefined
            let nextDueAt: number | undefined

            if (options.sequenceField === "quantity") {
                try {
                    nextQuantity = normalizePositiveQuantity(
                        rawCell,
                        targetLine.quantity_scale,
                    )
                } catch (error) {
                    rowError = (error as Error).message
                }
            } else if (
                options.sequenceField === "sales_reference_price_gross"
            ) {
                try {
                    nextPrice = normalizeReferencePrice(rawCell)
                } catch (error) {
                    rowError = (error as Error).message
                }
            } else {
                try {
                    const parsedDate = normalizePasteDate(rawCell)
                    nextDueDate = parsedDate.label
                    nextDueAt = parsedDate.seconds
                } catch (error) {
                    rowError = (error as Error).message
                }
            }

            const changed =
                (nextQuantity !== undefined &&
                    nextQuantity !== compactFixed(targetLine.quantity)) ||
                (nextPrice !== undefined &&
                    nextPrice !==
                        (currentPrice ? compactFixed(currentPrice) : null)) ||
                (nextDueAt !== undefined &&
                    nextDueAt !== targetLine.delivery_due_at)

            previewRows.push({
                id: `paste-${row.line}`,
                sourceLineNumber: row.line,
                lineId: targetLine.line_id,
                productName: targetLine.product_name,
                skuCode: targetLine.sku_code,
                currentQuantity: targetLine.quantity,
                nextQuantity,
                currentPrice,
                nextPrice,
                currentDueDate,
                nextDueDate,
                nextDueAt,
                status: rowError ? "error" : changed ? "update" : "unchanged",
                error: rowError,
            })
        }
    }

    let updateCount = 0
    let unchangedCount = 0
    let errorCount = 0
    for (const row of previewRows) {
        if (row.status === "update") updateCount += 1
        else if (row.status === "unchanged") unchangedCount += 1
        else errorCount += 1
    }

    return {
        mode: options.mode,
        sequenceField: options.sequenceField,
        rows: previewRows,
        updateCount,
        unchangedCount,
        errorCount,
    }
}

export function applyDemandPastePreview(
    lines: readonly InquiryLine[],
    previewRows: readonly DemandPastePreviewRow[],
): {
    nextLines: InquiryLine[]
    updatedCount: number
} {
    const patchByLineId = new Map<string, DemandPastePreviewRow>()
    for (const row of previewRows) {
        if (row.status === "update" && row.lineId) {
            patchByLineId.set(row.lineId, row)
        }
    }
    if (patchByLineId.size === 0) {
        return { nextLines: [...lines], updatedCount: 0 }
    }

    let updatedCount = 0
    const nextLines = lines.map((line) => {
        const patch = patchByLineId.get(line.line_id)
        if (!patch) return line
        updatedCount += 1
        return {
            ...line,
            quantity: patch.nextQuantity ?? line.quantity,
            sales_reference_price_gross:
                patch.nextPrice !== undefined
                    ? patch.nextPrice
                    : line.sales_reference_price_gross,
            delivery_due_at:
                patch.nextDueAt !== undefined
                    ? patch.nextDueAt
                    : line.delivery_due_at,
        }
    })

    return { nextLines, updatedCount }
}
