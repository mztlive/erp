import type { Cell, Worksheet } from "exceljs"
import { z } from "zod"

import { resolveAddressRegion } from "@/features/regions/lib/address-region"
import {
    isLeafRegion,
    regionFullName,
    type RegionIndex,
} from "@/features/regions/lib/region-index"
import { compactFixed, compareDecimal } from "@/lib/fixed-decimal"
import { createWorkbook, workbookBlob } from "@/lib/xlsx"
import {
    EXCEL_FONT_FAMILY,
    EXCEL_NUM_FMT,
    EXCEL_PALETTE,
    adaptiveColumnWidth,
    applyColumnWidths,
    applySheetChrome,
    estimateRowHeight,
    styleDataRow,
    styleHeaderRow,
    styleNoticeRow,
    type DataColumnSpec,
} from "@/lib/xlsx-style"

export const addressColumns = [
    ["收货人", "收件人", "收货人姓名", "收件人姓名"],
    [
        "联系电话",
        "电话",
        "手机",
        "手机号",
        "手机号码",
        "收货人电话",
        "收件人电话",
    ],
    ["省", "省份"],
    ["市", "城市"],
    ["区县", "区", "区/县", "县区"],
    ["详细地址", "收货地址", "收件地址"],
    ["配送数量", "分配数量", "数量"],
] as const

export const addressHeaders = addressColumns.map(([name]) => name)

export const productHeaders = [
    "商品明细",
    "商品名称",
    "商品",
    "SKU",
    "SKU编码",
    "商品编码",
]

export const mixedProductsMessage =
    "名单包含多种商品。请按商品分别导入，或使用本单导出的表格"

export const maxDeliveryWorkbookRows = 20_000
export const deliveryWorkbookMaxMb = 50
export const maxDeliveryWorkbookBytes = deliveryWorkbookMaxMb * 1024 * 1024

export type DeliveryAllocationCore = {
    recipient: string
    phone: string
    region_code: string
    region_name?: string
    address: string
    quantity: string
}

export type DeliveryImportIssueCore = {
    row: number
    label: string
    cells: string[]
    message: string
}

export type DeliveryChangeCore<
    T extends DeliveryAllocationCore = DeliveryAllocationCore,
> = {
    before?: T
    after?: T
}

const singleAllocationSchema = z.object({
    recipient: z.string().trim().min(1, "请填写收货人").max(64),
    phone: z.string().trim().min(1, "请填写联系电话").max(32),
    region_code: z.string().min(1, "请选择收货地区（到区县）"),
    region_name: z.string().optional(),
    address: z.string().trim().min(1, "请填写详细地址").max(512),
    quantity: z
        .string()
        .trim()
        .regex(/^\d+(?:\.\d{1,6})?$/, "分配数量最多保留 6 位小数")
        .refine((value) => /[1-9]/.test(value), "分配数量必须大于 0"),
})

export function allocationAddressKey(
    row: Pick<
        DeliveryAllocationCore,
        "recipient" | "phone" | "region_code" | "address"
    >,
): string {
    return JSON.stringify(
        [row.recipient, row.phone, row.region_code, row.address].map((value) =>
            value.trim(),
        ),
    )
}

export function sameAllocationQuantity(left: string, right: string): boolean {
    try {
        return compareDecimal(left, right, 6) === 0
    } catch {
        return left === right
    }
}

export function allocationDigestKey(row: DeliveryAllocationCore): string {
    return JSON.stringify([
        allocationAddressKey(row),
        compactFixed(row.quantity.trim()),
    ])
}

export async function digestJson(value: unknown): Promise<string> {
    const buffer = await crypto.subtle.digest(
        "SHA-256",
        new TextEncoder().encode(JSON.stringify(value)),
    )
    return Array.from(new Uint8Array(buffer), (byte) =>
        byte.toString(16).padStart(2, "0"),
    ).join("")
}

