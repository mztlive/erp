import type { Cell, Workbook } from "exceljs"
import type {
    CustomerImportResultRow,
    CustomerImportRow,
} from "@/features/customers/api/import"
import {
    createWorkbook,
    downloadWorkbook,
    loadWorkbookFromFile,
} from "@/lib/xlsx"
import {
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    adaptiveColumnWidth,
    applyColumnWidths,
    applySheetChrome,
    estimateRowHeight,
    styleDataRow,
    styleGuideSheet,
    styleHeaderRow,
    type CellEmphasis,
    type DataColumnSpec,
} from "@/lib/xlsx-style"

const SHEET_NAME = "客户"
const MAX_ROWS = 1000
export const CUSTOMER_IMPORT_MAX_BYTES = 5 * 1024 * 1024

type ColumnKey = keyof Omit<CustomerImportRow, "row_number" | "error">
type CustomerColumn = {
    key: ColumnKey
    label: string
    aliases?: string[]
    width: number
}
type OptionalFields = { contacts: boolean; addresses: boolean }

const baseColumns: CustomerColumn[] = [
    { key: "legal_name", label: "客户名称", aliases: ["法定名称"], width: 34 },
    { key: "short_name", label: "客户简称", aliases: ["简称"], width: 22 },
    {
        key: "unified_credit_code",
        label: "统一社会信用代码",
        aliases: ["信用代码"],
        width: 26,
    },
]

const contactColumns: CustomerColumn[] = [
    {
        key: "contact_name",
        label: "联系人姓名",
        aliases: ["联系人"],
        width: 18,
    },
    {
        key: "contact_mobile",
        label: "手机号",
        aliases: ["联系人手机", "联系人手机号"],
        width: 18,
    },
    { key: "contact_title", label: "职务", aliases: ["联系人职务"], width: 18 },
    { key: "contact_telephone", label: "固话", width: 20 },
    { key: "contact_email", label: "邮箱", aliases: ["电子邮箱"], width: 30 },
]

const addressColumns: CustomerColumn[] = [
    { key: "address_type", label: "地址类型", width: 18 },
    {
        key: "address_contact_name",
        label: "地址联系人",
        aliases: ["收货人"],
        width: 18,
    },
    {
        key: "address",
        label: "详细地址",
        aliases: ["地址", "收货地址"],
        width: 48,
    },
]

const columns = [...baseColumns, ...contactColumns, ...addressColumns]

function textCell(cell: Cell, field?: ColumnKey): string | null {
    if (cell.isMerged) return null
    const value = cell.value
    if (value == null) return ""
    if (typeof value === "string") return value.trim()
    if (typeof value === "object" && "richText" in value)
        return cell.text.trim()
    if (
        (field === "contact_mobile" || field === "contact_telephone") &&
        typeof value === "number" &&
        Number.isSafeInteger(value) &&
        value >= 0
    )
        return String(value)
    if (
        field === "contact_email" &&
        typeof value === "object" &&
        "hyperlink" in value &&
        value.hyperlink.toLowerCase().startsWith("mailto:")
    )
        return value.text.trim()
    return null
}

