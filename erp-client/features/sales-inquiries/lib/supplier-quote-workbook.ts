import ExcelJS from "exceljs"
import JSZip from "jszip"
import { compactFixed } from "@/lib/fixed-decimal"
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
    styleSectionRow,
    styleTitleBanner,
    type DataColumnSpec,
    type ExcelCellInput,
} from "@/lib/xlsx-style"
import { inquiryDate, inquiryDateInput } from "./format"
import {
    supplierQuoteFileNames,
    type SupplierQuoteGroup,
    type SupplierQuoteSource,
} from "./supplier-quote-export"
import type { SupplierQuoteImage } from "./supplier-quote-images"

export const SUPPLIER_QUOTE_VERSION = "supplier-inquiry-quote-v4"
export const SUPPLIER_QUOTE_HEADERS = [
    "主图",
    "商品名称",
    "规格",
    "SKU 编号",
    "供应商货号",
    "单位",
    "需求数量",
    "要求交付日",
    "交付要求",
    "配送要求",
    "含税单价（元）",
    "税率（%）",
    "可供数量",
    "运费（元）",
    "报价备注",
]
const DELIVERY_HEADERS = [
    "询价项次",
    "SKU 编号",
    "商品名称",
    "规格",
    "配送地区",
    "地址数量",
    "配送数量",
    "单位",
    "要求交付日",
    "交付要求",
] as const

const ARCHIVE_MAX_BYTES = 50 * 1024 * 1024
const DECIMAL_RE = /^-?(?:0|[1-9]\d*)(?:\.\d+)?$/
const QUOTE_VISIBLE_COLS = SUPPLIER_QUOTE_HEADERS.length
const QUOTE_IDENTITY_COL = QUOTE_VISIBLE_COLS + 1
const IMAGE_COL_WIDTH = 15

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

function quoteDeliverySummary(
    index: number,
    regions: readonly { addresses: number }[],
): string {
    const addresses = regions.reduce((sum, region) => sum + region.addresses, 0)
    if (!addresses) return "按交付要求"
    return `第 ${index + 1} 项（${regions.length} 地区 / ${addresses} 地址）\n详见「配送需求」`
}

function quoteMetaGuide(
    source: SupplierQuoteSource,
    itemCount: number,
): string {
    const metaLine = [
        `询价单号：${source.inquiryNo}`,
        `需求版本：V${source.requirementVersion}`,
        `报价截止：${inquiryDate(source.deadlineAt)}`,
        `共 ${itemCount} 项商品`,
    ].join("    |    ")
    const guideLine =
        "填写说明：请填写右侧黄色区域；价格按本行单位报价，税率填百分数（如 13）；已含运费填 0；不能供货时可供数量填 0 并在报价备注说明原因；整行排序须包含隐藏列。"
    return `${metaLine}\n${guideLine}`
}

function computeQuoteWidths(
    group: SupplierQuoteGroup,
    summaries: readonly string[],
): number[] {
    return [
        IMAGE_COL_WIDTH,
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[1]!,
            group.lines.map((line) => line.name),
            24,
            36,
        ),
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[2]!,
            group.lines.map((line) => line.specification),
            12,
            24,
        ),
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[3]!,
            group.lines.map((line) => line.skuCode),
            18,
            28,
        ),
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[4]!,
            group.lines.map((line) =>
                line.supplierCodes.filter(Boolean).join("、"),
            ),
            14,
            24,
        ),
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[5]!,
            group.lines.map((line) => line.unit),
            9,
            13,
        ),
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[6]!,
            group.lines.map((line) => line.quantity),
            12,
            17,
        ),
        15,
        adaptiveColumnWidth(
            SUPPLIER_QUOTE_HEADERS[8]!,
            group.lines.map((line) => line.deliveryTerms),
            14,
            30,
        ),
        adaptiveColumnWidth(SUPPLIER_QUOTE_HEADERS[9]!, summaries, 22, 28),
        17,
        13,
        14,
        15,
        28,
        16,
    ]
}