export function setStyledSheetColumns(
    sheet: Worksheet,
    headers: readonly string[],
    widths: readonly number[],
) {
    sheet.addRow([...headers])
    sheet.columns.forEach((column, index) => {
        column.width = widths[index] ?? 16
        column.numFmt = EXCEL_NUM_FMT.text
        column.font = { name: EXCEL_FONT_FAMILY, size: 10 }
    })
    styleHeaderRow(sheet, 1, headers.length)
    applySheetChrome(sheet, {
        ySplit: 1,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.navyDark,
        orientation: "landscape",
        printTitlesRow: "1:1",
    })
}

export function readWorkbookCell(cell: Cell, allowNumber = false): string {
    const value = cell.value
    if (value == null) return ""
    if (typeof value === "string") return value.trim()
    if (allowNumber && typeof value === "number" && Number.isFinite(value))
        return String(value)
    if (typeof value === "object" && "richText" in value)
        return value.richText
            .map((part) => part.text)
            .join("")
            .trim()
    if (typeof value === "object" && "hyperlink" in value)
        return value.text.trim()
    throw new Error("请填写文本或数值，公式请先粘贴为值")
}

export function readAddressCells(getCell: (index: number) => string) {
    const errors: string[] = []
    const cells = addressHeaders.map((header, index) => {
        try {
            return getCell(index)
        } catch (error) {
            errors.push(`${header}：${(error as Error).message}`)
            return ""
        }
    })
    return { cells, errors }
}

export function findAddressColumns(header: string[]): number[] {
    const normalized = header.map((name) => name.replace(/\s+/g, ""))
    return addressColumns.map((aliases) =>
        normalized.findIndex((name) => aliases.some((alias) => alias === name)),
    )
}

export function validateAddressHeader(columns: number[]) {
    const missing = addressHeaders
        .slice(0, -1)
        .filter((_, index) => columns[index] < 0)
    if (missing.length)
        throw new Error(
            `表头缺少${missing.join("、")}。请补齐收货地址各列后重新导入`,
        )
}

export function parseAddressAllocationCells(
    cells: string[],
    regions: RegionIndex,
    fillOne: boolean,
): DeliveryAllocationCore & { region_name: string } {
    const [recipient, phone, province, city, district, address, quantity] =
        cells
    if (/^\d+(?:\.\d+)?e[+-]?\d+$/i.test(phone))
        throw new Error("联系电话使用了科学计数法，请改为文本格式")
    if (!quantity && !fillOne) throw new Error("请填写配送数量")
    const provinceNode = regions.provinces.find(
        (node) => node.name === province,
    )
    const code =
        provinceNode &&
        !city &&
        !district &&
        isLeafRegion(regions, provinceNode.code)
            ? provinceNode.code
            : resolveAddressRegion(regions, province, city, district)
    const parsed = singleAllocationSchema.safeParse({
        recipient,
        phone,
        region_code: code,
        region_name: regionFullName(regions, code),
        address,
        quantity: quantity || (fillOne ? "1" : ""),
    })
    if (!parsed.success) {
        const labels: Record<string, string> = {
            recipient: "收货人",
            phone: "联系电话",
            address: "详细地址",
            quantity: "配送数量",
        }
        throw new Error(
            parsed.error.issues
                .map((issue) => {
                    const field = labels[String(issue.path[0])]
                    return issue.code === "too_big" && field
                        ? `${field}最多 ${issue.maximum} 字`
                        : issue.message
                })
                .join("，"),
        )
    }
    return {
        ...parsed.data,
        region_name: parsed.data.region_name ?? regionFullName(regions, code),
    }
}

