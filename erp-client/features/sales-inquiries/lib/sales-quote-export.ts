import type { Worksheet } from "exceljs"
import { downloadBlob } from "@/lib/download-blob"
import {
    compactFixed,
    compareDecimal,
    formatFixedDisplay,
    multiplyFixed,
} from "@/lib/fixed-decimal"
import { createWorkbook, workbookBlob } from "@/lib/xlsx"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    adaptiveColumnWidth,
    applyColumnWidths,
    applySheetChrome,
    estimateRowHeight,
    quantityNumFmt,
    styleDataRow,
    styleHeaderRow,
    styleMetaBanner,
    styleNoticeRow,
    styleTitleBanner,
    type CellEmphasis,
    type DataColumnSpec,
    type ExcelCellInput,
} from "@/lib/xlsx-style"
import { summarizeFeedback } from "./feedback-summary"
import { inquiryDate, inquiryDateInput } from "./format"
import {
    analyzeInquiryProducts,
    computePriceMargin,
    findPreviousFeedback,
} from "./products-comparison"
import {
    INQUIRY_CONCLUSION_LABEL,
    type InquiryConclusion,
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

const FEE_EXPORT_HEADERS = [
    "费用名称",
    "含税金额",
    "税率（%）",
    "适用商品数",
    "采购说明",
] as const

const DELTA_NUM_FMT = "+#,##0.00##;-#,##0.00##;0"
const DECIMAL_RE = /^-?(?:0|[1-9]\d*)(?:\.\d+)?$/

/** 将规范十进制文本安全转为 Excel 展示数值；超过 IEEE-754 精确范围时回退为文本。 */
function toExactExcelNumber(raw: string | null | undefined): number | null {
    const text = raw?.trim() ?? ""
    if (!text || !DECIMAL_RE.test(text)) return null
    const digits = text.replace(/^-/, "").replace(".", "").replace(/^0+/, "")
    if (digits.length > 15) return null
    // fixed-decimal-display-boundary: 导出展示单元格仅写入可无损回转的数值
    const numeric = Number(text)
    if (!Number.isFinite(numeric)) return null
    const canonical = compactFixed(text)
    const normalized = numeric === 0 ? 0 : numeric
    return String(normalized) === canonical ? normalized : null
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

function formatPriceDeltaText(delta: string | null): string {
    if (!delta) return ""
    try {
        return compareDecimal(delta, "0", 6) > 0 ? `+${delta}` : delta
    } catch {
        return delta
    }
}

function conclusionEmphasis(
    conclusion: InquiryConclusion | null,
): CellEmphasis {
    switch (conclusion) {
        case "available":
            return "success"
        case "partially_available":
            return "warning"
        case "unavailable":
            return "danger"
        case "pending":
            return "muted"
        default:
            return "danger"
    }
}

function deltaEmphasis(delta: string | null): CellEmphasis {
    if (!delta) return "body"
    try {
        const cmp = compareDecimal(delta, "0", 6)
        if (cmp > 0) return "warning"
        if (cmp < 0) return "success"
        return "body"
    } catch {
        return "body"
    }
}

function formatCurrencyDisplay(value: string): string {
    try {
        return formatFixedDisplay(value, {
            maxScale: 2,
            minimumFractionDigits: 2,
        })
    } catch {
        return value
    }
}

interface QuoteExportRow {
    itemIndex: number
    priceIndex: number
    skuCode: string
    productName: string
    spec: string
    unitName: string
    demandQty: string
    availableQty: string
    conclusionLabel: string
    conclusionKey: InquiryConclusion | null
    hasConclusion: boolean
    unitPrice: string
    taxRate: string
    subtotal: string
    referencePrice: string
    marginRate: string
    marginInverted: boolean
    priceDeltaRaw: string | null
    dueDate: string
    publicNote: string
}

function setCellValueAndFmt(
    raw: string,
    numericFmt: string,
): { value: ExcelCellInput; numFmt: string } {
    if (!raw) return { value: "", numFmt: EXCEL_NUM_FMT.text }
    const num = toExactExcelNumber(raw)
    if (num !== null) return { value: num, numFmt: numericFmt }
    return { value: raw, numFmt: EXCEL_NUM_FMT.text }
}

function configureBannerAndHeader(
    sheet: Worksheet,
    title: string,
    meta: string,
    headers: readonly string[],
    widths: readonly number[],
    options: {
        xSplit?: number
        rowCount: number
        tabColor: string
    },
) {
    applyColumnWidths(sheet, widths)
    const totalWidth = widths.reduce((sum, w) => sum + w, 0)
    const metaHeight = estimateRowHeight([meta], [totalWidth], {
        minHeight: 28,
        maxHeight: 80,
        lineHeight: 16,
        paddingY: 10,
    })

    styleTitleBanner(sheet, 1, headers.length, title, {
        height: 36,
        fontSize: 16,
    })
    styleMetaBanner(sheet, 2, headers.length, meta, { height: metaHeight })
    styleHeaderRow(sheet, 3, headers.length, {
        headers,
        height: 30,
        fontSize: 10.5,
    })

    applySheetChrome(sheet, {
        ySplit: 3,
        xSplit: options.xSplit ?? 0,
        showGridLines: false,
        tabColor: options.tabColor,
        orientation: "landscape",
        printTitlesRow: "1:3",
        autoFilter: {
            headerRow: 3,
            colCount: headers.length,
            lastRow: Math.max(3, 3 + options.rowCount),
        },
    })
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
    const summary = summarizeFeedback(
        feedback.data.lines,
        requirement.lines,
        feedback.data.fees,
    )

    const rows: QuoteExportRow[] = []
    let hasMultiPrice = false
    for (const [itemIndex, item] of analyzed.entries()) {
        const { line, result, diff, subtotal } = item
        const unitName = units.get(line.unit_code) || line.unit_code
        const spec =
            line.specification && line.specification !== "无规格"
                ? line.specification
                : ""
        const conclusionLabel = result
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
        if (prices.length > 1) hasMultiPrice = true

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
            const isPrimaryRow = priceIndex === 0

            rows.push({
                itemIndex,
                priceIndex,
                skuCode: line.sku_code,
                productName: line.product_name,
                spec,
                unitName,
                demandQty: isPrimaryRow
                    ? compactFixed(line.quantity.trim())
                    : "",
                availableQty: isPrimaryRow ? availableQty : "",
                conclusionLabel: isPrimaryRow ? conclusionLabel : "",
                conclusionKey: result?.conclusion ?? null,
                hasConclusion: isPrimaryRow,
                unitPrice,
                taxRate,
                subtotal: isPrimaryRow ? (subtotal ?? "") : "",
                referencePrice,
                marginRate,
                marginInverted: Boolean(priceMargin?.inverted),
                priceDeltaRaw: isPrimaryRow ? (diff?.priceDelta ?? null) : null,
                dueDate: isPrimaryRow ? dueDate : "",
                publicNote: isPrimaryRow ? (result?.public_note ?? "") : "",
            })
        }
    }

    const quoteWidths = [
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[0],
            rows.map((r) => r.skuCode),
            16,
            26,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[1],
            rows.map((r) => r.productName),
            24,
            36,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[2],
            rows.map((r) => r.spec),
            14,
            28,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[3],
            rows.map((r) => r.unitName),
            9,
            12,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[4],
            rows.map((r) => r.demandQty),
            12,
            16,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[5],
            rows.map((r) => r.availableQty),
            12,
            16,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[6],
            rows.map((r) => r.conclusionLabel),
            12,
            16,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[7],
            rows.map((r) => r.unitPrice),
            15,
            19,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[8],
            rows.map((r) => r.taxRate),
            11,
            14,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[9],
            rows.map((r) => r.subtotal),
            15,
            20,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[10],
            rows.map((r) => r.referencePrice),
            15,
            19,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[11],
            rows.map((r) => r.marginRate),
            13,
            16,
        ),
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[12],
            rows.map((r) => formatPriceDeltaText(r.priceDeltaRaw)),
            15,
            18,
        ),
        14,
        adaptiveColumnWidth(
            QUOTE_EXPORT_HEADERS[14],
            rows.map((r) => r.publicNote),
            22,
            40,
        ),
    ]

    const quoteMetaParts = [
        `询价单号：${inquiry.inquiry_no}`,
        `需求版本：第 ${feedback.requirement_version} 版`,
        `发布时间：${inquiryDate(feedback.published_at)}`,
        `共 ${requirement.lines.length} 项商品`,
    ]
    if (summary.goodsTotal !== null) {
        quoteMetaParts.push(
            `商品含税小计合计：¥${formatCurrencyDisplay(summary.goodsTotal)}`,
        )
    }
    if (feedback.data.fees.length > 0) {
        quoteMetaParts.push(
            `另含 ${feedback.data.fees.length} 项额外费用（详见「额外费用」）`,
        )
    }

    const sheet = workbook.addWorksheet("报价明细")
    configureBannerAndHeader(
        sheet,
        `${inquiry.customer_name} · 第 ${feedback.round} 轮报价明细`,
        quoteMetaParts.join("    |    "),
        QUOTE_EXPORT_HEADERS,
        quoteWidths,
        {
            xSplit: 2,
            rowCount: rows.length,
            tabColor: EXCEL_PALETTE.navyDark,
        },
    )

    if (rows.length === 0) {
        styleNoticeRow(
            sheet,
            4,
            QUOTE_EXPORT_HEADERS.length,
            "本轮暂无商品报价明细。",
        )
    } else {
        const lastIdx = rows.length - 1
        for (const [rowIndex, item] of rows.entries()) {
            const demand = setCellValueAndFmt(
                item.demandQty,
                quantityNumFmt(item.demandQty),
            )
            const available = setCellValueAndFmt(
                item.availableQty,
                quantityNumFmt(item.availableQty),
            )
            const unitPrice = setCellValueAndFmt(
                item.unitPrice,
                EXCEL_NUM_FMT.unitPrice,
            )
            const subtotal = setCellValueAndFmt(
                item.subtotal,
                EXCEL_NUM_FMT.currency,
            )
            const refPrice = setCellValueAndFmt(
                item.referencePrice,
                EXCEL_NUM_FMT.unitPrice,
            )
            const deltaNum = toExactExcelNumber(item.priceDeltaRaw)
            const deltaValue: ExcelCellInput =
                deltaNum !== null
                    ? deltaNum
                    : formatPriceDeltaText(item.priceDeltaRaw)
            const deltaFmt =
                deltaNum !== null ? DELTA_NUM_FMT : EXCEL_NUM_FMT.text

            const rowValues: ExcelCellInput[] = [
                item.skuCode,
                item.productName,
                item.spec,
                item.unitName,
                demand.value,
                available.value,
                item.conclusionLabel,
                unitPrice.value,
                item.taxRate,
                subtotal.value,
                refPrice.value,
                item.marginRate,
                deltaValue,
                item.dueDate,
                item.publicNote,
            ]

            const row = sheet.addRow(rowValues)
            const colSpecs: readonly DataColumnSpec[] = [
                { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
                {
                    align: "left",
                    emphasis: "primary",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: "muted",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "center",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                { align: "right", emphasis: "body", numFmt: demand.numFmt },
                {
                    align: "right",
                    emphasis: item.availableQty ? "primary" : "body",
                    numFmt: available.numFmt,
                },
                {
                    align: "center",
                    emphasis: item.hasConclusion
                        ? conclusionEmphasis(item.conclusionKey)
                        : "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "right",
                    emphasis: item.unitPrice ? "primary" : "body",
                    numFmt: unitPrice.numFmt,
                },
                {
                    align: "right",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "right",
                    emphasis: item.subtotal ? "primary" : "body",
                    numFmt: subtotal.numFmt,
                },
                { align: "right", emphasis: "body", numFmt: refPrice.numFmt },
                {
                    align: "right",
                    emphasis: item.marginInverted ? "danger" : "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "right",
                    emphasis: deltaEmphasis(item.priceDeltaRaw),
                    numFmt: deltaFmt,
                },
                {
                    align: "center",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: "muted",
                    numFmt: EXCEL_NUM_FMT.text,
                },
            ]

            const height = estimateRowHeight(
                [
                    item.skuCode,
                    item.productName,
                    item.spec,
                    item.unitName,
                    item.demandQty,
                    item.availableQty,
                    item.conclusionLabel,
                    item.unitPrice,
                    item.taxRate,
                    item.subtotal,
                    item.referencePrice,
                    item.marginRate,
                    formatPriceDeltaText(item.priceDeltaRaw),
                    item.dueDate,
                    item.publicNote,
                ],
                quoteWidths,
                { minHeight: 26, maxHeight: 220, lineHeight: 16, paddingY: 10 },
            )

            styleDataRow(row, QUOTE_EXPORT_HEADERS.length, {
                colSpecs,
                isAlt: item.itemIndex % 2 === 1,
                useGroupStripe: hasMultiPrice,
                isGroupStart:
                    hasMultiPrice && rowIndex > 0 && item.priceIndex === 0,
                isLastRow: rowIndex === lastIdx,
                height,
            })
        }
    }

    if (feedback.data.fees.length > 0) {
        const feeRows = feedback.data.fees.map((fee) => ({
            name: fee.name,
            amountRaw: compactFixed(fee.amount_gross.trim()),
            taxRate: formatPercentRate(fee.tax_rate),
            lineCount: fee.line_ids.length,
            note: fee.public_note,
        }))

        const feeWidths = [
            adaptiveColumnWidth(
                FEE_EXPORT_HEADERS[0],
                feeRows.map((r) => r.name),
                20,
                34,
            ),
            adaptiveColumnWidth(
                FEE_EXPORT_HEADERS[1],
                feeRows.map((r) => r.amountRaw),
                16,
                22,
            ),
            adaptiveColumnWidth(
                FEE_EXPORT_HEADERS[2],
                feeRows.map((r) => r.taxRate),
                12,
                15,
            ),
            15,
            adaptiveColumnWidth(
                FEE_EXPORT_HEADERS[4],
                feeRows.map((r) => r.note),
                28,
                48,
            ),
        ]

        const feeMetaParts = [
            `询价单号：${inquiry.inquiry_no}`,
            `共 ${feedback.data.fees.length} 项费用`,
        ]
        if (summary.feesTotal !== null) {
            feeMetaParts.push(
                `含税费用合计：¥${formatCurrencyDisplay(summary.feesTotal)}`,
            )
        }

        const feeSheet = workbook.addWorksheet("额外费用")
        configureBannerAndHeader(
            feeSheet,
            `${inquiry.customer_name} · 第 ${feedback.round} 轮额外费用`,
            feeMetaParts.join("    |    "),
            FEE_EXPORT_HEADERS,
            feeWidths,
            {
                rowCount: feeRows.length,
                tabColor: EXCEL_PALETTE.deliveryTab,
            },
        )

        const lastFeeIdx = feeRows.length - 1
        for (const [feeIndex, fee] of feeRows.entries()) {
            const amount = setCellValueAndFmt(
                fee.amountRaw,
                EXCEL_NUM_FMT.currency,
            )
            const scopeValue: ExcelCellInput =
                fee.lineCount > 0 ? fee.lineCount : "整单"
            const scopeFmt =
                fee.lineCount > 0 ? EXCEL_NUM_FMT.integer : EXCEL_NUM_FMT.text

            const row = feeSheet.addRow([
                fee.name,
                amount.value,
                fee.taxRate,
                scopeValue,
                fee.note,
            ])

            const height = estimateRowHeight(
                [
                    fee.name,
                    fee.amountRaw,
                    fee.taxRate,
                    String(scopeValue),
                    fee.note,
                ],
                feeWidths,
                { minHeight: 26, maxHeight: 220, lineHeight: 16, paddingY: 10 },
            )

            styleDataRow(row, FEE_EXPORT_HEADERS.length, {
                colSpecs: [
                    {
                        align: "left",
                        emphasis: "primary",
                        numFmt: EXCEL_NUM_FMT.text,
                    },
                    {
                        align: "right",
                        emphasis: "primary",
                        numFmt: amount.numFmt,
                    },
                    {
                        align: "right",
                        emphasis: "body",
                        numFmt: EXCEL_NUM_FMT.text,
                    },
                    {
                        align: "center",
                        emphasis: fee.lineCount > 0 ? "body" : "muted",
                        numFmt: scopeFmt,
                    },
                    {
                        align: "left",
                        emphasis: "muted",
                        numFmt: EXCEL_NUM_FMT.text,
                    },
                ],
                isAlt: feeIndex % 2 === 1,
                isLastRow: feeIndex === lastFeeIdx,
                height,
            })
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
