import { createWorkbook, downloadWorkbook } from "@/lib/xlsx"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    adaptiveColumnWidth,
    applyColumnWidths,
    applySheetChrome,
    estimateRowHeight,
    styleDataRow,
    styleHeaderRow,
    type CellEmphasis,
    type DataColumnSpec,
} from "@/lib/xlsx-style"
import { IMPORT_RESULT_LABELS } from "../labels"
import type { BackgroundJobItemStatus, ProductImportResults } from "../api"

function sourceColumnSpec(header: string): DataColumnSpec {
    if (header === "产品名称") {
        return {
            align: "left",
            emphasis: "primary",
            numFmt: EXCEL_NUM_FMT.text,
        }
    }
    if (header === "产品主图" || header === "产品副图") {
        return {
            align: "center",
            emphasis: "muted",
            numFmt: EXCEL_NUM_FMT.text,
        }
    }
    if (
        header.includes("价") ||
        header.includes("起订量") ||
        header.includes("税率")
    ) {
        return {
            align: "right",
            emphasis: "body",
            numFmt: EXCEL_NUM_FMT.text,
        }
    }
    return {
        align: "left",
        emphasis: "body",
        numFmt: EXCEL_NUM_FMT.text,
    }
}

function sourceColumnBounds(header: string): [number, number] {
    if (header === "产品名称") return [22, 42]
    if (header === "产品主图" || header === "产品副图") return [16, 26]
    if (
        header.includes("价") ||
        header.includes("起订量") ||
        header.includes("税率")
    ) {
        return [16, 26]
    }
    return [16, 34]
}

function rowStatusEmphasis(
    status: BackgroundJobItemStatus,
    outcomeUnknown: boolean,
): CellEmphasis {
    if (outcomeUnknown) return "warning"
    if (status === "failed") return "danger"
    if (status === "success") return "success"
    return "warning"
}

/** 用文本保留编码、条码和金额原值，源图片公式也按文本写入。 */
export async function downloadProductImportResults(
    results: ProductImportResults,
    status: BackgroundJobItemStatus,
    jobNo: string,
) {
    const workbook = await createWorkbook()
    const sheet = workbook.addWorksheet("逐行结果")
    const headers = [
        "原 Excel 行号",
        "处理结果",
        "处理说明",
        ...results.headers,
    ]
    const totalCols = headers.length
    sheet.addRow(headers)

    const rowValues: (string | number)[][] = []
    for (const row of results.rows) {
        const resultLabel = row.outcome_unknown
            ? "结果待核对"
            : status === "failed"
              ? "执行失败"
              : IMPORT_RESULT_LABELS[status]
        const values: (string | number)[] = [
            row.source_row_no,
            resultLabel,
            row.result_summary ?? "",
            ...results.headers.map((_, index) => row.cells[index] ?? ""),
        ]
        rowValues.push(values)
        sheet.addRow(values)
    }

    const widths = headers.map((header, colIndex) => {
        const values = rowValues.map((item) => item[colIndex])
        if (colIndex === 0) return adaptiveColumnWidth(header, values, 14, 18)
        if (colIndex === 1) return adaptiveColumnWidth(header, values, 14, 18)
        if (colIndex === 2) return adaptiveColumnWidth(header, values, 32, 60)
        const [minWidth, maxWidth] = sourceColumnBounds(header)
        return adaptiveColumnWidth(header, values, minWidth, maxWidth)
    })
    applyColumnWidths(sheet, widths)
    for (let col = 2; col <= totalCols; col += 1) {
        sheet.getColumn(col).numFmt = EXCEL_NUM_FMT.text
    }

    styleHeaderRow(sheet, 1, totalCols, {
        dangerCols: status === "failed" ? [2, 3] : undefined,
        height: 38,
    })

    const sourceSpecs = results.headers.map(sourceColumnSpec)
    results.rows.forEach((row, index) => {
        const statusEmphasis = rowStatusEmphasis(status, row.outcome_unknown)
        const summaryEmphasis: CellEmphasis = row.outcome_unknown
            ? "warning"
            : status === "failed"
              ? "danger"
              : "body"
        const colSpecs: DataColumnSpec[] = [
            {
                align: "center",
                emphasis: "muted",
                numFmt: EXCEL_NUM_FMT.integer,
            },
            {
                align: "center",
                emphasis: statusEmphasis,
                numFmt: EXCEL_NUM_FMT.text,
            },
            {
                align: "left",
                emphasis: summaryEmphasis,
                bold: false,
                numFmt: EXCEL_NUM_FMT.text,
            },
            ...sourceSpecs,
        ]
        styleDataRow(sheet.getRow(index + 2), totalCols, {
            colSpecs,
            isAlt: index % 2 === 1,
            isLastRow: index === results.rows.length - 1,
            height: estimateRowHeight(rowValues[index], widths, {
                minHeight: 24,
                maxHeight: 160,
            }),
        })
    })

    const tabColor =
        status === "failed"
            ? EXCEL_PALETTE.dangerTab
            : status === "success"
              ? EXCEL_PALETTE.deliveryTab
              : EXCEL_PALETTE.navyDark
    applySheetChrome(sheet, {
        ySplit: 1,
        showGridLines: false,
        tabColor,
        orientation: "landscape",
        fitToWidth: 1,
        fitToHeight: 0,
        printTitlesRow: "1:1",
        autoFilter: {
            headerRow: 1,
            colCount: totalCols,
            lastRow: Math.max(1, results.rows.length + 1),
        },
    })
    await downloadWorkbook(
        workbook,
        `商品导入-${jobNo}-${IMPORT_RESULT_LABELS[status]}.xlsx`,
    )
}
