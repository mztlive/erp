import type { Cell } from "exceljs"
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
    styleGuideSheet,
    styleHeaderRow,
    styleMetaBanner,
    styleNoticeRow,
    styleTitleBanner,
    type DataColumnSpec,
} from "@/lib/xlsx-style"
import { compactFixed, compareDecimal } from "@/lib/fixed-decimal"
import { CARRIER_OPTIONS } from "@/lib/business-options"
import {
    MAX_PACKING_ADDRESSES,
    MAX_PACKING_ITEM_LINKS,
    MAX_PACKING_PACKAGES,
    packingIssues,
    packingSum,
    unpackedItems,
    type DeliveryAddressSnapshot,
    type DeliveryPackage,
    type DeliveryPacking,
} from "./delivery-packing"

const sheetName = "发货包裹"
const metadataName = "模板信息"
const templateVersionV1 = "fulfillment-packages-v1"
const templateVersionV2 = "fulfillment-packages-v2"

const headersV1 = [
    "收货人",
    "联系电话",
    "收货地址",
    "商品",
    "本次发货数量",
    "包裹数量",
    "物流公司",
    "物流单号",
    "地址标识",
    "商品标识",
] as const

const headersV2 = [
    "收货人",
    "联系电话",
    "收货地址",
    "商品",
    "本次发货数量",
    "包裹数量",
    "包裹分组（箱号）",
    "物流公司",
    "物流单号",
    "地址标识",
    "商品标识",
] as const

export type PackingImportContext = {
    operationId: string
    source: DeliveryAddressSnapshot
    packing: DeliveryPacking
    itemName: (id: string) => string
}

export type PackingImportPreview = {
    packing: DeliveryPacking
    addresses: Array<{ key: string; before: number; after: number }>
    rows: number
    pendingTrackingCount: number
}

export type PackingImportErrorItem = {
    row?: number
    location: string
    message: string
}

export class PackingImportValidationError extends Error {
    errors: PackingImportErrorItem[]
    constructor(message: string, errors: PackingImportErrorItem[]) {
        super(message)
        this.name = "PackingImportValidationError"
        this.errors = errors
    }
}

function checkSource({ source, packing }: PackingImportContext) {
    if (source.source_version !== packing.source_version) {
        throw new Error("收货安排已变化，请刷新后重新下载模板")
    }
}