/** 先按原收件资料找同一地址，再用导出行标识配对修改后的地址。 */
export function diffLineAllocations<T extends DeliveryAllocationCore>(
    previous: readonly T[],
    incoming: readonly { allocation: T; addressId?: string }[],
): DeliveryChangeCore<T>[] {
    const remaining = new Set(previous.map((_, index) => index))
    const paired = incoming.map(({ allocation }) => {
        const index = previous.findIndex(
            (row, position) =>
                remaining.has(position) &&
                allocationAddressKey(row) === allocationAddressKey(allocation),
        )
        remaining.delete(index)
        return index
    })
    const changes: DeliveryChangeCore<T>[] = []
    incoming.forEach(({ allocation, addressId }, index) => {
        let beforeIndex = paired[index]
        if (beforeIndex < 0 && addressId) {
            beforeIndex = previous.findIndex(
                (_, position) =>
                    remaining.has(position) &&
                    String(position + 1) === addressId,
            )
            remaining.delete(beforeIndex)
        }
        const before = previous[beforeIndex]
        if (
            !before ||
            allocationAddressKey(before) !== allocationAddressKey(allocation) ||
            !sameAllocationQuantity(before.quantity, allocation.quantity)
        )
            changes.push({ before, after: allocation })
    })
    for (const index of remaining) changes.push({ before: previous[index] })
    return changes
}

const ISSUE_WIDTH_BOUNDS: readonly (readonly [number, number])[] = [
    [10, 14],
    [20, 36],
    [12, 20],
    [15, 22],
    [10, 16],
    [10, 16],
    [10, 18],
    [26, 46],
    [12, 16],
    [34, 64],
]

const ISSUE_COL_SPECS: readonly DataColumnSpec[] = [
    { align: "center", emphasis: "muted", numFmt: EXCEL_NUM_FMT.integer },
    { align: "left", emphasis: "primary", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "right", emphasis: "body", numFmt: EXCEL_NUM_FMT.text },
    { align: "left", emphasis: "danger", numFmt: EXCEL_NUM_FMT.text },
]

export async function createDeliveryIssueWorkbook(
    issues: readonly DeliveryImportIssueCore[],
): Promise<Blob> {
    const workbook = await createWorkbook()
    const sheet = workbook.addWorksheet("问题行")
    const issueHeaders = ["原表行号", "商品明细", ...addressHeaders, "问题"]
    const normalizedRows = issues.map((issue) => [
        issue.row,
        issue.label,
        ...addressHeaders.map((_, index) => issue.cells[index] ?? ""),
        issue.message,
    ])
    const widths = issueHeaders.map((header, colIndex) => {
        const [minWidth, maxWidth] = ISSUE_WIDTH_BOUNDS[colIndex] ?? [14, 32]
        return adaptiveColumnWidth(
            header,
            normalizedRows.map((row) => row[colIndex]),
            minWidth,
            maxWidth,
        )
    })

    sheet.addRow(issueHeaders)
    applyColumnWidths(sheet, widths)
    sheet.columns.forEach((column, index) => {
        column.numFmt = index === 0 ? EXCEL_NUM_FMT.integer : EXCEL_NUM_FMT.text
    })
    styleHeaderRow(sheet, 1, issueHeaders.length, {
        dangerCols: [issueHeaders.length],
    })

    if (normalizedRows.length === 0) {
        styleNoticeRow(sheet, 2, issueHeaders.length, "当前没有待处理的问题行")
    } else {
        normalizedRows.forEach((values, index) => {
            const row = sheet.addRow(values)
            styleDataRow(row, issueHeaders.length, {
                colSpecs: ISSUE_COL_SPECS,
                isAlt: index % 2 === 1,
                isLastRow: index === normalizedRows.length - 1,
                height: estimateRowHeight(values, widths, {
                    minHeight: 26,
                    maxHeight: 160,
                }),
                defaultNumFmt: EXCEL_NUM_FMT.text,
            })
        })
    }

    applySheetChrome(sheet, {
        ySplit: 1,
        showGridLines: false,
        tabColor: EXCEL_PALETTE.dangerTab,
        orientation: "landscape",
        printTitlesRow: "1:1",
        autoFilter: {
            headerRow: 1,
            colCount: issueHeaders.length,
            lastRow: Math.max(1, normalizedRows.length + 1),
        },
    })

    return workbookBlob(workbook)
}
