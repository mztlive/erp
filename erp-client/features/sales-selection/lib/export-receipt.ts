import { downloadBlob } from "@/lib/download-blob"
import { compactFixed } from "@/lib/fixed-decimal"
import { createWorkbook, workbookBlob } from "@/lib/xlsx"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    adaptiveColumnWidth,
    applyColumnWidths,
    applySheetChrome,
    estimateRowHeight,
    styleDataRow,
    styleHeaderRow,
    styleMetaBanner,
    styleNoticeRow,
    styleTitleBanner,
    type ExcelCellInput,
} from "@/lib/xlsx-style"
import type { PublicReceiptView } from "../types"
import type { ReceiptContent } from "./receipt"

const RECEIPT_HEADERS = [
    "商品名称",
    "规格",
    "套餐明细",
    "数量（份）",
    "金额（含税，元）",
] as const

const DECIMAL_RE = /^-?(?:0|[1-9]\d*)(?:\.\d+)?$/

/** 将规范十进制文本安全转为 Excel 展示数值；超过 IEEE-754 精确范围时回退为文本。 */
function toExactExcelNumber(raw: string | null | undefined): number | null {
    const text = raw?.trim() ?? ""
    if (!text || !DECIMAL_RE.test(text)) return null
    const digits = text.replace(/^-/, "").replace(".", "").replace(/^0+/, "")
    if (digits.length > 15) return null
    // fixed-decimal-display-boundary: 公开回执展示单元格仅写入可无损回转的数值
    const numeric = Number(text)
    if (!Number.isFinite(numeric)) return null
    const canonical = compactFixed(text)
    const normalized = numeric === 0 ? 0 : numeric
    return String(normalized) === canonical ? normalized : null
}

function numericOrDash(
    raw: string | null,
    numericFmt: string,
): { value: ExcelCellInput; numFmt: string; isEmpty: boolean } {
    if (raw == null || !raw.trim()) {
        return { value: "—", numFmt: EXCEL_NUM_FMT.text, isEmpty: true }
    }
    const num = toExactExcelNumber(raw)
    if (num !== null) {
        return { value: num, numFmt: numericFmt, isEmpty: false }
    }
    return { value: raw, numFmt: EXCEL_NUM_FMT.text, isEmpty: false }
}

