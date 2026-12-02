/**
 * 前端 ExcelJS 工作簿的统一视觉设计系统与排版工具库。
 *
 * 与后端 `erp-data-import` 的「Executive Slate & Warm Amber」视觉规范保持一致：
 * - 深海蓝表头（只读/展示区）、暖琥珀表头与浅黄底（可编辑填写区）、警示红（异常/失败区）
 * - 统一「微软雅黑」字体、垂直居中、自动换行、CJK 感知列宽与动态行高
 * - 无网格线画布、标签页色标、冻结窗格与 A4 打印自适应排版
 *
 * 所有样式函数均不修改既有的解析契约（不写入公式、不擅自挪动行列、不覆盖未指定的 `numFmt`），
 * 可安全用于双向导入模板与纯对外导出工作簿。
 */

import type {
    Alignment,
    AutoFilter,
    Border,
    Borders,
    Cell,
    FillPattern,
    Font,
    Row,
    Worksheet,
} from "exceljs"

export const EXCEL_FONT_FAMILY = "微软雅黑" as const

/** Executive Slate & Warm Amber 调色板（ARGB 8 位十六进制）。 */
export const EXCEL_PALETTE = {
    white: "FFFFFFFF",
    navyDark: "FF1E3A5F",
    headerDemandBg: "FF243B53",
    headerDemandBorder: "FF3E5C76",
    headerQuoteBg: "FFB45309",
    headerQuoteBorder: "FFD97706",
    sectionDemandBg: "FFE8EEF5",
    sectionDemandFg: "FF1E3A5F",
    sectionQuoteBg: "FFFDE68A",
    sectionQuoteFg: "FF92400E",
    bannerMetaBg: "FFF8FAFC",
    bannerBorder: "FFCBD5E1",
    zebraAltBg: "FFF8FAFC",
    groupAltBg: "FFF3F6FA",
    inputBgEven: "FFFFFBEB",
    inputBgOdd: "FFFEF6D8",
    inputBorder: "FFE5C97B",
    dangerHeaderBg: "FF991B1B",
    dangerHeaderBorder: "FFB91C1C",
    dangerBg: "FFFEF2F2",
    dangerFg: "FF991B1B",
    dangerBorder: "FFFECACA",
    successBg: "FFECFDF5",
    successFg: "FF065F46",
    successBorder: "FFA7F3D0",
    warningBg: "FFFFFBEB",
    warningFg: "FF92400E",
    warningBorder: "FFFDE68A",
    textPrimary: "FF0F172A",
    textBody: "FF334155",
    textMuted: "FF64748B",
    textAccent: "FF2B6CB0",
    borderLight: "FFE2E8F0",
    borderGroup: "FF94A3B8",
    borderOuter: "FFCBD5E1",
    deliveryTab: "FF0F766E",
    guideTab: "FF475569",
    dangerTab: "FFB91C1C",
} as const

/** 常用安全数字与文本格式，避免使用会产生尾随小数点的 `0.######`。 */
export const EXCEL_NUM_FMT = {
    text: "@",
    general: "General",
    integer: "#,##0",
    currency: "#,##0.00",
    unitPrice: "#,##0.00##",
    currency4: "#,##0.0000",
    date: "yyyy-mm-dd",
} as const

export type ExcelCellInput = string | number | null | undefined
export type HeaderTone = "navy" | "amber" | "danger"
export type SectionSpanTone = "navy" | "amber" | "danger" | "neutral"
export type BannerTone = "neutral" | "amber" | "danger"
export type CellEmphasis =
    | "primary"
    | "body"
    | "muted"
    | "accent"
    | "navy"
    | "danger"
    | "success"
    | "warning"
export type RowTone = "default" | "danger" | "success" | "warning" | "summary"

export interface EstimateRowHeightOptions {
    minHeight?: number
    maxHeight?: number
    lineHeight?: number
    paddingY?: number
}

export interface SheetAutoFilterRange {
    headerRow: number
    colCount: number
    lastRow?: number
}

export interface SheetChromeOptions {
    /** 冻结顶部行数（与 `freezeRows` 等价）。 */
    ySplit?: number
    /** 冻结左侧列数（与 `freezeCols` 等价）。 */
    xSplit?: number
    /** 冻结顶部行数（`ySplit` 的语义别名）。 */
    freezeRows?: number
    /** 冻结左侧列数（`xSplit` 的语义别名）。 */
    freezeCols?: number
    /** 是否显示屏幕网格线，默认 `false`。 */
    showGridLines?: boolean
    /** 工作表标签色（ARGB，如 `EXCEL_PALETTE.navyDark`）。 */
    tabColor?: string
    /** A4 打印方向，默认 `"landscape"`。 */
    orientation?: "landscape" | "portrait"
    /** 打印适应页宽（页数），默认 `1`。 */
    fitToWidth?: number
    /** 打印适应页高（页数），默认 `0`（纵向自动分页）。 */
    fitToHeight?: number
    /** 打印每页重复表头行（如 `"1:1"`、`"1:3"`、`"3:4"`）。 */
    printTitlesRow?: string
    /** 打印水平居中，默认 `true`。 */
    horizontalCentered?: boolean
    /** 自动筛选配置，可直接传 ExcelJS `AutoFilter` 或 `{ headerRow, colCount, lastRow? }`。 */
    autoFilter?: AutoFilter | SheetAutoFilterRange
    /** 默认行高（pt），可选。 */
    defaultRowHeight?: number
}

export interface StyleTitleBannerOptions {
    height?: number
    fontSize?: number
    align?: "left" | "center"
    accentColor?: string
    bgColor?: string
    textColor?: string
}

