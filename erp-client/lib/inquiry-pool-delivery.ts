import type { Workbook } from "exceljs"
import type { InquiryCustomerWorkbookProduct } from "@/lib/inquiry-workbook"
import {
    addDeliveryChecks,
    colorDeliveryChecks,
    INQUIRY_DELIVERY_CHECK_HEADERS,
    INQUIRY_DELIVERY_HELPER_HEADERS,
} from "@/lib/inquiry-delivery-checks"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    applyColumnWidths,
    applySheetChrome,
    styleDataRow,
    styleHeaderRow,
    type DataColumnSpec,
} from "@/lib/xlsx-style"

export const INQUIRY_POOL_TABLE = "InquirySelection"
export const INQUIRY_POOL_LINK_HEADER = "配送关联"
export const INQUIRY_POOL_DELIVERY_HEADERS = [
    "商品名称",
    "SKU 编号",
    "SPU 编号",
    "收件人",
    "联系电话",
    "省",
    "市",
    "区县",
    "详细地址",
    "配送数量",
    "要求交付日期",
    "交付条件",
] as const

const POOL_DELIVERY_WIDTHS = [
    30, 22, 22, 16, 20, 14, 14, 14, 38, 15, 18, 28, 14, 14, 14, 22, 16, 24,
] as const

const POOL_DELIVERY_VISIBLE_COLS = 16

/** 固定关联键随选品表行一起排序；配送地址不会因增减选品重新分配。 */
export function inquiryPoolDeliveryFormula(key: string, field: string): string {
    const escaped = key.replaceAll('"', '""')
    const lookup = (column: string) =>
        `INDEX(${INQUIRY_POOL_TABLE}[${column}],MATCH("${escaped}",${INQUIRY_POOL_TABLE}[${INQUIRY_POOL_LINK_HEADER}],0))`
    return `IF(${lookup("需求数量")}="","",${lookup(field)})`
}

export function appendPoolDeliverySheet(
    workbook: Workbook,
    products: readonly InquiryCustomerWorkbookProduct[],
) {
    const sheet = workbook.addWorksheet("配送需求")
    const headers = [
        ...INQUIRY_POOL_DELIVERY_HEADERS,
        ...INQUIRY_DELIVERY_CHECK_HEADERS,
        ...INQUIRY_DELIVERY_HELPER_HEADERS,
    ]

    applyColumnWidths(sheet, POOL_DELIVERY_WIDTHS)
    for (let col = 1; col <= headers.length; col += 1) {
        sheet.getColumn(col).numFmt =
            col <= 12 ? EXCEL_NUM_FMT.text : EXCEL_NUM_FMT.general
    }

    // 严守解析器契约：表头固定在第 1 行，18 列名称与序位完全一致，17/18 列为隐藏核对辅助列。
    styleHeaderRow(sheet, 1, headers.length, {
        headers,
        editableCols: [4, 5, 6, 7, 8, 9, 10, 11, 12],
        height: 30,
        fontSize: 10.5,
    })
    sheet.getColumn(17).hidden = true
    sheet.getColumn(18).hidden = true

    const eligibleProducts = products.filter(
        (product) => product.inquiry_supported !== false,
    )
    const lastIdx = eligibleProducts.length - 1

    for (const [index, product] of eligibleProducts.entries()) {
        if (!product.delivery_key)
            throw new Error(
                "部分商品的收货地址信息不完整，请刷新页面核对后重新导出",
            )

        const row = sheet.addRow(Array<string>(18).fill(""))
        for (const [column, field] of [
            [1, "商品名称"],
            [2, "SKU 编号"],
            [3, "SPU 编号"],
            [10, "需求数量"],
        ] as const) {
            row.getCell(column).value = {
                formula: inquiryPoolDeliveryFormula(
                    product.delivery_key,
                    field,
                ),
                result: "",
            }
        }

        // 先写入 13..18 列核对公式，再对可见 1..16 列套用统一视觉样式并保留其公式与 General 格式。
        addDeliveryChecks(sheet, row.number)

        const isAlt = index % 2 === 1
        const readonlyBg = isAlt
            ? EXCEL_PALETTE.groupAltBg
            : EXCEL_PALETTE.bannerMetaBg

        const colSpecs: readonly DataColumnSpec[] = [
            {
                align: "left",
                emphasis: "primary",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.text,
            },
            {
                align: "left",
                emphasis: "body",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.text,
            },
            {
                align: "left",
                emphasis: "muted",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.text,
            },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            // 配送数量允许手动拆分，使用可编辑黄底与右对齐区分于只读商品资料。
            {
                align: "right",
                emphasis: "primary",
                editable: true,
                numFmt: EXCEL_NUM_FMT.text,
            },
            { align: "center", editable: true, numFmt: EXCEL_NUM_FMT.text },
            { align: "left", editable: true, numFmt: EXCEL_NUM_FMT.text },
            {
                align: "right",
                emphasis: "body",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.general,
            },
            {
                align: "right",
                emphasis: "body",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.general,
            },
            {
                align: "right",
                emphasis: "body",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.general,
            },
            {
                align: "center",
                emphasis: "primary",
                bgColor: readonlyBg,
                numFmt: EXCEL_NUM_FMT.general,
            },
        ]

        styleDataRow(row, POOL_DELIVERY_VISIBLE_COLS, {
            colSpecs,
            isAlt,
            isGroupStart: index > 0,
            isLastRow: index === lastIdx,
            zoneBoundaryBeforeCol: 4,
            height: 30,
        })

        row.getCell(10).dataValidation = {
            type: "custom",
            allowBlank: true,
            formulae: [`AND(ISNUMBER(1*J${row.number}),1*J${row.number}>0)`],
            showInputMessage: true,
            promptTitle: "填写本地址配送数量",
            prompt: "一个地址填一行。多地址时复制该商品整行到表末，并将原行及新增行的数量分别改为实际分配值。红色超量、黄色不足、绿色数量一致。",
            showErrorMessage: true,
            errorTitle: "请填写有效数量",
            error: "配送数量须大于零；不使用的配送行请清空。",
            errorStyle: "stop",
        }
        row.getCell(4).dataValidation = {
            type: "custom",
            formulae: ["TRUE"],
            allowBlank: true,
            showInputMessage: true,
            promptTitle: "一个收件地址填写一行",
            prompt: "每个商品默认一行。需要多个地址时，复制该商品整行到表末，分别填写收件信息和配送数量。",
        }
    }

    applySheetChrome(sheet, {
        ySplit: 1,
        xSplit: 3,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.deliveryTab,
        orientation: "landscape",
        printTitlesRow: "1:1",
        autoFilter: {
            headerRow: 1,
            colCount: POOL_DELIVERY_VISIBLE_COLS,
            lastRow: Math.max(1, sheet.rowCount),
        },
    })

    colorDeliveryChecks(sheet)
    workbook.calcProperties.fullCalcOnLoad = true
}