export async function readCustomerImportWorkbook(
    file: File,
    allowed: OptionalFields,
) {
    if (!file.name.toLowerCase().endsWith(".xlsx"))
        throw new Error("请选择 .xlsx 格式的 Excel 文件")
    if (file.size > CUSTOMER_IMPORT_MAX_BYTES)
        throw new Error("文件不能超过 5 MB")

    const workbook = await loadWorkbookFromFile(file).catch(() => {
        throw new Error("无法读取 Excel，请另存为 .xlsx 后重新选择")
    })
    const sheet = workbook.getWorksheet(SHEET_NAME) ?? workbook.worksheets[0]
    if (!sheet) throw new Error("Excel 没有工作表")
    if (sheet.rowCount > 10_001)
        throw new Error("工作表超过 10000 行，请删除多余空白行后重试")

    const positions = new Map<ColumnKey, number>()
    sheet.getRow(1).eachCell((cell, columnNumber) => {
        const header = textCell(cell)
        if (!header) return
        const definition = columns.find(
            (column) =>
                column.label === header || column.aliases?.includes(header),
        )
        if (!definition) return
        if (positions.has(definition.key))
            throw new Error(`「${definition.label}」列重复，请保留一列`)
        positions.set(definition.key, columnNumber)
    })
    if (!positions.has("legal_name"))
        throw new Error("第一行需要包含「客户名称」，可下载模板填写")

    const rows: CustomerImportRow[] = []
    sheet.eachRow((row, rowNumber) => {
        if (rowNumber === 1) return
        const errors: string[] = []
        const values: Partial<Record<ColumnKey, string>> = {}
        const invalidFields = new Set<ColumnKey>()
        for (const { key, label } of columns) {
            const column = positions.get(key)
            if (column === undefined) continue
            const text = textCell(row.getCell(column), key)
            if (text === null) {
                invalidFields.add(key)
                errors.push(`「${label}」请填写文本`)
            } else if (text) {
                values[key] = text
            }
        }
        const {
            legal_name: legalName = "",
            short_name: shortName = "",
            unified_credit_code: creditCode,
        } = values
        if (!Object.keys(values).length && !errors.length) return
        if (!legalName && !invalidFields.has("legal_name"))
            errors.push("客户名称不能为空")
        if ([...legalName].length > 200)
            errors.push("客户名称不能超过 200 个字符")
        if ([...shortName].length > 100)
            errors.push("客户简称不能超过 100 个字符")
        if (creditCode && !/^[a-z0-9]{18}$/i.test(creditCode))
            errors.push("统一社会信用代码必须是 18 位字母或数字")

        if (contactColumns.some(({ key }) => values[key])) {
            if (!allowed.contacts) {
                errors.push("缺少新增联系人权限")
            } else {
                if (!values.contact_name && !invalidFields.has("contact_name"))
                    errors.push("请填写联系人姓名")
                if (
                    !values.contact_mobile &&
                    !invalidFields.has("contact_mobile")
                )
                    errors.push("请填写联系人手机号")
            }
        }
        if (addressColumns.some(({ key }) => values[key])) {
            if (!allowed.addresses) {
                errors.push("缺少新增地址权限")
            } else if (!values.address && !invalidFields.has("address")) {
                errors.push("请填写详细地址")
            }
        }

        rows.push({
            ...values,
            row_number: rowNumber,
            legal_name: legalName,
            error: errors.join("；") || undefined,
        })
        if (rows.length > MAX_ROWS)
            throw new Error("每个文件最多导入 1000 行客户资料")
    })
    if (!rows.length) throw new Error("请在表头下填写至少一行客户资料")
    return rows
}

function resultStatusEmphasis(label: string): CellEmphasis {
    if (label === "未成功" || label === "执行失败") return "danger"
    if (label === "已写入") return "success"
    return "warning"
}

function customerSheet(
    workbook: Workbook,
    fields: CustomerColumn[],
    includeResults = false,
) {
    const sheet = workbook.addWorksheet(SHEET_NAME)
    sheet.addRow([
        ...fields.map(({ label }) => label),
        ...(includeResults ? ["原 Excel 行号", "处理结果", "处理说明"] : []),
    ])
    fields.forEach(({ width }, index) => {
        const column = sheet.getColumn(index + 1)
        column.width = width
        column.numFmt = EXCEL_NUM_FMT.text
    })
    if (includeResults) {
        sheet.getColumn(fields.length + 1).width = 16
        sheet.getColumn(fields.length + 2).width = 14
        sheet.getColumn(fields.length + 3).width = 64
    }
    return sheet
}