export interface StyleMetaBannerOptions {
    height?: number
    fontSize?: number
    bold?: boolean
    align?: "left" | "center"
    tone?: BannerTone
    bgColor?: string
    textColor?: string
    borderColor?: string
}

export interface SectionSpan {
    /** 起始列号（1-based，含）。 */
    startCol: number
    /** 结束列号（1-based，含）。 */
    endCol: number
    /** 分区标签文本。 */
    label: string
    /** 分区色调，默认 `"navy"`。 */
    tone?: SectionSpanTone
}

export interface StyleSectionRowOptions {
    height?: number
    fontSize?: number
}

export interface StyleHeaderRowOptions {
    /** 可选：同时写入表头文案（不传则保留单元格已有内容）。 */
    headers?: readonly string[]
    /** 整行默认色调，默认 `"navy"`。 */
    defaultTone?: HeaderTone
    /** 按 1-based 列号覆盖表头色调。 */
    colTones?: Readonly<Record<number, HeaderTone>>
    /** 可编辑列号集合（1-based），自动使用暖琥珀 `"amber"` 表头。 */
    editableCols?: Iterable<number>
    /** 异常/错误列号集合（1-based），自动使用警示红 `"danger"` 表头。 */
    dangerCols?: Iterable<number>
    /** 行高（pt），默认 `30`。 */
    height?: number
    /** 字号（pt），默认 `10.5`。 */
    fontSize?: number
}

export interface DataColumnSpec {
    align?: "left" | "center" | "right"
    emphasis?: CellEmphasis
    editable?: boolean
    numFmt?: string
    bold?: boolean
    fontSize?: number
    bgColor?: string
}

export type DataColumnSpecs =
    | readonly (DataColumnSpec | undefined)[]
    | Readonly<Record<number, DataColumnSpec>>

export interface StyleDataRowOptions {
    /**
     * 列样式定义：
     * - 传数组时按 0-based 索引（`colSpecs[0]` 对应第 1 列）
     * - 传对象映射时按 1-based 列号（`colSpecs[1]` 对应第 1 列）
     */
    colSpecs?: DataColumnSpecs
    /** 是否为斑马纹交替行（或交替分组）。 */
    isAlt?: boolean
    /** 使用分组交替浅蓝灰底色（`groupAltBg`）而非普通斑马纹（`zebraAltBg`）。 */
    useGroupStripe?: boolean
    /** 是否为新分组起始行（顶部使用更清晰的分组分隔线）。 */
    isGroupStart?: boolean
    /** 是否为表格最后一行（底部绘制加粗收口边线）。 */
    isLastRow?: boolean
    /** 分区边界起始列号（1-based），会在该列左侧与前一列右侧绘制暖琥珀分隔线。 */
    zoneBoundaryBeforeCol?: number
    /** 整行状态底色（如失败行、成功行、警告行或合计行）。 */
    rowTone?: RowTone
    /** 若提供则同时设置行高（pt）。 */
    height?: number
    /** 基础字号（pt），默认 `10`（primary / editable 默认 `10.5`）。 */
    fontSize?: number
    /** 当列 spec 未指定 `numFmt` 时的默认格式；不传则保留单元格既有 `numFmt`。 */
    defaultNumFmt?: string
}

export interface StyleNoticeRowOptions {
    height?: number
    fontSize?: number
    align?: "left" | "center"
    tone?: BannerTone
    closingBorder?: boolean
}

export interface StyleGuideSheetOptions {
    /**
     * 为 `true` 时严格保留所有单元格的行列坐标（不插入标题横幅），仅就地美化。
     * 适用于解析器依赖固定坐标的说明页（例如 `A1="模板版本"`）。
     */
    preserveLayout?: boolean
    /** 自由排版模式（`preserveLayout !== true`）的标题横幅文本。 */
    title?: string
    /** 自由排版模式的可选副标题/提示条文本。 */
    subtitle?: string
    /**
     * 可选说明内容列表：传入时会自动写入说明行。
     * - `[标签, 说明]` 渲染为双列键值对说明卡
     * - `string` 渲染为单列条目说明卡
     */
    entries?: readonly (string | readonly [string, string])[]
    /** 第一行是否作为重点元数据/表头行突出显示（如 `模板版本`）。 */
    highlightFirstRow?: boolean
    /** 第 1 列宽度（双列默认 `22`，单列默认 `96`）。 */
    labelWidth?: number
    /** 第 2 列宽度（双列默认 `88`）。 */
    contentWidth?: number
    /** 工作表标签色，默认 `EXCEL_PALETTE.guideTab`。 */
    tabColor?: string
    /** 打印方向，默认 `"portrait"`。 */
    orientation?: "landscape" | "portrait"
}

const EXCEL_MAX_ROW_HEIGHT = 409
const DECIMAL_STRING_RE = /^[+-]?(\d+)(?:\.(\d*))?$/

