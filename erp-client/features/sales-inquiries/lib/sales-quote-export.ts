import type { Worksheet } from "exceljs"
import { downloadBlob } from "@/lib/download-blob"
import {
    compactFixed,
    compareDecimal,
    multiplyFixed,
} from "@/lib/fixed-decimal"
import { createWorkbook, workbookBlob } from "@/lib/xlsx"
import { inquiryDate, inquiryDateInput } from "./format"
import {
    analyzeInquiryProducts,
    computePriceMargin,
    findPreviousFeedback,
} from "./products-comparison"
import {
    INQUIRY_CONCLUSION_LABEL,
    type InquiryFeedback,
    type InquiryRequirement,
    type SalesInquiry,
} from "../types"

const QUOTE_EXPORT_HEADERS = [
    "SKU编码",
    "商品名称",
    "规格",
    "单位",
    "需求量",
    "可供量",
    "供给结论",
    "含税供给单价",
    "税率（%）",
    "含税小计",
    "销售参考价",
    "毛利率（%）",
    "相比上轮价差",
    "要求交付日",
    "采购说明",
] as const

const QUOTE_EXPORT_WIDTHS = [
    20, 30, 24, 10, 14, 14, 14, 16, 12, 16, 16, 14, 16, 14, 34,
] as const

const FEE_EXPORT_HEADERS = [
    "费用名称",
    "含税金额",
    "税率（%）",
    "适用商品数",
    "采购说明",
] as const

const FEE_EXPORT_WIDTHS = [24, 16, 12, 14, 36] as const

function configureExportSheet(
    sheet: Worksheet,
    title: string,
    meta: string,
    headers: readonly string[],
    widths: readonly number[],
    rowCount: number,
) {
    sheet.views = [{ state: "frozen", ySplit: 3 }]
    sheet.mergeCells(1, 1, 1, headers.length)
    const titleCell = sheet.getCell(1, 1)
    titleCell.value = title
    titleCell.font = { bold: true, size: 14 }
    titleCell.alignment = { vertical: "middle" }
    sheet.getRow(1).height = 28

    sheet.mergeCells(2, 1, 2, headers.length)
    const metaCell = sheet.getCell(2, 1)
    metaCell.value = meta
    metaCell.font = { size: 10 }
    metaCell.alignment = { vertical: "middle" }
    sheet.getRow(2).height = 22

    const headerRow = sheet.getRow(3)
    headerRow.height = 24
    headers.forEach((header, index) => {
        const column = sheet.getColumn(index + 1)
        column.width = widths[index] ?? 18
        column.numFmt = "@"
        const cell = headerRow.getCell(index + 1)
        cell.value = header
        cell.font = { bold: true }
        cell.alignment = { vertical: "middle", wrapText: true }
    })

    sheet.autoFilter = {
        from: { row: 3, column: 1 },
        to: { row: Math.max(3, 3 + rowCount), column: headers.length },
    }
}

/** 全部单元格按文本写入，防止 Excel 公式注入并完整保留 SKU 前导零与十进制精度。 */
function addExportTextRow(sheet: Worksheet, values: readonly string[]) {
    const row = sheet.addRow([...values])
    row.alignment = { vertical: "top", wrapText: true }
    values.forEach((value, index) => {
        const cell = row.getCell(index + 1)
        cell.numFmt = "@"
        cell.value = value
    })
}

function formatPercentRate(rate: string | null | undefined): string {
    const trimmed = rate?.trim() ?? ""
    if (!trimmed) return ""
    try {
        return `${compactFixed(
            multiplyFixed(trimmed, "100", {
                leftMaxScale: 6,
                rightMaxScale: 0,
                outputScale: 2,
            }),
        )}%`
    } catch {
        return ""
    }
}

function formatPriceDelta(delta: string | null): string {
    if (!delta) return ""
    try {
        return compareDecimal(delta, "0", 6) > 0 ? `+${delta}` : delta
    } catch {
        return delta
    }
}