/** 仅导出当前公开回执，不包含访问链接、内部商品编号或内部价格。 */
export async function downloadReceipt(
    receipt: PublicReceiptView,
    content: ReceiptContent,
) {
    const workbook = await createWorkbook()
    workbook.creator = "选品确认回执"
    workbook.calcProperties.fullCalcOnLoad = false

    const sheet = workbook.addWorksheet("选品确认回执")
    const columnCount = RECEIPT_HEADERS.length

    const rows = content.items.map((item) => ({
        name: item.name,
        spec: item.specification
            .map((spec) => `${spec.name}：${spec.value}`)
            .join(" / "),
        members: item.members
            .map((member) =>
                [
                    member.name,
                    member.specification
                        .map((spec) => `${spec.name}：${spec.value}`)
                        .join(" / "),
                    `1 ${member.unit}`,
                ]
                    .filter(Boolean)
                    .join(" · "),
            )
            .join("\n"),
        quantity: item.quantity,
        amount: item.amount,
    }))

    const widths = [
        adaptiveColumnWidth(
            RECEIPT_HEADERS[0],
            [...rows.map((r) => r.name), "合计（含税）"],
            24,
            36,
        ),
        adaptiveColumnWidth(
            RECEIPT_HEADERS[1],
            rows.map((r) => r.spec),
            20,
            34,
        ),
        adaptiveColumnWidth(
            RECEIPT_HEADERS[2],
            rows.map((r) => r.members),
            28,
            48,
        ),
        adaptiveColumnWidth(
            RECEIPT_HEADERS[3],
            [...rows.map((r) => r.quantity), content.quantity],
            14,
            18,
        ),
        adaptiveColumnWidth(
            RECEIPT_HEADERS[4],
            [...rows.map((r) => r.amount), content.total],
            18,
            24,
        ),
    ]
    applyColumnWidths(sheet, widths)

    const totalWidth = widths.reduce((sum, w) => sum + w, 0)
    const metaText = [
        `客户名称：${receipt.customer_name}`,
        [
            `方案编号：${receipt.proposal_no}`,
            `提交时间：${content.submittedAt}`,
            "状态：选品已提交",
            `共 ${rows.length} 项商品`,
        ].join("    |    "),
    ].join("\n")
    const metaHeight = estimateRowHeight([metaText], [totalWidth], {
        minHeight: 40,
        maxHeight: 110,
        lineHeight: 17,
        paddingY: 10,
    })

    styleTitleBanner(sheet, 1, columnCount, "选品确认回执", {
        height: 38,
        fontSize: 17,
    })
    styleMetaBanner(sheet, 2, columnCount, metaText, { height: metaHeight })
    const headerRow = styleHeaderRow(sheet, 3, columnCount, {
        headers: RECEIPT_HEADERS,
        height: 30,
        fontSize: 10.5,
    })

    if (rows.length === 0) {
        styleNoticeRow(sheet, 4, columnCount, "暂无已提交的选品明细。", {
            closingBorder: false,
        })
    } else {
        for (const [index, item] of rows.entries()) {
            const qty = numericOrDash(item.quantity, EXCEL_NUM_FMT.integer)
            const amount = numericOrDash(item.amount, EXCEL_NUM_FMT.currency)
            const row = sheet.addRow([
                item.name,
                item.spec,
                item.members,
                qty.value,
                amount.value,
            ])

            const height = estimateRowHeight(
                [
                    item.name,
                    item.spec,
                    item.members,
                    item.quantity ?? "—",
                    item.amount ?? "—",
                ],
                widths,
                { minHeight: 26, maxHeight: 360, lineHeight: 16, paddingY: 10 },
            )

            styleDataRow(row, columnCount, {
                colSpecs: [
                    {
                        align: "left",
                        emphasis: "primary",
                        numFmt: EXCEL_NUM_FMT.text,
                    },
                    {
                        align: "left",
                        emphasis: "body",
                        numFmt: EXCEL_NUM_FMT.text,
                    },
                    {
                        align: "left",
                        emphasis: "muted",
                        numFmt: EXCEL_NUM_FMT.text,
                    },
                    {
                        align: qty.isEmpty ? "center" : "right",
                        emphasis: qty.isEmpty ? "muted" : "body",
                        numFmt: qty.numFmt,
                    },
                    {
                        align: amount.isEmpty ? "center" : "right",
                        emphasis: amount.isEmpty ? "muted" : "primary",
                        numFmt: amount.numFmt,
                    },
                ],
                isAlt: index % 2 === 1,
                height,
            })
        }
    }

    const totalQty = numericOrDash(content.quantity, EXCEL_NUM_FMT.integer)
    const totalAmount = numericOrDash(content.total, EXCEL_NUM_FMT.currency)
    const totalRow = sheet.addRow([
        "合计（含税）",
        "",
        "",
        totalQty.value,
        totalAmount.value,
    ])
    styleDataRow(totalRow, columnCount, {
        rowTone: "summary",
        isLastRow: true,
        height: 30,
        colSpecs: [
            { align: "left", emphasis: "navy", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "muted", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "muted", numFmt: EXCEL_NUM_FMT.text },
            {
                align: totalQty.isEmpty ? "center" : "right",
                emphasis: totalQty.isEmpty ? "muted" : "navy",
                numFmt: totalQty.numFmt,
            },
            {
                align: totalAmount.isEmpty ? "center" : "right",
                emphasis: totalAmount.isEmpty ? "muted" : "navy",
                numFmt: totalAmount.numFmt,
            },
        ],
    })

    const spacerRow = sheet.addRow([])
    spacerRow.height = 10

    const footerNotes = [
        "选品结果已保存。如需调整，请联系销售。",
        ...content.notices,
    ]
    for (const [index, note] of footerNotes.entries()) {
        const rowNumber = sheet.rowCount + 1
        const noteHeight = estimateRowHeight([note], [totalWidth], {
            minHeight: 26,
            maxHeight: 160,
            lineHeight: 16,
            paddingY: 8,
        })
        styleNoticeRow(sheet, rowNumber, columnCount, note, {
            align: "left",
            height: noteHeight,
            fontSize: 9.5,
            closingBorder: index === footerNotes.length - 1,
        })
    }

    applySheetChrome(sheet, {
        ySplit: headerRow.number,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        printTitlesRow: `1:${headerRow.number}`,
    })

    downloadBlob(
        await workbookBlob(workbook),
        `选品清单-${receipt.proposal_no.replace(/[^\p{L}\p{N}_-]/gu, "_")}.xlsx`,
        {
            linkId: "sales-selection-receipt-download-file",
            revokeDelayMs: 30_000,
        },
    )
}