function toArgb(color: string): string {
    const clean = color.trim().replace(/^#/, "").toUpperCase()
    return clean.length === 6 ? `FF${clean}` : clean
}

function solidFill(argb: string): FillPattern {
    return {
        type: "pattern",
        pattern: "solid",
        fgColor: { argb: toArgb(argb) },
    }
}

function borderEdge(style: Border["style"], argb: string): Border {
    return { style, color: { argb: toArgb(argb) } }
}

function clamp(value: number, min: number, max: number): number {
    if (max < min) return min
    return Math.min(max, Math.max(min, value))
}

function resolveColSpec(
    colSpecs: DataColumnSpecs | undefined,
    col: number,
): DataColumnSpec | undefined {
    if (!colSpecs) return undefined
    if (Array.isArray(colSpecs)) {
        return colSpecs[col - 1]
    }
    return (colSpecs as Readonly<Record<number, DataColumnSpec>>)[col]
}

function cellTextForMeasure(cell: Cell): string {
    const value = cell.value
    if (value == null) return ""
    if (typeof value === "string") return value
    if (typeof value === "number" || typeof value === "boolean") {
        return String(value)
    }
    return cell.text ?? ""
}

function mergeRangeSafe(
    sheet: Worksheet,
    rowNumber: number,
    startCol: number,
    endCol: number,
): void {
    if (endCol <= startCol) return
    const master = sheet.getCell(rowNumber, startCol)
    if (!master.isMerged) {
        sheet.mergeCells(rowNumber, startCol, rowNumber, endCol)
    }
}

function bannerPalette(tone: BannerTone): {
    bg: string
    fg: string
    border: string
} {
    switch (tone) {
        case "amber":
            return {
                bg: EXCEL_PALETTE.warningBg,
                fg: EXCEL_PALETTE.warningFg,
                border: EXCEL_PALETTE.inputBorder,
            }
        case "danger":
            return {
                bg: EXCEL_PALETTE.dangerBg,
                fg: EXCEL_PALETTE.dangerFg,
                border: EXCEL_PALETTE.dangerBorder,
            }
        default:
            return {
                bg: EXCEL_PALETTE.bannerMetaBg,
                fg: EXCEL_PALETTE.textMuted,
                border: EXCEL_PALETTE.bannerBorder,
            }
    }
}

function headerTonePalette(tone: HeaderTone): { bg: string; border: string } {
    switch (tone) {
        case "amber":
            return {
                bg: EXCEL_PALETTE.headerQuoteBg,
                border: EXCEL_PALETTE.headerQuoteBorder,
            }
        case "danger":
            return {
                bg: EXCEL_PALETTE.dangerHeaderBg,
                border: EXCEL_PALETTE.dangerHeaderBorder,
            }
        default:
            return {
                bg: EXCEL_PALETTE.headerDemandBg,
                border: EXCEL_PALETTE.headerDemandBorder,
            }
    }
}

function sectionTonePalette(tone: SectionSpanTone): {
    bg: string
    fg: string
    border: string
} {
    switch (tone) {
        case "amber":
            return {
                bg: EXCEL_PALETTE.sectionQuoteBg,
                fg: EXCEL_PALETTE.sectionQuoteFg,
                border: EXCEL_PALETTE.headerQuoteBorder,
            }
        case "danger":
            return {
                bg: EXCEL_PALETTE.dangerBg,
                fg: EXCEL_PALETTE.dangerFg,
                border: EXCEL_PALETTE.dangerBorder,
            }
        case "neutral":
            return {
                bg: EXCEL_PALETTE.bannerMetaBg,
                fg: EXCEL_PALETTE.textBody,
                border: EXCEL_PALETTE.bannerBorder,
            }
        default:
            return {
                bg: EXCEL_PALETTE.sectionDemandBg,
                fg: EXCEL_PALETTE.sectionDemandFg,
                border: EXCEL_PALETTE.bannerBorder,
            }
    }
}

function lineDisplayChars(line: string): number {
    let width = 0
    for (const ch of line) {
        const code = ch.codePointAt(0) ?? 0
        width += code <= 0x7f ? 1 : 2
    }
    return width
}

/**
 * 计算文本在等宽视觉坐标系中的最大行宽（ASCII 计 1，非 ASCII/CJK 计 2，多行取最大值）。
 */
export function measureDisplayChars(text: string): number {
    if (!text) return 0
    let maxChars = 0
    for (const line of text.split(/\r?\n/)) {
        const chars = lineDisplayChars(line)
        if (chars > maxChars) maxChars = chars
    }
    return maxChars
}

/**
 * 基于表头与列内容自动计算适配「微软雅黑」的 Excel 列宽（字符单位），并限制在 `[minWidth, maxWidth]` 内。
 */
export function adaptiveColumnWidth(
    header: string,
    values: readonly ExcelCellInput[],
    minWidth: number,
    maxWidth: number,
): number {
    const headerChars = measureDisplayChars(header)
    const headerWidth = headerChars > 0 ? Math.ceil(headerChars * 1.12) + 4 : 0

    let contentWidth = 0
    for (const value of values) {
        if (value == null) continue
        const text = String(value)
        if (!text) continue
        const chars = measureDisplayChars(text)
        const width = Math.ceil(chars * 1.08) + 4
        if (width > contentWidth) contentWidth = width
    }

    return clamp(Math.max(headerWidth, contentWidth), minWidth, maxWidth)
}

/** 批量设置工作表各列列宽（1-based，按数组顺序对应第 1..N 列）。 */
export function applyColumnWidths(
    sheet: Worksheet,
    widths: readonly number[],
): void {
    for (let index = 0; index < widths.length; index += 1) {
        const width = widths[index]
        if (width !== undefined) {
            sheet.getColumn(index + 1).width = width
        }
    }
}

/**
 * 根据各列文本长度、手动换行与对应列宽估算行高（pt），防止中文自动换行后垂直裁切。
 */
export function estimateRowHeight(
    values: readonly ExcelCellInput[],
    widths: readonly number[],
    options?: EstimateRowHeightOptions,
): number {
    const minHeight = options?.minHeight ?? 24
    const maxHeight = Math.min(options?.maxHeight ?? 240, EXCEL_MAX_ROW_HEIGHT)
    const lineHeight = options?.lineHeight ?? 16
    const paddingY = options?.paddingY ?? 8

    let maxLines = 1
    for (let index = 0; index < values.length; index += 1) {
        const value = values[index]
        if (value == null) continue
        const text = String(value)
        if (!text) continue

        const colWidth = widths[index] ?? 18
        const innerChars = Math.max(4, Math.floor((colWidth - 3) * 0.92))
        let totalLines = 0
        for (const paragraph of text.split(/\r?\n/)) {
            const chars = lineDisplayChars(paragraph)
            totalLines += Math.max(1, Math.ceil(chars / innerChars))
        }
        if (totalLines > maxLines) maxLines = totalLines
    }

    return clamp(
        Math.ceil(maxLines * lineHeight + paddingY),
        minHeight,
        maxHeight,
    )
}

/**
 * 为数量值返回精确小数位的千分位数字格式：
 * - 整数返回 `"#,##0"`
 * - 1..6 位有效小数返回 `"#,##0.0"` .. `"#,##0.000000"`
 * - 超过 6 位或非十进制值返回 `"General"`
 *
 * 绝不返回 `"0.######"`，彻底杜绝 Excel 对整数渲染尾随小数点（如 `2.`）的问题。
 */
export function quantityNumFmt(value: string | number): string {
    const raw =
        typeof value === "number"
            ? Number.isFinite(value)
                ? String(value)
                : ""
            : value.trim()
    if (!raw) return EXCEL_NUM_FMT.general

    const match = DECIMAL_STRING_RE.exec(raw)
    if (!match) return EXCEL_NUM_FMT.general

    const fraction = (match[2] ?? "").replace(/0+$/, "")
    if (fraction.length === 0) return EXCEL_NUM_FMT.integer
    if (fraction.length <= 6) {
        return `#,##0.${"0".repeat(fraction.length)}`
    }
    return EXCEL_NUM_FMT.general
}

/**
 * 统一配置工作表外框体验：无网格线视图、冻结窗格、标签页色标、A4 打印自适应与自动筛选。
 */
export function applySheetChrome(
    sheet: Worksheet,
    options?: SheetChromeOptions,
): void {
    const ySplit = options?.ySplit ?? options?.freezeRows ?? 0
    const xSplit = options?.xSplit ?? options?.freezeCols ?? 0
    const showGridLines = options?.showGridLines ?? false

    if (ySplit > 0 || xSplit > 0) {
        sheet.views = [
            {
                state: "frozen",
                ...(ySplit > 0 ? { ySplit } : {}),
                ...(xSplit > 0 ? { xSplit } : {}),
                showGridLines,
            },
        ]
    } else {
        sheet.views = [{ showGridLines }]
    }

    if (options?.tabColor) {
        sheet.properties.tabColor = { argb: toArgb(options.tabColor) }
    }
    if (options?.defaultRowHeight !== undefined) {
        sheet.properties.defaultRowHeight = options.defaultRowHeight
    }

    sheet.pageSetup = {
        orientation: options?.orientation ?? "landscape",
        paperSize: 9,
        fitToPage: true,
        fitToWidth: options?.fitToWidth ?? 1,
        fitToHeight: options?.fitToHeight ?? 0,
        horizontalCentered: options?.horizontalCentered ?? true,
        margins: {
            left: 0.35,
            right: 0.35,
            top: 0.45,
            bottom: 0.45,
            header: 0.2,
            footer: 0.2,
        },
        ...(options?.printTitlesRow
            ? { printTitlesRow: options.printTitlesRow }
            : {}),
    }

    const filter = options?.autoFilter
    if (filter !== undefined) {
        if (
            typeof filter === "object" &&
            filter !== null &&
            "headerRow" in filter
        ) {
            if (filter.colCount >= 1) {
                sheet.autoFilter = {
                    from: { row: filter.headerRow, column: 1 },
                    to: {
                        row: Math.max(
                            filter.headerRow,
                            filter.lastRow ?? filter.headerRow,
                        ),
                        column: filter.colCount,
                    },
                }
            }
        } else {
            sheet.autoFilter = filter
        }
    }
}

/** 渲染带深海蓝顶部强调线的文档标题横幅行（仅用于允许标题行的工作表）。 */
export function styleTitleBanner(
    sheet: Worksheet,
    rowNumber: number,
    colCount: number,
    text: string,
    options?: StyleTitleBannerOptions,
): Row {
    const safeCols = Math.max(1, colCount)
    mergeRangeSafe(sheet, rowNumber, 1, safeCols)

    const align = options?.align ?? "left"
    const row = sheet.getRow(rowNumber)
    row.height = options?.height ?? 36

    const cell = row.getCell(1)
    cell.value = text
    cell.numFmt = EXCEL_NUM_FMT.text
    cell.font = {
        name: EXCEL_FONT_FAMILY,
        size: options?.fontSize ?? 16,
        bold: true,
        color: {
            argb: toArgb(options?.textColor ?? EXCEL_PALETTE.textPrimary),
        },
    }
    cell.fill = solidFill(options?.bgColor ?? EXCEL_PALETTE.white)
    cell.alignment = {
        horizontal: align,
        vertical: "middle",
        wrapText: true,
        indent: align === "center" ? 0 : 1,
    }
    cell.border = {
        top: borderEdge(
            "medium",
            options?.accentColor ?? EXCEL_PALETTE.navyDark,
        ),
        bottom: borderEdge("thin", EXCEL_PALETTE.borderLight),
    }

    return row
}

/** 渲染元数据/填写导引横幅行（浅灰蓝底、细底边框，支持多行自动撑高）。 */
export function styleMetaBanner(
    sheet: Worksheet,
    rowNumber: number,
    colCount: number,
    text: string,
    options?: StyleMetaBannerOptions,
): Row {
    const safeCols = Math.max(1, colCount)
    mergeRangeSafe(sheet, rowNumber, 1, safeCols)

    const palette = bannerPalette(options?.tone ?? "neutral")
    const align = options?.align ?? "left"
    const lineCount = Math.max(1, text.split(/\r?\n/).length)
    const defaultHeight = lineCount > 1 ? Math.max(36, lineCount * 17 + 6) : 24

    const row = sheet.getRow(rowNumber)
    row.height = options?.height ?? defaultHeight

    const cell = row.getCell(1)
    cell.value = text
    cell.numFmt = EXCEL_NUM_FMT.text
    cell.font = {
        name: EXCEL_FONT_FAMILY,
        size: options?.fontSize ?? 9.5,
        bold: options?.bold ?? false,
        color: { argb: toArgb(options?.textColor ?? palette.fg) },
    }
    cell.fill = solidFill(options?.bgColor ?? palette.bg)
    cell.alignment = {
        horizontal: align,
        vertical: "middle",
        wrapText: true,
        indent: align === "center" ? 0 : 1,
    }
    cell.border = {
        bottom: borderEdge("thin", options?.borderColor ?? palette.border),
    }

    return row
}

/** 渲染表头上方分组引导条（如「商品信息 | 采购需求 | 供应商报价填写区」）。 */
export function styleSectionRow(
    sheet: Worksheet,
    rowNumber: number,
    spans: readonly SectionSpan[],
    options?: StyleSectionRowOptions,
): Row {
    const row = sheet.getRow(rowNumber)
    row.height = options?.height ?? 24

    for (let index = 0; index < spans.length; index += 1) {
        const span = spans[index]
        if (!span || span.endCol < span.startCol) continue

        mergeRangeSafe(sheet, rowNumber, span.startCol, span.endCol)

        const tone = span.tone ?? "navy"
        const palette = sectionTonePalette(tone)
        const nextTone = spans[index + 1]?.tone ?? "navy"
        const isFirst = index === 0
        const isLast = index === spans.length - 1

        let leftBorderColor = palette.border
        if (isFirst && (tone === "navy" || tone === "neutral")) {
            leftBorderColor = EXCEL_PALETTE.borderOuter
        }

        let rightBorderColor = palette.border
        if (!isLast && tone !== "amber" && nextTone === "amber") {
            rightBorderColor = EXCEL_PALETTE.headerQuoteBorder
        } else if (!isLast && tone !== "danger" && nextTone === "danger") {
            rightBorderColor = EXCEL_PALETTE.dangerBorder
        } else if (isLast && (tone === "navy" || tone === "neutral")) {
            rightBorderColor = EXCEL_PALETTE.borderOuter
        }

        const cell = row.getCell(span.startCol)
        cell.value = span.label
        cell.numFmt = EXCEL_NUM_FMT.text
        cell.font = {
            name: EXCEL_FONT_FAMILY,
            size: options?.fontSize ?? 9.5,
            bold: true,
            color: { argb: toArgb(palette.fg) },
        }
        cell.fill = solidFill(palette.bg)
        cell.alignment = {
            horizontal: "center",
            vertical: "middle",
            wrapText: true,
        }
        cell.border = {
            top: borderEdge("thin", palette.border),
            bottom: borderEdge("thin", palette.border),
            left: borderEdge("thin", leftBorderColor),
            right: borderEdge("thin", rightBorderColor),
        }
    }

    return row
}

/**
 * 美化表头行：深海蓝只读列 / 暖琥珀可编辑列 / 警示红异常列，统一白字加粗居中与清晰边界线。
 */
export function styleHeaderRow(
    sheet: Worksheet,
    rowNumber: number,
    colCount: number,
    options?: StyleHeaderRowOptions,
): Row {
    const row = sheet.getRow(rowNumber)
    row.height = options?.height ?? 30

    const defaultTone = options?.defaultTone ?? "navy"
    const colTones = options?.colTones
    const editableSet = options?.editableCols
        ? new Set(options.editableCols)
        : undefined
    const dangerSet = options?.dangerCols
        ? new Set(options.dangerCols)
        : undefined

    const toneAt = (col: number): HeaderTone => {
        const explicit = colTones?.[col]
        if (explicit) return explicit
        if (dangerSet?.has(col)) return "danger"
        if (editableSet?.has(col)) return "amber"
        return defaultTone
    }

    const fontSize = options?.fontSize ?? 10.5
    const headers = options?.headers

    for (let col = 1; col <= colCount; col += 1) {
        const cell = row.getCell(col)
        if (headers && headers[col - 1] !== undefined) {
            cell.value = headers[col - 1]
        }

        const tone = toneAt(col)
        const palette = headerTonePalette(tone)
        const nextTone = col < colCount ? toneAt(col + 1) : undefined

        const leftColor =
            col === 1 && tone === "navy"
                ? EXCEL_PALETTE.borderOuter
                : palette.border

        let rightColor = palette.border
        if (nextTone === "amber" && tone !== "amber") {
            rightColor = EXCEL_PALETTE.headerQuoteBorder
        } else if (nextTone === "danger" && tone !== "danger") {
            rightColor = EXCEL_PALETTE.dangerHeaderBorder
        } else if (col === colCount && tone === "navy") {
            rightColor = EXCEL_PALETTE.borderOuter
        }

        cell.font = {
            name: EXCEL_FONT_FAMILY,
            size: fontSize,
            bold: true,
            color: { argb: EXCEL_PALETTE.white },
        }
        cell.fill = solidFill(palette.bg)
        cell.alignment = {
            horizontal: "center",
            vertical: "middle",
            wrapText: true,
        }
        cell.border = {
            top: borderEdge("thin", palette.border),
            bottom: borderEdge("thin", palette.border),
            left: borderEdge("thin", leftColor),
            right: borderEdge("thin", rightColor),
        }
    }

    return row
}

/**
 * 美化数据行：支持列级对齐、语义强调色、可编辑黄底区、斑马/分组条纹、分区边界与末行收口底边。
 *
 * 绝不修改单元格的 `value`，且仅在显式提供 `colSpec.numFmt` 或 `defaultNumFmt` 时写入 `numFmt`。
 */
export function styleDataRow(
    row: Row,
    colCount: number,
    options?: StyleDataRowOptions,
): Row {
    const colSpecs = options?.colSpecs
    const isAlt = options?.isAlt ?? false
    const useGroupStripe = options?.useGroupStripe ?? false
    const isGroupStart = options?.isGroupStart ?? false
    const isLastRow = options?.isLastRow ?? false
    const zoneBoundary = options?.zoneBoundaryBeforeCol
    const rowTone = options?.rowTone ?? "default"
    const baseFontSize = options?.fontSize

    if (options?.height !== undefined) {
        row.height = options.height
    }

    const isEditableCol = (col: number): boolean =>
        col >= 1 &&
        col <= colCount &&
        resolveColSpec(colSpecs, col)?.editable === true

    for (let col = 1; col <= colCount; col += 1) {
        const cell = row.getCell(col)
        const spec = resolveColSpec(colSpecs, col)
        const editable = spec?.editable === true
        const prevEditable = isEditableCol(col - 1)
        const nextEditable = isEditableCol(col + 1)
        const emphasis: CellEmphasis =
            spec?.emphasis ??
            (rowTone === "summary"
                ? "primary"
                : rowTone === "danger"
                  ? "danger"
                  : rowTone === "success"
                    ? "success"
                    : rowTone === "warning"
                      ? "warning"
                      : "body")
        const align = spec?.align ?? "left"

        const alignment: Partial<Alignment> = {
            horizontal: align,
            vertical: "middle",
            wrapText: true,
            ...(align === "center" ? {} : { indent: 1 }),
        }

        let fontColor: string = EXCEL_PALETTE.textBody
        let defaultBold = false
        let defaultSize = baseFontSize ?? 10

        if (editable) {
            fontColor = EXCEL_PALETTE.textPrimary
            defaultSize = baseFontSize ?? 10.5
        }

        switch (emphasis) {
            case "primary":
                fontColor = EXCEL_PALETTE.textPrimary
                defaultBold = true
                defaultSize = baseFontSize ?? 10.5
                break
            case "navy":
                fontColor = EXCEL_PALETTE.navyDark
                defaultBold = true
                defaultSize = baseFontSize ?? 10
                break
            case "muted":
                fontColor = EXCEL_PALETTE.textMuted
                break
            case "accent":
                fontColor = EXCEL_PALETTE.textAccent
                defaultSize = baseFontSize ?? 9.5
                break
            case "danger":
                fontColor = EXCEL_PALETTE.dangerFg
                defaultBold = true
                break
            case "success":
                fontColor = EXCEL_PALETTE.successFg
                defaultBold = true
                break
            case "warning":
                fontColor = EXCEL_PALETTE.warningFg
                defaultBold = true
                break
            default:
                break
        }

        const font: Partial<Font> = {
            name: EXCEL_FONT_FAMILY,
            size: spec?.fontSize ?? defaultSize,
            bold: spec?.bold ?? defaultBold,
            color: { argb: toArgb(fontColor) },
        }

        let bg: string
        if (spec?.bgColor) {
            bg = spec.bgColor
        } else if (editable) {
            bg = isAlt ? EXCEL_PALETTE.inputBgOdd : EXCEL_PALETTE.inputBgEven
        } else if (emphasis === "danger") {
            bg = EXCEL_PALETTE.dangerBg
        } else if (emphasis === "success") {
            bg = EXCEL_PALETTE.successBg
        } else if (emphasis === "warning") {
            bg = EXCEL_PALETTE.warningBg
        } else if (rowTone === "summary") {
            bg = EXCEL_PALETTE.sectionDemandBg
        } else if (isAlt) {
            bg = useGroupStripe
                ? EXCEL_PALETTE.groupAltBg
                : EXCEL_PALETTE.zebraAltBg
        } else {
            bg = EXCEL_PALETTE.white
        }

        let border: Partial<Borders>
        if (editable) {
            const leftIsZoneEdge =
                col === 1 || col === zoneBoundary || !prevEditable
            const rightIsZoneEdge = col === colCount || !nextEditable
            border = {
                top: borderEdge(
                    "thin",
                    isGroupStart
                        ? EXCEL_PALETTE.headerQuoteBorder
                        : EXCEL_PALETTE.inputBorder,
                ),
                bottom: isLastRow
                    ? borderEdge("medium", EXCEL_PALETTE.headerQuoteBg)
                    : borderEdge("thin", EXCEL_PALETTE.inputBorder),
                left: borderEdge(
                    "thin",
                    leftIsZoneEdge
                        ? EXCEL_PALETTE.headerQuoteBorder
                        : EXCEL_PALETTE.inputBorder,
                ),
                right: borderEdge(
                    "thin",
                    rightIsZoneEdge
                        ? EXCEL_PALETTE.headerQuoteBorder
                        : EXCEL_PALETTE.inputBorder,
                ),
            }
        } else {
            const top =
                isGroupStart || rowTone === "summary"
                    ? borderEdge("thin", EXCEL_PALETTE.borderGroup)
                    : borderEdge("hair", EXCEL_PALETTE.borderLight)

            const bottom = isLastRow
                ? borderEdge("medium", EXCEL_PALETTE.headerDemandBg)
                : borderEdge(
                      useGroupStripe ? "hair" : "thin",
                      EXCEL_PALETTE.borderLight,
                  )

            let left: Border
            if (col === 1) {
                left = borderEdge("thin", EXCEL_PALETTE.borderOuter)
            } else if (col === zoneBoundary || prevEditable) {
                left = borderEdge("thin", EXCEL_PALETTE.headerQuoteBorder)
            } else if (emphasis === "danger") {
                left = borderEdge("thin", EXCEL_PALETTE.dangerBorder)
            } else {
                left = borderEdge("hair", EXCEL_PALETTE.borderLight)
            }

            let right: Border
            if (col + 1 === zoneBoundary || nextEditable) {
                right = borderEdge("thin", EXCEL_PALETTE.headerQuoteBorder)
            } else if (col === colCount) {
                right = borderEdge("thin", EXCEL_PALETTE.borderOuter)
            } else if (emphasis === "danger") {
                right = borderEdge("thin", EXCEL_PALETTE.dangerBorder)
            } else {
                right = borderEdge("hair", EXCEL_PALETTE.borderLight)
            }

            border = { top, bottom, left, right }
        }

        cell.font = font
        cell.fill = solidFill(bg)
        cell.alignment = alignment
        cell.border = border

        const numFmt = spec?.numFmt ?? options?.defaultNumFmt
        if (numFmt !== undefined) {
            cell.numFmt = numFmt
        }
    }

    return row
}

/** 渲染空态提示行或通栏说明条（浅灰蓝底、居中柔和文案、默认底部收口线）。 */
export function styleNoticeRow(
    sheet: Worksheet,
    rowNumber: number,
    colCount: number,
    text: string,
    options?: StyleNoticeRowOptions,
): Row {
    const safeCols = Math.max(1, colCount)
    mergeRangeSafe(sheet, rowNumber, 1, safeCols)

    const palette = bannerPalette(options?.tone ?? "neutral")
    const align = options?.align ?? "center"
    const closingBorder = options?.closingBorder ?? true
    const lineCount = Math.max(1, text.split(/\r?\n/).length)

    const row = sheet.getRow(rowNumber)
    row.height = options?.height ?? Math.max(32, lineCount * 17 + 14)

    const cell = row.getCell(1)
    cell.value = text
    cell.numFmt = EXCEL_NUM_FMT.text
    cell.font = {
        name: EXCEL_FONT_FAMILY,
        size: options?.fontSize ?? 10,
        color: { argb: toArgb(palette.fg) },
    }
    cell.fill = solidFill(palette.bg)
    cell.alignment = {
        horizontal: align,
        vertical: "middle",
        wrapText: true,
        ...(align === "left" ? { indent: 1 } : {}),
    }
    cell.border = {
        top: borderEdge("thin", EXCEL_PALETTE.borderLight),
        left: borderEdge("thin", EXCEL_PALETTE.borderOuter),
        right: borderEdge("thin", EXCEL_PALETTE.borderOuter),
        bottom: closingBorder
            ? borderEdge("medium", EXCEL_PALETTE.headerDemandBg)
            : borderEdge("thin", EXCEL_PALETTE.borderLight),
    }

    return row
}

function detectGuideColCount(sheet: Worksheet, startRow: number): number {
    let maxCol = 1
    for (let r = startRow; r <= sheet.rowCount; r += 1) {
        const row = sheet.getRow(r)
        for (let c = 1; c <= Math.max(row.cellCount, 2); c += 1) {
            const val = row.getCell(c).value
            if (val != null && val !== "") {
                if (c > maxCol) maxCol = c
            }
        }
    }
    return maxCol
}

/**
 * 统一美化「填写说明」/「单据说明」工作表：
 * - `preserveLayout: true`：严守所有既有单元格坐标（如 `A1="模板版本"`），仅就地应用卡片样式与自适应行高。
 * - `preserveLayout: false` 且传入 `title`：自动绘制深蓝顶线标题横幅、可选副标题条与整洁的说明卡片。
 * - 支持单列条款、双列键值对卡片以及 3 列以上表格型说明页。
 */
export function styleGuideSheet(
    sheet: Worksheet,
    options?: StyleGuideSheetOptions,
): void {
    const preserveLayout = options?.preserveLayout ?? false
    const entries = options?.entries
    const hasTitle = !preserveLayout && Boolean(options?.title)

    let dataStartRow = 1
    let colCount = 1

    if (entries && entries.length > 0) {
        const isTwoCol = entries.some((item) => Array.isArray(item))
        colCount = isTwoCol ? 2 : 1

        if (hasTitle && options?.title) {
            styleTitleBanner(sheet, 1, colCount, options.title, {
                height: 34,
                fontSize: 15,
            })
            dataStartRow = 2
            if (options.subtitle) {
                styleMetaBanner(sheet, 2, colCount, options.subtitle)
                dataStartRow = 3
            }
        }

        for (const entry of entries) {
            const values = Array.isArray(entry)
                ? [entry[0], entry[1]]
                : isTwoCol
                  ? ["", entry]
                  : [entry]
            const row = sheet.addRow(values)
            for (let c = 1; c <= colCount; c += 1) {
                row.getCell(c).numFmt = EXCEL_NUM_FMT.text
            }
        }
    } else {
        colCount = detectGuideColCount(sheet, 1)
    }

    const totalRows = sheet.rowCount
    const widths: number[] = []
    if (colCount === 1) {
        const w = options?.labelWidth ?? 96
        sheet.getColumn(1).width = w
        widths.push(w)
    } else if (colCount === 2) {
        const w1 = options?.labelWidth ?? 22
        const w2 = options?.contentWidth ?? 88
        sheet.getColumn(1).width = w1
        sheet.getColumn(2).width = w2
        widths.push(w1, w2)
    } else {
        for (let c = 1; c <= colCount; c += 1) {
            const existing = sheet.getColumn(c).width
            const w = existing ?? (c === colCount ? 64 : 20)
            sheet.getColumn(c).width = w
            widths.push(w)
        }
    }

    const highlightFirst = options?.highlightFirstRow ?? false

    for (let r = dataStartRow; r <= totalRows; r += 1) {
        const row = sheet.getRow(r)
        const isFirstDataRow = r === dataStartRow
        const isLast = r === totalRows
        const isAlt = (r - dataStartRow) % 2 === 1

        const texts: string[] = []
        for (let c = 1; c <= colCount; c += 1) {
            texts.push(cellTextForMeasure(row.getCell(c)))
        }

        if (colCount >= 3 && isFirstDataRow && highlightFirst) {
            styleHeaderRow(sheet, r, colCount, { height: 28, fontSize: 10 })
            continue
        }

        const topBorder =
            isFirstDataRow && !hasTitle
                ? borderEdge("medium", EXCEL_PALETTE.navyDark)
                : borderEdge("thin", EXCEL_PALETTE.borderLight)
        const bottomBorder = isLast
            ? borderEdge("medium", EXCEL_PALETTE.headerDemandBg)
            : borderEdge("thin", EXCEL_PALETTE.borderLight)

        if (colCount === 1) {
            const cell = row.getCell(1)
            const isMetaFirst = isFirstDataRow && highlightFirst
            cell.font = {
                name: EXCEL_FONT_FAMILY,
                size: 10,
                bold: isMetaFirst,
                color: {
                    argb: isMetaFirst
                        ? EXCEL_PALETTE.navyDark
                        : EXCEL_PALETTE.textBody,
                },
            }
            cell.fill = solidFill(
                isMetaFirst
                    ? EXCEL_PALETTE.sectionDemandBg
                    : isAlt
                      ? EXCEL_PALETTE.zebraAltBg
                      : EXCEL_PALETTE.white,
            )
            cell.alignment = {
                horizontal: "left",
                vertical: "middle",
                wrapText: true,
                indent: 1,
            }
            cell.border = {
                top: topBorder,
                bottom: bottomBorder,
                left: borderEdge("thin", EXCEL_PALETTE.borderOuter),
                right: borderEdge("thin", EXCEL_PALETTE.borderOuter),
            }
            if (!cell.numFmt) cell.numFmt = EXCEL_NUM_FMT.text
        } else if (colCount === 2) {
            const labelCell = row.getCell(1)
            const contentCell = row.getCell(2)
            const isMetaFirst = isFirstDataRow && highlightFirst

            labelCell.font = {
                name: EXCEL_FONT_FAMILY,
                size: 10,
                bold: true,
                color: {
                    argb: isMetaFirst
                        ? EXCEL_PALETTE.navyDark
                        : EXCEL_PALETTE.textPrimary,
                },
            }
            labelCell.fill = solidFill(
                isMetaFirst
                    ? EXCEL_PALETTE.sectionDemandBg
                    : EXCEL_PALETTE.bannerMetaBg,
            )
            labelCell.alignment = {
                horizontal: "left",
                vertical: "middle",
                wrapText: true,
                indent: 1,
            }
            labelCell.border = {
                top: topBorder,
                bottom: bottomBorder,
                left: borderEdge("thin", EXCEL_PALETTE.borderOuter),
                right: borderEdge("thin", EXCEL_PALETTE.bannerBorder),
            }
            if (!labelCell.numFmt) labelCell.numFmt = EXCEL_NUM_FMT.text

            contentCell.font = {
                name: EXCEL_FONT_FAMILY,
                size: 10,
                bold: isMetaFirst,
                color: {
                    argb: isMetaFirst
                        ? EXCEL_PALETTE.textPrimary
                        : EXCEL_PALETTE.textBody,
                },
            }
            contentCell.fill = solidFill(
                isMetaFirst
                    ? EXCEL_PALETTE.sectionDemandBg
                    : isAlt
                      ? EXCEL_PALETTE.zebraAltBg
                      : EXCEL_PALETTE.white,
            )
            contentCell.alignment = {
                horizontal: "left",
                vertical: "middle",
                wrapText: true,
                indent: 1,
            }
            contentCell.border = {
                top: topBorder,
                bottom: bottomBorder,
                left: borderEdge("thin", EXCEL_PALETTE.bannerBorder),
                right: borderEdge("thin", EXCEL_PALETTE.borderOuter),
            }
            if (!contentCell.numFmt) contentCell.numFmt = EXCEL_NUM_FMT.text
        } else {
            styleDataRow(row, colCount, {
                isAlt,
                isLastRow: isLast,
                defaultNumFmt: EXCEL_NUM_FMT.text,
            })
        }

        row.height = estimateRowHeight(texts, widths, {
            minHeight: 24,
            maxHeight: 240,
            lineHeight: 16,
            paddingY: 8,
        })
    }

    applySheetChrome(sheet, {
        showGridLines: false,
        tabColor: options?.tabColor ?? EXCEL_PALETTE.guideTab,
        orientation: options?.orientation ?? "portrait",
        fitToWidth: 1,
        fitToHeight: 0,
        horizontalCentered: true,
    })
}