function configureQuoteSheet(
    sheet: ExcelJS.Worksheet,
    source: SupplierQuoteSource,
    group: SupplierQuoteGroup,
    widths: readonly number[],
) {
    applyColumnWidths(sheet, widths)
    for (let col = 1; col <= QUOTE_IDENTITY_COL; col += 1) {
        sheet.getColumn(col).numFmt = EXCEL_NUM_FMT.text
    }
    sheet.getColumn(11).numFmt = EXCEL_NUM_FMT.unitPrice
    sheet.getColumn(12).numFmt = EXCEL_NUM_FMT.general
    sheet.getColumn(13).numFmt = EXCEL_NUM_FMT.general
    sheet.getColumn(14).numFmt = EXCEL_NUM_FMT.currency

    const visibleWidth = widths
        .slice(0, QUOTE_VISIBLE_COLS)
        .reduce((sum, w) => sum + w, 0)
    const metaText = quoteMetaGuide(source, group.lines.length)
    const metaHeight = estimateRowHeight([metaText], [visibleWidth], {
        minHeight: 40,
        maxHeight: 90,
        lineHeight: 17,
        paddingY: 8,
    })

    styleTitleBanner(
        sheet,
        1,
        QUOTE_VISIBLE_COLS,
        `${group.supplierName}报价表`,
        {
            height: 36,
            fontSize: 16,
        },
    )
    styleMetaBanner(sheet, 2, QUOTE_VISIBLE_COLS, metaText, {
        height: metaHeight,
    })
    styleSectionRow(
        sheet,
        3,
        [
            { startCol: 1, endCol: 2, label: "商品信息", tone: "navy" },
            {
                startCol: 3,
                endCol: 10,
                label: "采购需求（原需求信息，请勿修改）",
                tone: "navy",
            },
            {
                startCol: 11,
                endCol: 15,
                label: "供应商报价填写区（请填写以下 5 列）",
                tone: "amber",
            },
        ],
        { height: 24, fontSize: 9.5 },
    )
    styleHeaderRow(sheet, 4, QUOTE_VISIBLE_COLS, {
        headers: SUPPLIER_QUOTE_HEADERS,
        editableCols: [11, 12, 13, 14, 15],
        height: 30,
        fontSize: 10.5,
    })
    const identityHeader = sheet.getCell(4, QUOTE_IDENTITY_COL)
    identityHeader.value = "回导标识（请勿修改）"
    identityHeader.numFmt = EXCEL_NUM_FMT.text
    sheet.getColumn(QUOTE_IDENTITY_COL).hidden = true

    applySheetChrome(sheet, {
        ySplit: 4,
        xSplit: 2,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        printTitlesRow: "3:4",
        defaultRowHeight: 24,
        autoFilter: {
            headerRow: 4,
            colCount: QUOTE_IDENTITY_COL,
            lastRow: Math.max(4, 4 + group.lines.length),
        },
    })
}