const PACKING_VISIBLE_COL_COUNT = headersV2.length - 2
const PACKING_EDITABLE_COLS = [6, 7, 8, 9] as const
const PACKING_TEMPLATE_WIDTH_BOUNDS: readonly (readonly [number, number])[] = [
    [12, 20],
    [15, 22],
    [28, 48],
    [20, 36],
    [14, 18],
    [12, 16],
    [18, 22],
    [16, 24],
    [24, 34],
]
const PACKING_TEMPLATE_COL_SPECS: readonly DataColumnSpec[] = [
    { align: "left", emphasis: "primary", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "primary", numFmt: EXCEL_NUM_FMT.text },
    { align: "right", emphasis: "primary", numFmt: EXCEL_NUM_FMT.text },
    { align: "right", editable: true, numFmt: EXCEL_NUM_FMT.text },
    { align: "center", editable: true, numFmt: EXCEL_NUM_FMT.text },
    { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
    { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
]

const PACKING_DETAIL_HEADERS = [
    "收货人",
    "联系电话",
    "收货地址",
    "包裹序号",
    "物流公司",
    "物流单号",
    "商品名称",
    "SKU",
    "装箱数量",
    "单位",
] as const

const PACKING_DETAIL_WIDTH_BOUNDS: readonly (readonly [number, number])[] = [
    [12, 18],
    [15, 22],
    [26, 46],
    [11, 15],
    [14, 20],
    [18, 30],
    [20, 36],
    [14, 24],
    [12, 16],
    [8, 12],
]

const PACKING_SUMMARY_HEADERS = [
    "收货人",
    "商品名称",
    "SKU",
    "应发数量",
    "本次发货",
    "已装箱数量",
    "未装箱数量",
    "单位",
] as const

const PACKING_SUMMARY_WIDTH_BOUNDS: readonly (readonly [number, number])[] = [
    [12, 18],
    [22, 38],
    [14, 24],
    [12, 16],
    [12, 16],
    [12, 16],
    [12, 16],
    [8, 12],
]

const EXACT_DECIMAL_RE = /^-?\d+(?:\.\d{1,6})?$/

function outwardQuantityCell(raw: string): {
    value: number | string
    displayText: string
    numFmt: string
} {
    const text = compactFixed(raw)
    if (EXACT_DECIMAL_RE.test(text)) {
        const digits = text.replace("-", "").replace(".", "")
        if (digits.length <= 15) {
            // fixed-decimal-display-boundary: outward read-only packing list uses exact number for SUM/formatting.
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

/** 模板保留真实地址及商品身份；支持按「包裹分组（箱号）」先导装箱方案后补单号。 */
export async function createPackingWorkbook(context: PackingImportContext) {
    checkSource(context)

    type PackingTemplateRowRecord = {
        destGroupIndex: number
        isGroupStart: boolean
        values: string[]
    }
    const rowRecords: PackingTemplateRowRecord[] = []
    let destGroupIndex = 0

    for (const destination of context.source.destinations) {
        if (destination.pending_address) continue
        const parcels = context.packing.packages.filter(
            (parcel) => parcel.destination_key === destination.key,
        )
        let boxNo = 0
        const rows = [
            ...parcels.flatMap((parcel) => {
                boxNo += 1
                const groupLabel = `${boxNo}号箱`
                return parcel.items.map((item) => ({
                    ...item,
                    boxGroup: groupLabel,
                    carrier: parcel.carrier,
                    tracking: parcel.tracking_no,
                }))
            }),
            ...unpackedItems(context.packing, destination.key).map((item) => {
                boxNo += 1
                return {
                    ...item,
                    boxGroup: `${boxNo}号箱`,
                    carrier: "",
                    tracking: "",
                }
            }),
        ]
        if (!rows.length) continue
        rows.forEach((item, rowIndex) => {
            const dispatch = context.packing.dispatch
                .find((row) => row.destination_key === destination.key)
                ?.items.find(
                    (row) => row.delivery_line_id === item.delivery_line_id,
                )
            rowRecords.push({
                destGroupIndex,
                isGroupStart: rowIndex === 0,
                values: [
                    destination.recipient,
                    destination.phone,
                    destination.address,
                    context.itemName(item.delivery_line_id),
                    compactFixed(dispatch?.quantity ?? "0"),
                    compactFixed(item.quantity),
                    item.boxGroup,
                    item.carrier,
                    item.tracking,
                    destination.key,
                    item.delivery_line_id,
                ],
            })
        })
        destGroupIndex += 1
    }

    if (rowRecords.length === 0) {
        throw new Error("没有可导出的发货商品，请先补齐地址并填写本次发货数量")
    }

    const workbook = await createWorkbook()
    const sheet = workbook.addWorksheet(sheetName)
    sheet.addRow([...headersV2])

    const visibleWidths = headersV2
        .slice(0, PACKING_VISIBLE_COL_COUNT)
        .map((header, colIndex) => {
            const [minWidth, maxWidth] = PACKING_TEMPLATE_WIDTH_BOUNDS[
                colIndex
            ] ?? [14, 32]
            return adaptiveColumnWidth(
                header,
                rowRecords.map((record) => record.values[colIndex]),
                minWidth,
                maxWidth,
            )
        })

    applyColumnWidths(sheet, [...visibleWidths, 20, 20])
    sheet.columns.forEach((column, index) => {
        column.numFmt = EXCEL_NUM_FMT.text
        column.hidden = index >= PACKING_VISIBLE_COL_COUNT
    })
    styleHeaderRow(sheet, 1, PACKING_VISIBLE_COL_COUNT, {
        editableCols: PACKING_EDITABLE_COLS,
    })

    rowRecords.forEach((record, index) => {
        const row = sheet.addRow(record.values)
        styleDataRow(row, PACKING_VISIBLE_COL_COUNT, {
            colSpecs: PACKING_TEMPLATE_COL_SPECS,
            isAlt: record.destGroupIndex % 2 === 1,
            useGroupStripe: true,
            isGroupStart: record.isGroupStart,
            isLastRow: index === rowRecords.length - 1,
            zoneBoundaryBeforeCol: 6,
            height: estimateRowHeight(
                record.values.slice(0, PACKING_VISIBLE_COL_COUNT),
                visibleWidths,
                { minHeight: 24, maxHeight: 140 },
            ),
            defaultNumFmt: EXCEL_NUM_FMT.text,
        })
    })

    applySheetChrome(sheet, {
        xSplit: 3,
        ySplit: 1,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        printTitlesRow: "1:1",
        autoFilter: {
            headerRow: 1,
            colCount: headersV2.length,
            lastRow: Math.max(1, rowRecords.length + 1),
        },
    })

    const notes = workbook.addWorksheet("填写说明")
    styleGuideSheet(notes, {
        title: "发货包裹导入模板 · 填写说明",
        subtitle:
            "深海蓝列为只读地址与商品基准（请勿修改），暖琥珀列为可编辑装箱与物流区；请勿改动第 1 行表头及隐藏列。",
        entries: [
            [
                "覆盖范围",
                "仅替换文件中出现的地址的全部包裹，其他地址保留。请整行删除不需要覆盖的地址，不能仅清空物流。",
            ],
            [
                "拆包规则",
                "每行是一件包裹中的一种商品。拆包时复制整行（包含隐藏列），修改包裹数量、包裹分组（箱号）或单号。",
            ],
            [
                "合包与箱号",
                "同地址、同「物流公司+单号」自动合为一个包裹；若单号暂未确定，可先填写相同的「包裹分组（箱号）」（如 1号箱、2号箱），导入为草稿后再扫码补单号。",
            ],
            [
                "可编辑列",
                "只修改包裹数量、包裹分组（箱号）、物流公司和物流单号。收货人、电话、地址、商品及隐藏列不得修改；不支持新增地址。",
            ],
            [
                "数量校验",
                "每个导入地址必须包含本次发货的全部商品，各商品的包裹数量合计必须等于页面上的本次发货数量。部分发货请先在页面修改本次数量，再下载模板。",
            ],
            [
                "格式要求",
                "电话、物流单号必须保留文本格式，不能使用公式。数量必须大于0，最多6位小数。",
            ],
            [
                "常用物流公司",
                `${CARRIER_OPTIONS.map((option) => option.label).join("、")}；其他物流公司可直接填写名称。`,
            ],
            [
                "文件上限",
                `仅支持当前任务导出的 .xlsx，文件最多 5 MB，最多 ${MAX_PACKING_ITEM_LINKS} 行包裹商品。`,
            ],
            [
                "导入确认",
                "上传后核对覆盖预览，确认后更新页面录入；须再保存草稿或确认发货。校验存在错误时会展示完整错误清单，整次导入不生效。",
            ],
        ],
        labelWidth: 18,
        contentWidth: 94,
        tabColor: EXCEL_PALETTE.guideTab,
        orientation: "portrait",
    })

    const metadata = workbook.addWorksheet(metadataName, {
        state: "veryHidden",
    })
    metadata.addRow([
        templateVersionV2,
        context.operationId,
        context.source.source_version,
    ])
    return workbookBlob(workbook)
}

/** 导出按地址与包裹整理的装箱清单 Excel，方便仓储拣货与供应商核对。 */
export async function exportPackingListWorkbook(
    context: PackingImportContext & {
        itemSku?: (id: string) => string
        unit: (id: string) => string
    },
) {
    const workbook = await createWorkbook()

    // 1. 装箱明细（对外只读拣货/核对表）
    const detailSheet = workbook.addWorksheet("装箱明细")
    type DetailRecord = {
        destGroupIndex: number
        isGroupStart: boolean
        pendingAddress: boolean
        missingCarrier: boolean
        missingTracking: boolean
        values: (string | number)[]
        displayValues: string[]
        qtyNumFmt: string
    }
    const detailRecords: DetailRecord[] = []
    let parcelSeq = 0
    let detailDestGroupIndex = 0

    for (const destination of context.source.destinations) {
        const parcels = context.packing.packages.filter(
            (row) => row.destination_key === destination.key,
        )
        let isFirstForDest = true
        for (const parcel of parcels) {
            parcelSeq += 1
            for (const item of parcel.items) {
                const qty = outwardQuantityCell(item.quantity)
                const pendingAddress = !destination.recipient
                const missingCarrier = !parcel.carrier
                const missingTracking = !parcel.tracking_no
                const recipient = destination.recipient || "待补地址"
                const carrier = parcel.carrier || "未选择"
                const tracking = parcel.tracking_no || "待填单号"
                const itemName = context.itemName(item.delivery_line_id)
                const sku = context.itemSku?.(item.delivery_line_id) ?? ""
                const unit = context.unit(item.delivery_line_id)
                const values: (string | number)[] = [
                    recipient,
                    destination.phone,
                    destination.address,
                    `包裹 #${parcelSeq}`,
                    carrier,
                    tracking,
                    itemName,
                    sku,
                    qty.value,
                    unit,
                ]
                detailRecords.push({
                    destGroupIndex: detailDestGroupIndex,
                    isGroupStart: isFirstForDest,
                    pendingAddress,
                    missingCarrier,
                    missingTracking,
                    values,
                    displayValues: [
                        recipient,
                        destination.phone,
                        destination.address,
                        `包裹 #${parcelSeq}`,
                        carrier,
                        tracking,
                        itemName,
                        sku,
                        qty.displayText,
                        unit,
                    ],
                    qtyNumFmt: qty.numFmt,
                })
                isFirstForDest = false
            }
        }
        if (!isFirstForDest) {
            detailDestGroupIndex += 1
        }
    }

    const detailWidths = PACKING_DETAIL_HEADERS.map((header, colIndex) => {
        const [minWidth, maxWidth] = PACKING_DETAIL_WIDTH_BOUNDS[colIndex] ?? [
            14, 32,
        ]
        return adaptiveColumnWidth(
            header,
            detailRecords.map((record) => record.displayValues[colIndex]),
            minWidth,
            maxWidth,
        )
    })

    styleTitleBanner(
        detailSheet,
        1,
        PACKING_DETAIL_HEADERS.length,
        "发货装箱明细",
    )
    styleMetaBanner(
        detailSheet,
        2,
        PACKING_DETAIL_HEADERS.length,
        `收货地址：${context.source.destinations.length} 处 ｜ 包裹总数：${parcelSeq} 个 ｜ 装箱明细：${detailRecords.length} 行`,
    )
    styleHeaderRow(detailSheet, 3, PACKING_DETAIL_HEADERS.length, {
        headers: PACKING_DETAIL_HEADERS,
    })
    applyColumnWidths(detailSheet, detailWidths)
    detailSheet.getColumn(2).numFmt = EXCEL_NUM_FMT.text
    detailSheet.getColumn(6).numFmt = EXCEL_NUM_FMT.text
    detailSheet.getColumn(8).numFmt = EXCEL_NUM_FMT.text

    if (detailRecords.length === 0) {
        styleNoticeRow(
            detailSheet,
            4,
            PACKING_DETAIL_HEADERS.length,
            "当前暂无已登记的装箱包裹明细",
        )
    } else {
        detailRecords.forEach((record, index) => {
            const row = detailSheet.addRow(record.values)
            const colSpecs: DataColumnSpec[] = [
                {
                    align: "left",
                    emphasis: record.pendingAddress ? "warning" : "primary",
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
                    align: "center",
                    emphasis: "navy",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: record.missingCarrier ? "warning" : "body",
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "left",
                    emphasis: record.missingTracking ? "warning" : "body",
                    numFmt: EXCEL_NUM_FMT.text,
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
                    numFmt: record.qtyNumFmt,
                },
                {
                    align: "center",
                    emphasis: "muted",
                    numFmt: EXCEL_NUM_FMT.text,
                },
            ]
            styleDataRow(row, PACKING_DETAIL_HEADERS.length, {
                colSpecs,
                isAlt: record.destGroupIndex % 2 === 1,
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
            colCount: PACKING_DETAIL_HEADERS.length,
            lastRow: Math.max(3, 3 + detailRecords.length),
        },
    })

    // 2. 商品汇总（对外只读装箱核对表）
    const summarySheet = workbook.addWorksheet("商品汇总")
    type SummaryRecord = {
        destGroupIndex: number
        isGroupStart: boolean
        pendingAddress: boolean
        hasUnpacked: boolean
        values: (string | number)[]
        displayValues: string[]
        requiredNumFmt: string
        dispatchNumFmt: string
        packedNumFmt: string
        unpackedNumFmt: string
    }
    const summaryRecords: SummaryRecord[] = []
    let unpackedItemCount = 0
    let summaryDestGroupIndex = 0

    for (const destination of context.source.destinations) {
        const dispatchRow = context.packing.dispatch.find(
            (row) => row.destination_key === destination.key,
        )
        const parcels = context.packing.packages.filter(
            (row) => row.destination_key === destination.key,
        )
        const unpackedByDest = unpackedItems(context.packing, destination.key)
        destination.items.forEach((item, itemIndex) => {
            const dispatchQty =
                dispatchRow?.items.find(
                    (entry) => entry.delivery_line_id === item.delivery_line_id,
                )?.quantity ?? "0"
            const packedRaw = packingSum(
                parcels.flatMap((parcel) =>
                    parcel.items
                        .filter(
                            (entry) =>
                                entry.delivery_line_id ===
                                item.delivery_line_id,
                        )
                        .map((entry) => entry.quantity),
                ),
            )
            const unpackedRaw =
                unpackedByDest.find(
                    (entry) => entry.delivery_line_id === item.delivery_line_id,
                )?.quantity ?? "0"
            const hasUnpacked = compareDecimal(unpackedRaw, "0", 6) > 0
            if (hasUnpacked) unpackedItemCount += 1

            const requiredCell = outwardQuantityCell(item.quantity)
            const dispatchCell = outwardQuantityCell(dispatchQty)
            const packedCell = outwardQuantityCell(packedRaw)
            const unpackedCell = outwardQuantityCell(unpackedRaw)
            const pendingAddress = !destination.recipient
            const recipient = destination.recipient || "待补地址"
            const itemName = context.itemName(item.delivery_line_id)
            const sku = context.itemSku?.(item.delivery_line_id) ?? ""
            const unit = context.unit(item.delivery_line_id)

            summaryRecords.push({
                destGroupIndex: summaryDestGroupIndex,
                isGroupStart: itemIndex === 0,
                pendingAddress,
                hasUnpacked,
                values: [
                    recipient,
                    itemName,
                    sku,
                    requiredCell.value,
                    dispatchCell.value,
                    packedCell.value,
                    unpackedCell.value,
                    unit,
                ],
                displayValues: [
                    recipient,
                    itemName,
                    sku,
                    requiredCell.displayText,
                    dispatchCell.displayText,
                    packedCell.displayText,
                    unpackedCell.displayText,
                    unit,
                ],
                requiredNumFmt: requiredCell.numFmt,
                dispatchNumFmt: dispatchCell.numFmt,
                packedNumFmt: packedCell.numFmt,
                unpackedNumFmt: unpackedCell.numFmt,
            })
        })
        if (destination.items.length > 0) {
            summaryDestGroupIndex += 1
        }
    }

    const summaryWidths = PACKING_SUMMARY_HEADERS.map((header, colIndex) => {
        const [minWidth, maxWidth] = PACKING_SUMMARY_WIDTH_BOUNDS[colIndex] ?? [
            14, 32,
        ]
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
        PACKING_SUMMARY_HEADERS.length,
        "装箱商品汇总",
    )
    styleMetaBanner(
        summarySheet,
        2,
        PACKING_SUMMARY_HEADERS.length,
        `收货地址：${context.source.destinations.length} 处 ｜ 汇总条目：${summaryRecords.length} 项 ｜ 待装箱条目：${unpackedItemCount} 项`,
    )
    styleHeaderRow(summarySheet, 3, PACKING_SUMMARY_HEADERS.length, {
        headers: PACKING_SUMMARY_HEADERS,
    })
    applyColumnWidths(summarySheet, summaryWidths)
    summarySheet.getColumn(3).numFmt = EXCEL_NUM_FMT.text

    if (summaryRecords.length === 0) {
        styleNoticeRow(
            summarySheet,
            4,
            PACKING_SUMMARY_HEADERS.length,
            "当前暂无可汇总的发货商品",
        )
    } else {
        summaryRecords.forEach((record, index) => {
            const row = summarySheet.addRow(record.values)
            const colSpecs: DataColumnSpec[] = [
                {
                    align: "left",
                    emphasis: record.pendingAddress ? "warning" : "primary",
                    numFmt: EXCEL_NUM_FMT.text,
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
                    emphasis: "body",
                    numFmt: record.requiredNumFmt,
                },
                {
                    align: "right",
                    emphasis: "primary",
                    numFmt: record.dispatchNumFmt,
                },
                {
                    align: "right",
                    emphasis: "primary",
                    numFmt: record.packedNumFmt,
                },
                {
                    align: "right",
                    emphasis: record.hasUnpacked ? "warning" : "muted",
                    numFmt: record.unpackedNumFmt,
                },
                {
                    align: "center",
                    emphasis: "muted",
                    numFmt: EXCEL_NUM_FMT.text,
                },
            ]
            styleDataRow(row, PACKING_SUMMARY_HEADERS.length, {
                colSpecs,
                isAlt: record.destGroupIndex % 2 === 1,
                useGroupStripe: true,
                isGroupStart: record.isGroupStart,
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
            colCount: PACKING_SUMMARY_HEADERS.length,
            lastRow: Math.max(3, 3 + summaryRecords.length),
        },
    })

    return workbookBlob(workbook)
}

/** 拒绝公式、日期、错误和数值型身份字段，避免物流号或电话精度丢失后静默导入。 */
function cellText(
    cell: Cell,
    headerNames: readonly string[],
    numeric = false,
): string {
    const value = cell.value
    if (value == null) return ""
    if (typeof value === "string") return value.trim()
    if (numeric && typeof value === "number" && Number.isFinite(value)) {
        return String(value)
    }
    throw new Error(
        `第${cell.row}行「${headerNames[Number(cell.col) - 1] ?? "模板信息"}」须使用${numeric ? "数字或文本" : "文本"}，公式请先粘贴为值`,
    )
}

/** 完整校验并收集所有行级与地址级错误，支持 v1/v2 模板与无单号箱号草稿导入。 */
export async function readPackingWorkbook(
    file: File,
    context: PackingImportContext,
): Promise<PackingImportPreview> {
    checkSource(context)
    if (!/\.xlsx$/i.test(file.name)) {
        throw new Error("请选择从当前任务下载的 .xlsx 模板")
    }
    if (file.size > 5 * 1024 * 1024) throw new Error("文件不能超过5 MB")
    const workbook = await createWorkbook()
    try {
        await workbook.xlsx.load(await file.arrayBuffer())
    } catch {
        throw new Error(
            "无法读取 Excel，请确认文件未损坏且未加密，并另存为 .xlsx 后重试",
        )
    }
    const metadata = workbook.getWorksheet(metadataName)
    const versionCell = metadata
        ? cellText(metadata.getCell("A1"), headersV2)
        : ""
    const isV2 = versionCell === templateVersionV2
    const isV1 = versionCell === templateVersionV1
    if (
        !metadata ||
        (!isV1 && !isV2) ||
        cellText(metadata.getCell("B1"), headersV2) !== context.operationId ||
        cellText(metadata.getCell("C1"), headersV2) !==
            context.source.source_version
    ) {
        throw new Error("模板不属于当前任务或收货安排已变化，请重新下载模板")
    }

    const activeHeaders = isV2 ? headersV2 : headersV1
    const sheet = workbook.getWorksheet(sheetName)
    if (
        !sheet ||
        activeHeaders.some(
            (header, index) =>
                cellText(sheet.getRow(1).getCell(index + 1), activeHeaders) !==
                header,
        )
    ) {
        throw new Error("表头与模板不一致，请重新下载模板并保留列顺序")
    }
    if (sheet.columnCount > activeHeaders.length || sheet.rowCount > 20001) {
        throw new Error("表格超出模板范围，请清理多余行列")
    }

    const errors: PackingImportErrorItem[] = []
    const pushError = (
        row: number | undefined,
        location: string,
        message: string,
    ) => {
        if (errors.length < 100) {
            errors.push({ row, location, message })
        }
    }

    const groups = new Map<string, DeliveryPackage>()
    const trackingOwnerDest = new Map<string, string>()
    const addresses = new Set<string>()
    let rows = 0

    sheet.eachRow((row, rowNumber) => {
        if (rowNumber === 1) return
        const cells: string[] = []
        let cellReadError = false
        for (let index = 0; index < activeHeaders.length; index += 1) {
            try {
                cells.push(
                    cellText(
                        row.getCell(index + 1),
                        activeHeaders,
                        index === 4 || index === 5,
                    ),
                )
            } catch (reason) {
                cellReadError = true
                pushError(
                    rowNumber,
                    `第 ${rowNumber} 行`,
                    reason instanceof Error ? reason.message : "单元格格式错误",
                )
                cells.push("")
            }
        }
        if (cellReadError) return
        if (cells.every((cell) => !cell)) return
        rows += 1
        if (rows > MAX_PACKING_ITEM_LINKS) {
            if (rows === MAX_PACKING_ITEM_LINKS + 1) {
                pushError(
                    rowNumber,
                    `第 ${rowNumber} 行`,
                    `每次最多导入 ${MAX_PACKING_ITEM_LINKS} 行包裹商品`,
                )
            }
            return
        }

        const recipient = cells[0]!
        const phone = cells[1]!
        const address = cells[2]!
        const name = cells[3]!
        const required = cells[4]!
        const quantity = cells[5]!
        const boxGroup = isV2 ? cells[6]! : ""
        const carrier = isV2 ? cells[7]! : cells[6]!
        const tracking = isV2 ? cells[8]! : cells[7]!
        const key = isV2 ? cells[9]! : cells[8]!
        const lineId = isV2 ? cells[10]! : cells[9]!

        const destination = context.source.destinations.find(
            (item) => item.key === key,
        )
        if (!destination || destination.pending_address) {
            pushError(
                rowNumber,
                recipient || `第 ${rowNumber} 行`,
                "地址不属于当前任务或尚未补齐，请重新下载模板",
            )
            return
        }
        if (
            recipient !== destination.recipient.trim() ||
            phone !== destination.phone.trim() ||
            address !== destination.address.trim()
        ) {
            pushError(
                rowNumber,
                recipient || `第 ${rowNumber} 行`,
                "收货信息与当前地址不一致，请勿在包裹模板中修改地址",
            )
        }
        if (
            !destination.items.some(
                (item) => item.delivery_line_id === lineId,
            ) ||
            name !== context.itemName(lineId).trim()
        ) {
            pushError(
                rowNumber,
                name || `第 ${rowNumber} 行`,
                "商品不属于该地址或商品资料被修改，请复制模板中的完整商品行",
            )
        }

        const dispatch = context.packing.dispatch
            .find((item) => item.destination_key === key)
            ?.items.find((item) => item.delivery_line_id === lineId)
        let validQty = false
        try {
            if (
                !dispatch ||
                compareDecimal(required, dispatch.quantity, 6) !== 0
            ) {
                pushError(
                    rowNumber,
                    name || `第 ${rowNumber} 行`,
                    "本次发货数量已变化或被修改，请重新下载模板",
                )
            } else if (compareDecimal(quantity, "0", 6) <= 0) {
                pushError(
                    rowNumber,
                    name || `第 ${rowNumber} 行`,
                    "包裹数量必须大于0",
                )
            } else {
                validQty = true
            }
        } catch {
            pushError(
                rowNumber,
                name || `第 ${rowNumber} 行`,
                "请填写有效数量，最多6位小数",
            )
        }

        if (!tracking && !boxGroup) {
            pushError(
                rowNumber,
                name || `第 ${rowNumber} 行`,
                isV2
                    ? "请填写「包裹分组（箱号）」或「物流公司 + 单号」；不覆盖该地址时请删除整行"
                    : "请填写物流公司和物流单号；不覆盖该地址时请删除整行",
            )
        }
        if (tracking && !carrier) {
            pushError(
                rowNumber,
                name || `第 ${rowNumber} 行`,
                "填写物流单号时必须同时填写物流公司",
            )
        }
        if ([...carrier].length > 64 || [...tracking].length > 128) {
            pushError(
                rowNumber,
                name || `第 ${rowNumber} 行`,
                "物流公司最多64字，物流单号最多128字",
            )
        }

        if (!validQty || (!tracking && !boxGroup)) {
            addresses.add(key)
            return
        }

        const trackingKey =
            carrier && tracking ? JSON.stringify([carrier, tracking]) : ""
        if (trackingKey) {
            const existingDest = trackingOwnerDest.get(trackingKey)
            if (existingDest && existingDest !== key) {
                pushError(
                    rowNumber,
                    name || `第 ${rowNumber} 行`,
                    "同一物流包裹不能发往不同地址",
                )
                return
            }
            trackingOwnerDest.set(trackingKey, key)
        }

        const groupKey = trackingKey
            ? `tracking:${key}:${trackingKey}`
            : `box:${key}:${boxGroup}`
        let parcel = groups.get(groupKey)
        if (!parcel) {
            parcel = {
                id: crypto.randomUUID(),
                destination_key: key,
                carrier,
                tracking_no: tracking,
                items: [],
            }
            groups.set(groupKey, parcel)
        } else if (!parcel.carrier && carrier) {
            parcel.carrier = carrier
        }
        if (parcel.items.some((item) => item.delivery_line_id === lineId)) {
            pushError(
                rowNumber,
                name || `第 ${rowNumber} 行`,
                "同一包裹的商品重复，请合并数量或使用不同箱号/单号",
            )
            return
        }
        parcel.items.push({
            delivery_line_id: lineId,
            quantity: compactFixed(quantity),
        })
        addresses.add(key)
    })

    if (!rows) {
        throw new Error("文件没有包裹数据，请按模板填写后重试")
    }

    const imported = [...groups.values()]
    if (errors.length === 0) {
        for (const key of addresses) {
            const destIssues = packingIssues(
                {
                    ...context.packing,
                    dispatch: context.packing.dispatch.filter(
                        (row) => row.destination_key === key,
                    ),
                    packages: imported.filter(
                        (parcel) => parcel.destination_key === key,
                    ),
                },
                context.source,
            ).filter(
                (issue) =>
                    !issue.message.includes("尚未选择物流公司") &&
                    !issue.message.includes("尚未填写物流单号"),
            )
            if (destIssues.length) {
                const destination = context.source.destinations.find(
                    (row) => row.key === key,
                )
                for (const issue of destIssues) {
                    pushError(
                        undefined,
                        destination
                            ? `${destination.recipient}（${destination.address}）`
                            : "地址校验",
                        issue.message,
                    )
                }
            }
        }
    }

    const retained = context.packing.packages.filter(
        (parcel) => !addresses.has(parcel.destination_key),
    )
    const importedTrackingKeys = new Set(
        imported
            .filter((p) => p.carrier.trim() && p.tracking_no.trim())
            .map((p) =>
                JSON.stringify([p.carrier.trim(), p.tracking_no.trim()]),
            ),
    )
    if (
        retained.some((parcel) =>
            importedTrackingKeys.has(
                JSON.stringify([
                    parcel.carrier.trim(),
                    parcel.tracking_no.trim(),
                ]),
            ),
        )
    ) {
        pushError(
            undefined,
            "物流单号冲突",
            "导入物流单号与未覆盖地址的现有包裹重复，请核对物流公司和单号",
        )
    }

    const packages = [...retained, ...imported]
    if (
        context.packing.dispatch.length > MAX_PACKING_ADDRESSES ||
        packages.length > MAX_PACKING_PACKAGES ||
        packages.flatMap((parcel) => parcel.items).length >
            MAX_PACKING_ITEM_LINKS
    ) {
        pushError(
            undefined,
            "数量上限",
            `覆盖后整个任务超过上限（最多 ${MAX_PACKING_ADDRESSES} 地址、${MAX_PACKING_PACKAGES} 包裹、${MAX_PACKING_ITEM_LINKS} 条包裹商品关联）`,
        )
    }

    if (errors.length > 0) {
        throw new PackingImportValidationError(
            `共发现 ${errors.length}${errors.length >= 100 ? "+" : ""} 处问题，本次未覆盖页面数据：`,
            errors,
        )
    }

    const pendingTrackingCount = imported.filter(
        (parcel) => !parcel.carrier.trim() || !parcel.tracking_no.trim(),
    ).length

    return {
        packing: { ...context.packing, packages },
        rows,
        pendingTrackingCount,
        addresses: [...addresses].map((key) => ({
            key,
            before: context.packing.packages.filter(
                (parcel) => parcel.destination_key === key,
            ).length,
            after: imported.filter((parcel) => parcel.destination_key === key)
                .length,
        })),
    }
}