export async function buildSalesQuoteWorkbook({
    inquiry,
    requirement,
    feedback,
    units,
}: {
    inquiry: SalesInquiry
    requirement: InquiryRequirement
    feedback: InquiryFeedback
    units: ReadonlyMap<string, string>
}): Promise<Blob> {
    const workbook = await createWorkbook()
    workbook.creator = "销售询价"
    workbook.calcProperties.fullCalcOnLoad = false

    const previousFeedback = findPreviousFeedback(
        inquiry.feedbacks,
        feedback.round,
    )
    const analyzed = analyzeInquiryProducts(
        requirement.lines,
        feedback,
        previousFeedback,
    )

    const rows: string[][] = []
    for (const item of analyzed) {
        const { line, result, diff, subtotal } = item
        const unitName = units.get(line.unit_code) || line.unit_code
        const spec =
            line.specification && line.specification !== "无规格"
                ? line.specification
                : ""
        const conclusion = result
            ? INQUIRY_CONCLUSION_LABEL[result.conclusion]
            : "反馈缺失"
        const availableQty = result
            ? compactFixed(result.available_quantity.trim())
            : ""
        const referencePrice = line.sales_reference_price_gross?.trim()
            ? compactFixed(line.sales_reference_price_gross.trim())
            : ""
        const dueDate = inquiryDateInput(line.delivery_due_at) || "未设置"
        const prices =
            result &&
            result.conclusion !== "unavailable" &&
            result.prices.length
                ? result.prices
                : [null]

        for (const [priceIndex, price] of prices.entries()) {
            const unitPrice = price?.unit_price_gross?.trim()
                ? compactFixed(price.unit_price_gross.trim())
                : ""
            const taxRate = formatPercentRate(price?.tax_rate)
            const priceMargin = computePriceMargin(
                line.sales_reference_price_gross,
                price?.unit_price_gross,
            )
            const marginRate =
                priceMargin?.marginRatePercent != null
                    ? `${priceMargin.marginRatePercent}%`
                    : ""

            rows.push([
                line.sku_code,
                line.product_name,
                spec,
                unitName,
                priceIndex === 0 ? compactFixed(line.quantity.trim()) : "",
                priceIndex === 0 ? availableQty : "",
                priceIndex === 0 ? conclusion : "",
                unitPrice,
                taxRate,
                priceIndex === 0 ? (subtotal ?? "") : "",
                referencePrice,
                marginRate,
                priceIndex === 0
                    ? formatPriceDelta(diff?.priceDelta ?? null)
                    : "",
                priceIndex === 0 ? dueDate : "",
                priceIndex === 0 ? (result?.public_note ?? "") : "",
            ])
        }
    }

    const sheet = workbook.addWorksheet("报价明细")
    configureExportSheet(
        sheet,
        `${inquiry.customer_name} · 第 ${feedback.round} 轮报价明细`,
        `询价单号：${inquiry.inquiry_no}　需求版本：第 ${feedback.requirement_version} 版　发布时间：${inquiryDate(feedback.published_at)}`,
        QUOTE_EXPORT_HEADERS,
        QUOTE_EXPORT_WIDTHS,
        rows.length,
    )
    for (const row of rows) addExportTextRow(sheet, row)

    if (feedback.data.fees.length > 0) {
        const feeSheet = workbook.addWorksheet("额外费用")
        configureExportSheet(
            feeSheet,
            `${inquiry.customer_name} · 第 ${feedback.round} 轮额外费用`,
            `询价单号：${inquiry.inquiry_no}　共 ${feedback.data.fees.length} 项费用`,
            FEE_EXPORT_HEADERS,
            FEE_EXPORT_WIDTHS,
            feedback.data.fees.length,
        )
        for (const fee of feedback.data.fees) {
            addExportTextRow(feeSheet, [
                fee.name,
                compactFixed(fee.amount_gross.trim()),
                formatPercentRate(fee.tax_rate),
                fee.line_ids.length > 0 ? String(fee.line_ids.length) : "整单",
                fee.public_note,
            ])
        }
    }

    return workbookBlob(workbook)
}

export async function downloadSalesQuoteWorkbook({
    inquiry,
    requirement,
    feedback,
    units,
}: {
    inquiry: SalesInquiry
    requirement: InquiryRequirement
    feedback: InquiryFeedback
    units: ReadonlyMap<string, string>
}): Promise<void> {
    const blob = await buildSalesQuoteWorkbook({
        inquiry,
        requirement,
        feedback,
        units,
    })
    const safeNo = inquiry.inquiry_no.replace(/[\\/:*?"<>|]/g, "-") || "询价"
    downloadBlob(blob, `${safeNo}-第${feedback.round}轮报价明细.xlsx`, {
        linkId: "sales-inquiry-quote-export-download",
        revokeDelayMs: 1000,
    })
}
