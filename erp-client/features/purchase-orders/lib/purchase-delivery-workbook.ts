import { fullDeliveryAddress } from "@/lib/delivery-address"
import { compactFixed } from "@/lib/fixed-decimal"
import { createWorkbook, downloadWorkbook, workbookBlob } from "@/lib/xlsx"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    adaptiveColumnWidth,
    applyColumnWidths,
    applySheetChrome,
    estimateRowHeight,
    quantityNumFmt,
    styleDataRow,
    styleGuideSheet,
    styleHeaderRow,
    styleMetaBanner,
    styleNoticeRow,
    styleTitleBanner,
    type DataColumnSpec,
} from "@/lib/xlsx-style"
import {
    buildPurchaseDeliveryPlanSummary,
    purchaseDeliveryWorkbookFileName,
    type PurchaseDeliveryPlanLine,
} from "./purchase-delivery-plan"

export type PurchaseDeliveryWorkbookInput = Readonly<{
    documentLabel?: string
    supplierName: string
    lines: readonly PurchaseDeliveryPlanLine[]
}>

const DETAIL_HEADERS = [
    "序号",
    "商品名称",
    "规格",
    "收货人",
    "联系电话",
    "收货地区",
    "详细地址",
    "完整地址",
    "数量",
    "单位",
    "预计交期",
] as const

const DETAIL_WIDTH_BOUNDS: readonly (readonly [number, number])[] = [
    [7, 10],
    [20, 34],
    [14, 26],
    [12, 18],
    [15, 22],
    [16, 28],
    [24, 42],
    [30, 50],
    [11, 16],
    [8, 12],
    [13, 16],
]

const SUMMARY_HEADERS = [
    "序号",
    "商品名称",
    "规格",
    "采购数量",
    "单位",
    "已分配数量",
    "地址条数",
    "预计交期",
] as const

const SUMMARY_WIDTH_BOUNDS: readonly (readonly [number, number])[] = [
    [7, 10],
    [22, 36],
    [14, 26],
    [12, 16],
    [8, 12],
    [12, 16],
    [11, 14],
    [13, 16],
]

const EXACT_DECIMAL_RE = /^-?\d+(?:\.\d{1,6})?$/
const UNASSIGNED_ADDRESS_LABEL = "未指定交付地址，履约前补齐"

function outwardQuantityCell(raw: string): {
    value: number | string
    displayText: string
    numFmt: string
} {
    const text = compactFixed(raw)
    if (EXACT_DECIMAL_RE.test(text)) {
        const digits = text.replace("-", "").replace(".", "")
        if (digits.length <= 15) {
            // fixed-decimal-display-boundary: outward read-only Excel cell uses exact number for SUM/formatting.
            const parsed = Number(text)
            if (Number.isFinite(parsed) && String(parsed) === text) {
                return {
                    value: parsed,
                    displayText: text,
                    numFmt: quantityNumFmt(text),
                }
            }
        }
    }
    return { value: text, displayText: text, numFmt: EXCEL_NUM_FMT.text }
}