export async function downloadCustomerImportTemplate(allowed: OptionalFields) {
    const workbook = await createWorkbook()
    const fields = [
        ...baseColumns,
        ...(allowed.contacts ? contactColumns : []),
        ...(allowed.addresses ? addressColumns : []),
    ]
    const sheet = customerSheet(workbook, fields)
    const widths = fields.map(({ label, width }) =>
        adaptiveColumnWidth(label, [], width, Math.max(width, 48)),
    )
    applyColumnWidths(sheet, widths)
    styleHeaderRow(sheet, 1, fields.length, {
        editableCols: [1],
        height: 32,
    })
    applySheetChrome(sheet, {
        ySplit: 1,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        fitToWidth: 1,
        fitToHeight: 0,
        printTitlesRow: "1:1",
        autoFilter: { headerRow: 1, colCount: fields.length },
    })

    const guide = workbook.addWorksheet("填写说明")
    const entries: (readonly [string, string])[] = [
        ["填写范围", "在「客户」工作表填写，每行一个客户，最多 1000 行。"],
        [
            "客户基础信息",
            "客户名称填写企业法定全称。客户简称、统一社会信用代码可留空。",
        ],
        [
            "信用代码与格式",
            "统一社会信用代码按文本填写，须为 18 位字母或数字。请先将公式转换为文本。",
        ],
        ...(allowed.contacts
            ? ([
                  [
                      "联系人规则",
                      "联系人可整组留空。登记联系人时，请填写姓名和手机号。",
                  ],
                  [
                      "联系方式格式",
                      "职务、固话、邮箱可留空。手机号和固话建议按文本填写。",
                  ],
              ] as const)
            : []),
        ...(allowed.addresses
            ? ([
                  [
                      "地址规则",
                      "地址可整组留空。登记地址时，请填写详细地址。地址联系人可留空。",
                  ],
                  [
                      "地址类型取值",
                      "地址类型填写履约地址、注册地址或经营地址。留空按履约地址登记。",
                  ],
              ] as const)
            : []),
        ["默认属性", "新客户默认启用，负责销售为提交人，客户编号自动生成。"],
        [
            "重复客户处理",
            "遇到已有客户或已有企业主体，请核对后在客户中心处理。",
        ],
        [
            "结果查询",
            "提交后在「后台任务」查看结果，可按原 Excel 行号定位并下载对应行。",
        ],
    ]
    styleGuideSheet(guide, {
        title: "客户批量导入填写说明",
        subtitle:
            "琥珀色表头为必填列，深海蓝表头为选填列；请在「客户」工作表第 2 行起填写并保留第 1 行表头。",
        entries,
        labelWidth: 20,
        contentWidth: 88,
    })
    await downloadWorkbook(workbook, "客户导入模板.xlsx")
}

export async function downloadCustomerImportResults(
    rows: CustomerImportResultRow[],
    label: string,
    jobNo: string,
) {
    const workbook = await createWorkbook()
    const sheet = customerSheet(workbook, columns, true)
    const statusEmphasis = resultStatusEmphasis(label)
    const isFailed = statusEmphasis === "danger"
    const headers = [
        ...columns.map(({ label: columnLabel }) => columnLabel),
        "原 Excel 行号",
        "处理结果",
        "处理说明",
    ]
    const totalCols = headers.length
    const rowValues: (string | number)[][] = []

    for (const row of rows) {
        const values: (string | number)[] = [
            ...columns.map(({ key }) => row[key] ?? ""),
            row.row_number,
            label,
            row.message,
        ]
        rowValues.push(values)
        sheet.addRow(values)
    }

    const widths = headers.map((header, colIndex) => {
        const values = rowValues.map((valuesRow) => valuesRow[colIndex])
        if (colIndex < columns.length) {
            const baseWidth = columns[colIndex].width
            const maxWidth =
                columns[colIndex].key === "address"
                    ? 56
                    : Math.max(baseWidth + 8, 36)
            return adaptiveColumnWidth(
                header,
                values,
                Math.min(baseWidth, 16),
                maxWidth,
            )
        }
        if (colIndex === columns.length) {
            return adaptiveColumnWidth(header, values, 14, 18)
        }
        if (colIndex === columns.length + 1) {
            return adaptiveColumnWidth(header, values, 12, 16)
        }
        return adaptiveColumnWidth(header, values, 28, 64)
    })
    applyColumnWidths(sheet, widths)

    styleHeaderRow(sheet, 1, totalCols, {
        dangerCols: isFailed ? [totalCols - 1, totalCols] : undefined,
        height: 32,
    })

    const colSpecs: DataColumnSpec[] = [
        ...columns.map(({ key }): DataColumnSpec => ({
            align: key === "address_type" ? "center" : "left",
            emphasis: key === "legal_name" ? "primary" : "body",
            numFmt: EXCEL_NUM_FMT.text,
        })),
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
            emphasis: isFailed ? "danger" : "body",
            bold: false,
            numFmt: EXCEL_NUM_FMT.text,
        },
    ]

    rowValues.forEach((values, index) => {
        const row = sheet.getRow(index + 2)
        styleDataRow(row, totalCols, {
            colSpecs,
            isAlt: index % 2 === 1,
            isLastRow: index === rowValues.length - 1,
            height: estimateRowHeight(values, widths, {
                minHeight: 24,
                maxHeight: 160,
            }),
        })
    })

    const tabColor = isFailed
        ? EXCEL_PALETTE.dangerTab
        : statusEmphasis === "success"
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
            lastRow: Math.max(1, rows.length + 1),
        },
    })
    await downloadWorkbook(workbook, `客户导入-${jobNo}-${label}.xlsx`)
}