export async function buildSupplierQuoteWorkbook(
    source: SupplierQuoteSource,
    group: SupplierQuoteGroup,
    images: ReadonlyMap<string, SupplierQuoteImage>,
): Promise<Uint8Array> {
    const workbook = new ExcelJS.Workbook()
    workbook.creator = "采购询价"
    workbook.subject = SUPPLIER_QUOTE_VERSION
    workbook.calcProperties.fullCalcOnLoad = false

    const summaries = group.lines.map((line, index) =>
        quoteDeliverySummary(index, line.regions),
    )
    const widths = computeQuoteWidths(group, summaries)
    const visibleWidths = widths.slice(0, QUOTE_VISIBLE_COLS)

    const sheet = workbook.addWorksheet("报价表")
    configureQuoteSheet(sheet, source, group, widths)

    const imageIds = new Map<string, number>()
    const lastIdx = group.lines.length - 1
    for (const [index, line] of group.lines.entries()) {
        if (line.issue) throw new Error(`${line.name}：${line.issue}`)
        const image = line.imageAssetId
            ? images.get(line.imageAssetId)
            : undefined
        if (line.imageAssetId && !image)
            throw new Error(`${line.name}的图片未能完整读取，请重试`)

        const supplierCodes = line.supplierCodes.filter(Boolean).join("、")
        const dueDate = inquiryDateInput(line.dueAt) || "未设置"
        const deliverySummary = summaries[index]!
        const quantityNum = toExactExcelNumber(line.quantity)
        const quantityValue: ExcelCellInput =
            quantityNum !== null ? quantityNum : line.quantity
        const quantityFmt =
            quantityNum !== null
                ? quantityNumFmt(line.quantity)
                : EXCEL_NUM_FMT.text

        const rowValues: ExcelCellInput[] = [
            image ? "" : "暂无图片",
            line.name,
            line.specification,
            line.skuCode,
            supplierCodes,
            line.unit,
            quantityValue,
            dueDate,
            line.deliveryTerms,
            deliverySummary,
            null,
            null,
            null,
            null,
            null,
            JSON.stringify({ lineId: line.lineId, skuId: line.skuId }),
        ]
        const row = sheet.addRow(rowValues)
        row.getCell(QUOTE_IDENTITY_COL).numFmt = EXCEL_NUM_FMT.text

        const height = estimateRowHeight(
            [
                "",
                line.name,
                line.specification,
                line.skuCode,
                supplierCodes,
                line.unit,
                line.quantity,
                dueDate,
                line.deliveryTerms,
                deliverySummary,
            ],
            visibleWidths,
            { minHeight: 68, maxHeight: 400, lineHeight: 16, paddingY: 14 },
        )

        const colSpecs: readonly DataColumnSpec[] = [
            { align: "center", emphasis: "muted", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "primary", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
            { align: "center", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
            { align: "right", emphasis: "primary", numFmt: quantityFmt },
            { align: "center", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
            { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
            {
                align: "left",
                emphasis: "accent",
                numFmt: EXCEL_NUM_FMT.text,
            },
            {
                align: "right",
                editable: true,
                numFmt: EXCEL_NUM_FMT.unitPrice,
            },
            {
                align: "right",
                editable: true,
                numFmt: EXCEL_NUM_FMT.general,
            },
            {
                align: "right",
                editable: true,
                numFmt: EXCEL_NUM_FMT.general,
            },
            {
                align: "right",
                editable: true,
                numFmt: EXCEL_NUM_FMT.currency,
            },
            {
                align: "left",
                editable: true,
                numFmt: EXCEL_NUM_FMT.text,
            },
        ]

        styleDataRow(row, QUOTE_VISIBLE_COLS, {
            colSpecs,
            isAlt: index % 2 === 1,
            isLastRow: index === lastIdx,
            zoneBoundaryBeforeCol: 11,
            height,
        })

        if (image && line.imageAssetId) {
            let imageId = imageIds.get(line.imageAssetId)
            if (imageId === undefined) {
                imageId = workbook.addImage({
                    base64: image.base64,
                    extension: "jpeg",
                })
                imageIds.set(line.imageAssetId, imageId)
            }
            const colPx = Math.round(IMAGE_COL_WIDTH * 7 + 5)
            const rowPx = Math.round((height * 96) / 72)
            const colOffset = Math.max(
                0.06,
                Math.min(0.45, (colPx - image.width) / (2 * colPx)),
            )
            const rowOffset = Math.max(
                0.06,
                Math.min(0.45, (rowPx - image.height) / (2 * rowPx)),
            )
            sheet.addImage(imageId, {
                tl: { col: colOffset, row: row.number - 1 + rowOffset },
                ext: { width: image.width, height: image.height },
                editAs: "oneCell",
            })
        }
    }

    const identity = workbook.addWorksheet("回导信息", { state: "veryHidden" })
    identity.getCell("A1").value = SUPPLIER_QUOTE_VERSION
    identity.getCell("A2").value = source.inquiryId
    identity.getCell("A3").value = source.requirementVersion
    identity.getCell("A4").value = source.feedbackRound
    identity.getCell("A5").value = group.supplierId
    identity.getCell("A6").value = group.supplierName

    appendDeliverySheet(workbook, source, group)
    return new Uint8Array(await workbook.xlsx.writeBuffer())
}

interface DeliveryEntry {
    itemIndex: number
    itemNo: number
    skuCode: string
    productName: string
    specification: string
    regionName: string
    addresses: number
    quantityRaw: string
    unit: string
    dueDate: string
    deliveryTerms: string
}

function appendDeliverySheet(
    workbook: ExcelJS.Workbook,
    source: SupplierQuoteSource,
    group: SupplierQuoteGroup,
) {
    const entries: DeliveryEntry[] = []
    let itemsWithRegions = 0
    let totalAddresses = 0

    for (const [index, line] of group.lines.entries()) {
        if (!line.regions.length) continue
        itemsWithRegions += 1
        const dueDate = inquiryDateInput(line.dueAt) || "未设置"
        for (const region of line.regions) {
            totalAddresses += region.addresses
            entries.push({
                itemIndex: index,
                itemNo: index + 1,
                skuCode: line.skuCode,
                productName: line.name,
                specification: line.specification,
                regionName: region.name,
                addresses: region.addresses,
                quantityRaw: region.quantity,
                unit: line.unit,
                dueDate,
                deliveryTerms: line.deliveryTerms,
            })
        }
    }

    if (!entries.length) return

    const widths = [
        11,
        adaptiveColumnWidth(
            DELIVERY_HEADERS[1],
            entries.map((entry) => entry.skuCode),
            18,
            28,
        ),
        adaptiveColumnWidth(
            DELIVERY_HEADERS[2],
            entries.map((entry) => entry.productName),
            24,
            36,
        ),
        adaptiveColumnWidth(
            DELIVERY_HEADERS[3],
            entries.map((entry) => entry.specification),
            12,
            24,
        ),
        adaptiveColumnWidth(
            DELIVERY_HEADERS[4],
            entries.map((entry) => entry.regionName),
            20,
            34,
        ),
        12,
        adaptiveColumnWidth(
            DELIVERY_HEADERS[6],
            entries.map((entry) => entry.quantityRaw),
            13,
            18,
        ),
        adaptiveColumnWidth(
            DELIVERY_HEADERS[7],
            entries.map((entry) => entry.unit),
            9,
            12,
        ),
        15,
        adaptiveColumnWidth(
            DELIVERY_HEADERS[9],
            entries.map((entry) => entry.deliveryTerms),
            14,
            34,
        ),
    ]

    const sheet = workbook.addWorksheet("配送需求")
    applyColumnWidths(sheet, widths)
    const totalWidth = widths.reduce((sum, w) => sum + w, 0)
    const metaText = [
        [
            `询价单号：${source.inquiryNo}`,
            `需求版本：V${source.requirementVersion}`,
            `涉及 ${itemsWithRegions} 项商品 / ${entries.length} 条区域分布 / 共 ${totalAddresses} 个收货地址`,
        ].join("    |    "),
        "查看说明：「询价项次」与「报价表」配送要求列一一对应，配送数量按原需求汇总展示，运费口径请结合「报价表」填写。",
    ].join("\n")
    const metaHeight = estimateRowHeight([metaText], [totalWidth], {
        minHeight: 38,
        maxHeight: 90,
        lineHeight: 17,
        paddingY: 8,
    })

    styleTitleBanner(
        sheet,
        1,
        DELIVERY_HEADERS.length,
        `${group.supplierName} · 配送需求明细`,
        { height: 36, fontSize: 16 },
    )
    styleMetaBanner(sheet, 2, DELIVERY_HEADERS.length, metaText, {
        height: metaHeight,
    })
    styleHeaderRow(sheet, 3, DELIVERY_HEADERS.length, {
        headers: DELIVERY_HEADERS,
        height: 30,
        fontSize: 10.5,
    })

    const lastIdx = entries.length - 1
    for (const [idx, entry] of entries.entries()) {
        const quantityNum = toExactExcelNumber(entry.quantityRaw)
        const quantityValue: ExcelCellInput =
            quantityNum !== null ? quantityNum : entry.quantityRaw
        const quantityFmt =
            quantityNum !== null
                ? quantityNumFmt(entry.quantityRaw)
                : EXCEL_NUM_FMT.text

        const row = sheet.addRow([
            entry.itemNo,
            entry.skuCode,
            entry.productName,
            entry.specification,
            entry.regionName,
            entry.addresses,
            quantityValue,
            entry.unit,
            entry.dueDate,
            entry.deliveryTerms,
        ])

        const height = estimateRowHeight(
            [
                String(entry.itemNo),
                entry.skuCode,
                entry.productName,
                entry.specification,
                entry.regionName,
                String(entry.addresses),
                entry.quantityRaw,
                entry.unit,
                entry.dueDate,
                entry.deliveryTerms,
            ],
            widths,
            { minHeight: 28, maxHeight: 240, lineHeight: 16, paddingY: 10 },
        )

        styleDataRow(row, DELIVERY_HEADERS.length, {
            colSpecs: [
                { align: "center", emphasis: "navy", numFmt: "0" },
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
                    align: "left",
                    emphasis: "primary",
                    bold: false,
                    fontSize: 10,
                    numFmt: EXCEL_NUM_FMT.text,
                },
                {
                    align: "right",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.integer,
                },
                { align: "right", emphasis: "primary", numFmt: quantityFmt },
                {
                    align: "center",
                    emphasis: "body",
                    numFmt: EXCEL_NUM_FMT.text,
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
            ],
            isAlt: entry.itemIndex % 2 === 1,
            useGroupStripe: true,
            isGroupStart:
                idx > 0 && entries[idx - 1]!.itemIndex !== entry.itemIndex,
            isLastRow: idx === lastIdx,
            height,
        })
    }

    applySheetChrome(sheet, {
        ySplit: 3,
        xSplit: 3,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.deliveryTab,
        orientation: "landscape",
        printTitlesRow: "3:3",
        autoFilter: {
            headerRow: 3,
            colCount: DELIVERY_HEADERS.length,
            lastRow: 3 + entries.length,
        },
    })
}

/** 全部工作簿成功后才生成唯一 ZIP，避免下载部分成功的供应商文件包。 */
export async function buildSupplierQuoteArchive(
    source: SupplierQuoteSource,
    groups: readonly SupplierQuoteGroup[],
    images: ReadonlyMap<string, SupplierQuoteImage>,
): Promise<Blob> {
    if (!groups.length) throw new Error("请选择至少一家有询价商品的供应商")
    if (groups.length > 200)
        throw new Error("一次最多生成 200 家供应商的报价表，请减少所选供应商")
    const zip = new JSZip()
    const names = supplierQuoteFileNames(groups)
    let bytes = 0
    for (const [index, group] of groups.entries()) {
        const workbook = await buildSupplierQuoteWorkbook(source, group, images)
        bytes += workbook.byteLength
        if (bytes > ARCHIVE_MAX_BYTES)
            throw new Error("报价表文件包超过 50 MiB，请减少所选商品或供应商")
        zip.file(names[index]!, workbook)
    }
    const archive = await zip.generateAsync({
        type: "blob",
        mimeType: "application/zip",
    })
    if (archive.size > ARCHIVE_MAX_BYTES)
        throw new Error("报价表文件包超过 50 MiB，请减少所选商品或供应商")
    return archive
}