async function buildWorkbook(input: PurchaseDeliveryWorkbookInput) {
    const summary = buildPurchaseDeliveryPlanSummary(input.lines)
    const workbook = await createWorkbook()

    const metaParts = [
        `供应商：${input.supplierName}`,
        ...(input.documentLabel ? [`采购单：${input.documentLabel}`] : []),
        `商品项数：${summary.itemGroups.length}`,
        `地址分配：${summary.totalRows} 条`,
        `独立收货地址：${summary.uniqueAddressCount} 处`,
        ...(summary.unassignedLineCount > 0
            ? [`待补地址商品：${summary.unassignedLineCount} 项`]
            : []),
    ]
    const metaText = metaParts.join(" ｜ ")

    // 1. 发货地址明细（只读对外单据）
    const detailSheet = workbook.addWorksheet("发货地址明细")
    type DetailRecord = {
        groupIndex: number
        isGroupStart: boolean
        isUnassigned: boolean
        values: (string | number)[]
        displayValues: string[]
        qtyNumFmt: string
    }
    const detailRecords: DetailRecord[] = []
    let rowSequence = 0

    summary.itemGroups.forEach((group, groupIndex) => {
        if (group.allocations.length === 0) {
            rowSequence += 1
            const qty = outwardQuantityCell(group.quantity)
            const values: (string | number)[] = [
                rowSequence,
                group.itemName,
                group.itemSku ?? "",
                "",
                "",
                "",
                UNASSIGNED_ADDRESS_LABEL,
                UNASSIGNED_ADDRESS_LABEL,
                qty.value,
                group.unit,
                group.expectedDeliveryDate ?? "",
            ]
            detailRecords.push({
                groupIndex,
                isGroupStart: true,
                isUnassigned: true,
                values,
                displayValues: values.map((v, i) =>
                    i === 8 ? qty.displayText : String(v),
                ),
                qtyNumFmt: qty.numFmt,
            })
            return
        }

        group.allocations.forEach((row, allocIndex) => {
            rowSequence += 1
            const qty = outwardQuantityCell(row.quantity)
            const values: (string | number)[] = [
                rowSequence,
                group.itemName,
                group.itemSku ?? "",
                row.recipient,
                row.phone,
                row.region_name ?? "",
                row.address,
                fullDeliveryAddress(row),
                qty.value,
                group.unit,
                group.expectedDeliveryDate ?? "",
            ]
            detailRecords.push({
                groupIndex,
                isGroupStart: allocIndex === 0,
                isUnassigned: false,
                values,
                displayValues: values.map((v, i) =>
                    i === 8 ? qty.displayText : String(v),
                ),
                qtyNumFmt: qty.numFmt,
            })
        })
    })

    const detailWidths = DETAIL_HEADERS.map((header, colIndex) => {
        const [minWidth, maxWidth] = DETAIL_WIDTH_BOUNDS[colIndex] ?? [14, 32]
        return adaptiveColumnWidth(
            header,
            detailRecords.map((record) => record.displayValues[colIndex]),
            minWidth,
            maxWidth,
        )
    })

    styleTitleBanner(detailSheet, 1, DETAIL_HEADERS.length, "采购发货地址明细")
    styleMetaBanner(detailSheet, 2, DETAIL_HEADERS.length, metaText)
    styleHeaderRow(detailSheet, 3, DETAIL_HEADERS.length, {
        headers: DETAIL_HEADERS,
    })
    applyColumnWidths(detailSheet, detailWidths)
    detailSheet.getColumn(3).numFmt = EXCEL_NUM_FMT.text
    detailSheet.getColumn(5).numFmt = EXCEL_NUM_FMT.text
    detailSheet.getColumn(11).numFmt = EXCEL_NUM_FMT.text

    if (detailRecords.length === 0) {
        styleNoticeRow(
            detailSheet,
            4,
            DETAIL_HEADERS.length,
            "暂无可导出的发货地址明细",
        )
    } else {
        detailRecords.forEach((record, index) => {
            const row = detailSheet.addRow(record.values)
            const colSpecs: DataColumnSpec[] = [
                {
                    align: "center",
                    emphasis: "navy",
                    numFmt: EXCEL_NUM_FMT.integer,
                },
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
                    align: "left",
                    emphasis: "primary",
                    bold: false,
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: record.isUnassigned ? "warning" : "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: record.isUnassigned ? "warning" : "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "right",
                    emphasis: "primary",
                    numFmt: record.qtyNumFmt,
                },
                {
                    align: "center",
                    emphasis: "muted",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "center",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
            ]
            styleDataRow(row, DETAIL_HEADERS.length, {
                colSpecs,
                isAlt: record.groupIndex % 2 === 1,
                useGroupStripe: true,
                isGroupStart: record.isGroupStart,
                isLastRow: index === detailRecords.length - 1,
                height: estimateRowHeight(record.displayValues, detailWidths, {
                    minHeight: 24,
                    maxHeight: 140,
                }),
            })
        })
    }

    applySheetChrome(detailSheet, {
        ySplit: 3,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        printTitlesRow: "1:3",
        autoFilter: {
            headerRow: 3,
            colCount: DETAIL_HEADERS.length,
            lastRow: Math.max(3, 3 + detailRecords.length),
        },
    })

    // 2. 商品汇总（只读对外汇总）
    const summarySheet = workbook.addWorksheet("商品汇总")
    const summaryRecords = summary.itemGroups.map((group, index) => {
        const purchaseQty = outwardQuantityCell(group.quantity)
        const allocatedQty = outwardQuantityCell(group.allocatedTotal)
        const addressCount = group.allocations.length
        const values: (string | number)[] = [
            index + 1,
            group.itemName,
            group.itemSku ?? "",
            purchaseQty.value,
            group.unit,
            allocatedQty.value,
            addressCount,
            group.expectedDeliveryDate ?? "",
        ]
        return {
            isUnassigned: addressCount === 0,
            values,
            displayValues: [
                String(index + 1),
                group.itemName,
                group.itemSku ?? "",
                purchaseQty.displayText,
                group.unit,
                allocatedQty.displayText,
                String(addressCount),
                group.expectedDeliveryDate ?? "",
            ],
            purchaseNumFmt: purchaseQty.numFmt,
            allocatedNumFmt: allocatedQty.numFmt,
        }
    })

    const summaryWidths = SUMMARY_HEADERS.map((header, colIndex) => {
        const [minWidth, maxWidth] = SUMMARY_WIDTH_BOUNDS[colIndex] ?? [14, 32]
        return adaptiveColumnWidth(
            header,
            summaryRecords.map((record) => record.displayValues[colIndex]),
            minWidth,
            maxWidth,
        )
    })

    styleTitleBanner(
        summarySheet,
        1,
        SUMMARY_HEADERS.length,
        "采购商品发货汇总",
    )
    styleMetaBanner(summarySheet, 2, SUMMARY_HEADERS.length, metaText)
    styleHeaderRow(summarySheet, 3, SUMMARY_HEADERS.length, {
        headers: SUMMARY_HEADERS,
    })
    applyColumnWidths(summarySheet, summaryWidths)
    summarySheet.getColumn(3).numFmt = EXCEL_NUM_FMT.text
    summarySheet.getColumn(8).numFmt = EXCEL_NUM_FMT.text

    if (summaryRecords.length === 0) {
        styleNoticeRow(
            summarySheet,
            4,
            SUMMARY_HEADERS.length,
            "暂无采购商品明细",
        )
    } else {
        summaryRecords.forEach((record, index) => {
            const row = summarySheet.addRow(record.values)
            const colSpecs: DataColumnSpec[] = [
                {
                    align: "center",
                    emphasis: "navy",
                    numFmt: EXCEL_NUM_FMT.integer,
                },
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
                    align: "right",
                    emphasis: "primary",
                    numFmt: record.purchaseNumFmt,
                },
                {
                    align: "center",
                    emphasis: "muted",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "right",
                    emphasis: record.isUnassigned ? "warning" : "primary",
                    numFmt: record.allocatedNumFmt,
                },
                {
                    align: "right",
                    emphasis: record.isUnassigned ? "warning" : "body",
                    numFmt: EXCEL_NUM_FMT.integer,
                },
                {
                    align: "center",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
            ]
            styleDataRow(row, SUMMARY_HEADERS.length, {
                colSpecs,
                isAlt: index % 2 === 1,
                isLastRow: index === summaryRecords.length - 1,
                height: estimateRowHeight(record.displayValues, summaryWidths, {
                    minHeight: 24,
                    maxHeight: 120,
                }),
            })
        })
    }

    applySheetChrome(summarySheet, {
        ySplit: 3,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.deliveryTab,
        orientation: "landscape",
        printTitlesRow: "1:3",
        autoFilter: {
            headerRow: 3,
            colCount: SUMMARY_HEADERS.length,
            lastRow: Math.max(3, 3 + summaryRecords.length),
        },
    })

    // 3. 单据说明（卡片排版）
    const infoSheet = workbook.addWorksheet("单据说明")
    const infoEntries: (readonly [string, string])[] = [
        ["供应商", input.supplierName],
        ...(input.documentLabel
            ? ([["采购单标识", input.documentLabel]] as const)
            : []),
        ["商品项数", String(summary.itemGroups.length)],
        ["地址分配条数", String(summary.totalRows)],
        ["独立收货地址数", String(summary.uniqueAddressCount)],
        [
            "使用说明",
            "本表仅包含本采购单对应的收件安排，联系电话已设置为文本格式，可直接用于打单发货。",
        ],
    ]
    styleGuideSheet(infoSheet, {
        title: "采购发货地址明细 · 单据说明",
        subtitle: "本工作簿仅面向供应商发货协同，不含内部销售客户与成本信息。",
        entries: infoEntries,
        labelWidth: 20,
        contentWidth: 74,
        tabColor: EXCEL_PALETTE.guideTab,
        orientation: "portrait",
    })

    return workbook
}

/** 生成对供应商发货地址明细 Excel（.xlsx）Blob，不含内部销售客户与成本信息。 */
export async function createPurchaseDeliveryWorkbookBlob(
    input: PurchaseDeliveryWorkbookInput,
): Promise<Blob> {
    return workbookBlob(await buildWorkbook(input))
}

/** 直接下载对供应商发货地址明细 Excel 文件。 */
export async function downloadPurchaseDeliveryWorkbook(
    input: PurchaseDeliveryWorkbookInput,
    fileName?: string,
): Promise<void> {
    await downloadWorkbook(
        await buildWorkbook(input),
        fileName ?? purchaseDeliveryWorkbookFileName(input.supplierName),
        {
            linkId: "purchase-order-delivery-workbook-file",
            revokeDelayMs: 60_000,
        },
    )
}
