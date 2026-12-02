import type { Worksheet } from "exceljs"

import {
    regionPath,
    type RegionIndex,
} from "@/features/regions/lib/region-index"
import { clipboardRows } from "@/lib/clipboard-rows"
import { compactFixed, compareDecimal } from "@/lib/fixed-decimal"
import { createWorkbook, loadWorkbookFromFile, workbookBlob } from "@/lib/xlsx"
import {
    MAX_ARRANGEMENT_ALLOCATIONS,
    getLineAllocationStatus,
    getShippedFloor,
    isPositiveDecimal,
    mergeLineAllocations,
    resolveFullAddress,
    safeSumQuantities,
    shippedIdentityKey,
    type ArrangementEditLine,
    type EditableAllocation,
} from "./arrangement-editor-model"
import {
    addressHeaders,
    allocationAddressKey,
    allocationDigestKey,
    deliveryWorkbookMaxMb,
    diffLineAllocations,
    digestJson,
    findAddressColumns,
    maxDeliveryWorkbookBytes,
    maxDeliveryWorkbookRows,
    mixedProductsMessage,
    parseAddressAllocationCells,
    productHeaders,
    readAddressCells,
    readWorkbookCell,
    sameAllocationQuantity,
    setStyledSheetColumns,
    validateAddressHeader,
    type DeliveryChangeCore,
    type DeliveryImportIssueCore,
} from "./delivery-sheet-codec"

const sheetName = "收货安排"
const metadataName = "收货安排记录"
const version = "delivery-arrangement-edit-v1"

const headers = [
    "明细编号",
    "商品名称",
    "单位",
    "商品数量",
    ...addressHeaders,
    "已发数量（只读）",
    "原地址编号",
] as const

export const arrangementWorkbookMaxMb = deliveryWorkbookMaxMb

export type ArrangementWorkbookContext = {
    scope: string
    objectId: string
    lines: readonly ArrangementEditLine[]
}

export type ArrangementImportMode = "append" | "replace_unshipped"

export type ArrangementImportRow = {
    row: number
    lineId: string
    label: string
    cells: string[]
    addressId?: string
    errors: string[]
}

export type ArrangementImportSource = {
    rows: ArrangementImportRow[]
    baselines?: ReadonlyMap<string, string>
}

export type ArrangementImportGroup = {
    line: ArrangementEditLine
    unitName: string
    label: string
    changes: DeliveryChangeCore<EditableAllocation>[]
    allocations: EditableAllocation[]
    summary: ReturnType<typeof getLineAllocationStatus>
    blocking: boolean
}

export type ArrangementImportPreviewResult = {
    groups: ArrangementImportGroup[]
    issues: DeliveryImportIssueCore[]
    skipped: number
    totalAfterApply: number
    overAllocationLimit: boolean
}

export function arrangementLineLabel(
    line: Pick<ArrangementEditLine, "itemName" | "sku">,
    index: number,
): string {
    return [index + 1, line.itemName, line.sku].filter(Boolean).join(" · ")
}

export function arrangementWorkbookScope(context: {
    scope: string
    objectId: string
}): Promise<string> {
    return digestJson(["arrangement", context.scope, context.objectId])
}

export function arrangementLineBaseline(
    line: Pick<ArrangementEditLine, "allocations">,
): Promise<string> {
    return digestJson(line.allocations.map(allocationDigestKey))
}

export function arrangementWorkbookSnapshot(
    context: ArrangementWorkbookContext,
): string {
    return JSON.stringify([
        context.scope,
        context.objectId,
        context.lines.map((line) => [
            line.lineId,
            line.quantity,
            line.allocations,
        ]),
    ])
}

export async function createArrangementWorkbook(
    context: ArrangementWorkbookContext,
    regions: RegionIndex,
): Promise<Blob> {
    if (!context.lines.length) throw new Error("当前没有可导出的商品明细")
    const workbook = await createWorkbook()
    const sheet = workbook.addWorksheet(sheetName)
    setStyledSheetColumns(
        sheet,
        headers,
        [12, 32, 10, 14, 16, 20, 16, 17, 17, 46, 14, 16, 12],
    )
    sheet.views = [
        { state: "frozen", xSplit: 2, ySplit: 1, showGridLines: false },
    ]
    sheet.getColumn(headers.length).hidden = true
    sheet.autoFilter = { from: "A1", to: "L1" }
    sheet.getColumn(6).alignment = { horizontal: "left" }
    sheet.getRow(1).eachCell((cell, index) => {
        cell.fill = {
            type: "pattern",
            pattern: "solid",
            fgColor: {
                argb: index <= 4 || index === 12 ? "FFF1F3F5" : "FFDDEDEB",
            },
        }
    })

    const notes = workbook.addWorksheet("填写说明")
    notes.getColumn(1).width = 104
    notes.addRow([
        "填写收货人至配送数量。同一商品需要多个地址时，复制该商品整行（保留前 4 列商品信息）后填写。",
    ])
    notes.addRow([
        "「已发数量（只读）」列仅供核对：已发货的地址不可删除或改址，且配送数量不得低于该已发数量。",
    ])
    notes.addRow([
        "若某已发地址仅发了部分数量，想把剩余数量改发其他地址：将原行数量改回「已发数量」，再新增一行填写新地址和剩余数量。",
    ])
    notes.addRow([
        "允许保留部分未分配数量（待补）；但每个商品各地址配送数量合计不得超过「商品数量」，全单累计不超过 2,000 条。",
    ])
    notes.addRow(["联系电话请使用文本格式，避免科学计数法。"])
    notes.getColumn(1).font = { name: "Microsoft YaHei", size: 11 }

    const metadata = workbook.addWorksheet(metadataName, {
        state: "veryHidden",
    })
    metadata.addRow([version, await arrangementWorkbookScope(context)])

    const baselines = await Promise.all(
        context.lines.map((line) => arrangementLineBaseline(line)),
    )

    context.lines.forEach((line, index) => {
        const displayId = String(index + 1)
        const displayCells = [displayId, line.itemName.trim(), line.unit]
        const quantity = compactFixed(line.quantity)
        metadata.addRow([
            displayId,
            line.lineId,
            quantity,
            baselines[index],
            ...displayCells.slice(1),
        ])

        if (!line.allocations.length) {
            sheet.addRow([...displayCells, quantity])
            return
        }

        line.allocations.forEach((allocation, addressIndex) => {
            const [province, city, district] = regionPath(
                regions,
                allocation.region_code,
            )
            const floor = getShippedFloor(
                allocation,
                line.shippedFloors,
                regions,
            )
            const shippedDisplay = isPositiveDecimal(floor)
                ? compactFixed(floor)
                : ""
            const row = sheet.addRow([
                ...displayCells,
                quantity,
                allocation.recipient,
                allocation.phone,
                province?.name ?? "",
                city?.name ?? "",
                district?.name ?? "",
                allocation.address,
                compactFixed(allocation.quantity),
                shippedDisplay,
                String(addressIndex + 1),
            ])
            if (shippedDisplay) {
                row.eachCell((cell) => {
                    cell.fill = {
                        type: "pattern",
                        pattern: "solid",
                        fgColor: { argb: "FFF7F8FA" },
                    }
                })
            }
        })
    })

    return workbookBlob(workbook)
}

function readExportedArrangementRows(
    sheet: Worksheet,
    metadata: Worksheet,
    context: ArrangementWorkbookContext,
): ArrangementImportSource {
    if (
        headers.some(
            (header, index) =>
                readWorkbookCell(sheet.getRow(1).getCell(index + 1)) !== header,
        )
    ) {
        throw new Error("表头与本单导出文件不一致，请保留原列并重新导入")
    }

    const products = new Map<
        string,
        {
            lineId: string
            quantity: string
            baseline: string
            display: string[]
        }
    >()
    const baselines = new Map<string, string>()

    metadata.eachRow((row, index) => {
        if (index === 1) return
        const [id, lineId, quantity, baseline, itemName, unit] = Array.from(
            { length: 6 },
            (_, col) => readWorkbookCell(row.getCell(col + 1)),
        )
        if (!id || !lineId || !baseline || products.has(id)) {
            throw new Error("文件中的商品明细记录损坏，请重新导出")
        }
        products.set(id, {
            lineId,
            quantity,
            baseline,
            display: [itemName, unit],
        })
        baselines.set(lineId, baseline)
    })

    const currentLines = new Map(
        context.lines.map((line) => [line.lineId, line]),
    )
    const rows: ArrangementImportRow[] = []

    sheet.eachRow((row, index) => {
        if (index === 1) return
        const { cells, errors } = readAddressCells((col) =>
            readWorkbookCell(row.getCell(col + 5), col === 1 || col === 6),
        )
        if (!errors.length && !cells.some(Boolean)) return

        let lineId = ""
        let label = ""
        let addressId = ""
        try {
            const id = readWorkbookCell(row.getCell(1), true)
            const product = products.get(id)
            const line = product && currentLines.get(product.lineId)
            label = [id, readWorkbookCell(row.getCell(2))]
                .filter(Boolean)
                .join(" · ")
            if (!product || !line) {
                throw new Error(
                    "商品明细已变更或无法识别，请重新导出或复制完整商品行",
                )
            }
            if (
                readWorkbookCell(row.getCell(2)) !== product.display[0] ||
                readWorkbookCell(row.getCell(3)) !== product.display[1]
            ) {
                throw new Error(
                    "商品资料与明细编号不一致，请复制导出文件中的完整商品行",
                )
            }
            lineId = line.lineId
            label = [id, product.display[0]].filter(Boolean).join(" · ")
            addressId = readWorkbookCell(row.getCell(headers.length))
        } catch (error) {
            errors.push((error as Error).message)
        }
        rows.push({ row: index, lineId, label, cells, addressId, errors })
    })

    return { rows, baselines }
}

function requireTargetLine(
    context: ArrangementWorkbookContext,
    targetLineId: string,
): { line: ArrangementEditLine; label: string } {
    const index = context.lines.findIndex(
        (line) => line.lineId === targetLineId,
    )
    if (index < 0) throw new Error("请先选择名单对应的商品明细")
    const line = context.lines[index]!
    return { line, label: arrangementLineLabel(line, index) }
}

function readCustomerAddressSheet(
    sheet: Worksheet,
    context: ArrangementWorkbookContext,
    targetLineId: string,
): ArrangementImportSource {
    const { label } = requireTargetLine(context, targetLineId)
    const header = sheet.getRow(1)
    const names = Array.from({ length: header.cellCount }, (_, index) =>
        readWorkbookCell(header.getCell(index + 1)),
    )
    const columns = findAddressColumns(names)
    validateAddressHeader(columns)
    const productColumn = names.findIndex((name) =>
        productHeaders.includes(name),
    )
    const productNames = new Set<string>()
    const rows: ArrangementImportRow[] = []

    sheet.eachRow((row, index) => {
        if (index === 1) return
        const { cells, errors } = readAddressCells((col) =>
            columns[col] < 0
                ? ""
                : readWorkbookCell(
                      row.getCell(columns[col] + 1),
                      col === 1 || col === 6,
                  ),
        )
        if (!errors.length && !cells.some(Boolean)) return
        if (productColumn >= 0) {
            const productName = readWorkbookCell(
                row.getCell(productColumn + 1),
                true,
            )
            if (productName) productNames.add(productName)
        }
        rows.push({
            row: index,
            lineId: targetLineId,
            label,
            cells,
            errors,
        })
    })
    if (productNames.size > 1) throw new Error(mixedProductsMessage)
    return { rows }
}

export async function readArrangementWorkbook(
    file: File,
    context: ArrangementWorkbookContext,
    targetLineId: string,
): Promise<ArrangementImportSource> {
    if (!/\.xlsx$/i.test(file.name) || file.size > maxDeliveryWorkbookBytes) {
        throw new Error(
            `请选择不超过 ${arrangementWorkbookMaxMb} MB 的 .xlsx 文件`,
        )
    }
    const workbook = await loadWorkbookFromFile(file).catch(() => {
        throw new Error("无法读取 Excel，请将文件另存为 .xlsx 后重试")
    })
    const metadata = workbook.getWorksheet(metadataName)
    const sheet = metadata
        ? workbook.getWorksheet(sheetName)
        : workbook.worksheets[0]
    if (!sheet) throw new Error("Excel 没有可读取的工作表")
    if (
        sheet.rowCount > maxDeliveryWorkbookRows + 1 ||
        sheet.columnCount > 100 ||
        (metadata && metadata.rowCount > maxDeliveryWorkbookRows + 1)
    ) {
        throw new Error("工作表最多支持 20,000 行地址、100 列，请清理多余行列")
    }

    if (metadata) {
        const format = readWorkbookCell(metadata.getCell("A1"))
        if (
            format !== version ||
            readWorkbookCell(metadata.getCell("B1")) !==
                (await arrangementWorkbookScope(context))
        ) {
            throw new Error("此文件不属于当前单据收货安排，请重新导出后再编辑")
        }
        return readExportedArrangementRows(sheet, metadata, context)
    }

    if (
        readWorkbookCell(sheet.getCell("A1")) === headers[0] ||
        readWorkbookCell(sheet.getCell(1, headers.length)) === headers.at(-1)
    ) {
        throw new Error("导出文件缺少商品明细记录，请从当前页面重新导出")
    }
    return readCustomerAddressSheet(sheet, context, targetLineId)
}

export function readPastedArrangementRows(
    text: string,
    context: ArrangementWorkbookContext,
    targetLineId: string,
): ArrangementImportSource {
    if (text.length > 150_000) {
        throw new Error("粘贴内容超过 15 万字符，请改用 Excel 文件")
    }
    const { label } = requireTargetLine(context, targetLineId)
    const rows = clipboardRows(text)
    if (!rows.length) throw new Error("请粘贴至少一行地址")
    const names = rows[0].cells.map((value) => value.trim())
    const columns = findAddressColumns(names)
    const hasHeader = columns.some((index) => index >= 0)
    if (hasHeader) validateAddressHeader(columns)
    if (rows.length > maxDeliveryWorkbookRows + (hasHeader ? 1 : 0)) {
        throw new Error("一次最多解析 20,000 行地址")
    }
    const productColumn = hasHeader
        ? names.findIndex(
              (name) => productHeaders.includes(name) || name === headers[0],
          )
        : -1
    if (
        productColumn >= 0 &&
        new Set(
            rows
                .slice(1)
                .map((row) => row.cells[productColumn]?.trim())
                .filter(Boolean),
        ).size > 1
    ) {
        throw new Error(mixedProductsMessage)
    }
    return {
        rows: rows.slice(hasHeader ? 1 : 0).map((row) => {
            const { cells, errors } = readAddressCells((index) =>
                (row.cells[hasHeader ? columns[index] : index] ?? "").trim(),
            )
            if (!hasHeader && (row.cells.length < 6 || row.cells.length > 7)) {
                errors.push(
                    "请按收货人、联系电话、省、市、区县、详细地址、配送数量粘贴 6 或 7 列",
                )
            }
            return {
                row: row.line,
                lineId: targetLineId,
                label,
                cells,
                errors,
            }
        }),
    }
}

export async function buildArrangementImportPreview(
    source: ArrangementImportSource,
    lines: readonly ArrangementEditLine[],
    regions: RegionIndex,
    options: {
        fillOne: boolean
        importMode: ArrangementImportMode
    },
): Promise<ArrangementImportPreviewResult> {
    const issues: DeliveryImportIssueCore[] = []
    const buckets = new Map<string, ArrangementImportRow[]>()
    for (const row of source.rows) {
        if (row.errors.length) {
            issues.push({ ...row, message: row.errors.join("，") })
            continue
        }
        const bucket = buckets.get(row.lineId) ?? []
        bucket.push(row)
        buckets.set(row.lineId, bucket)
    }

    const groups: ArrangementImportGroup[] = []
    const updatedByLine = new Map<string, EditableAllocation[]>()
    let skipped = 0
    const isFullExport = Boolean(source.baselines)

    for (const [lineId, rows] of buckets) {
        const line = lines.find((item) => item.lineId === lineId)
        if (!line) continue
        const label = rows[0]!.label
        const previous = line.allocations
        const incoming = new Map<
            string,
            { allocation: EditableAllocation; addressId?: string }
        >()
        const previousByKey = new Map(
            previous.map((row) => [allocationAddressKey(row), row]),
        )

        // 保留已发锁定部分（replace_unshipped 或客户名单模式用）
        const lockedShipped: EditableAllocation[] = []
        if (!isFullExport && options.importMode === "replace_unshipped") {
            for (const row of previous) {
                const floor = getShippedFloor(row, line.shippedFloors, regions)
                if (isPositiveDecimal(floor)) {
                    lockedShipped.push({
                        ...row,
                        quantity: compactFixed(floor),
                    })
                }
            }
        }

        for (const row of rows) {
            try {
                const parsed = parseAddressAllocationCells(
                    row.cells,
                    regions,
                    options.fillOne,
                )
                const allocation: EditableAllocation = {
                    recipient: parsed.recipient,
                    phone: parsed.phone,
                    region_code: parsed.region_code,
                    region_name: parsed.region_name,
                    address: parsed.address,
                    quantity: parsed.quantity,
                }
                const signature = allocationAddressKey(allocation)
                const existingInBatch = incoming.get(signature)?.allocation
                const existingInAppend =
                    !isFullExport && options.importMode === "append"
                        ? previousByKey.get(signature)
                        : undefined
                const duplicate = existingInBatch ?? existingInAppend
                if (duplicate) {
                    if (
                        !sameAllocationQuantity(
                            duplicate.quantity,
                            allocation.quantity,
                        )
                    ) {
                        throw new Error(
                            "相同地址的配送数量有冲突，请核对后修改",
                        )
                    }
                    skipped += 1
                    continue
                }
                incoming.set(signature, {
                    allocation,
                    addressId: row.addressId,
                })
            } catch (error) {
                issues.push({ ...row, message: (error as Error).message })
            }
        }

        const importedEntries = [...incoming.values()]
        const rawCombined = isFullExport
            ? importedEntries.map((entry) => entry.allocation)
            : options.importMode === "append"
              ? [...previous, ...importedEntries.map((e) => e.allocation)]
              : [...lockedShipped, ...importedEntries.map((e) => e.allocation)]

        const allocations = mergeLineAllocations(rawCombined, regions)

        if (isFullExport && source.baselines) {
            if (
                source.baselines.get(lineId) !==
                (await arrangementLineBaseline(line))
            ) {
                issues.push({
                    ...rows[0]!,
                    message:
                        "页面已修改该商品的地址，请重新导出收货安排后再编辑",
                })
            }
        }

        // 校验已发地址不可丢失或低于已发数量
        if (line.shippedFloors.size > 0) {
            const totals = new Map<string, string[]>()
            for (const row of allocations) {
                const identity = shippedIdentityKey(
                    row.recipient,
                    row.phone,
                    resolveFullAddress(row, regions),
                )
                const list = totals.get(identity)
                if (list) list.push(row.quantity)
                else totals.set(identity, [row.quantity])
            }
            for (const [identity, floor] of line.shippedFloors.entries()) {
                if (!isPositiveDecimal(floor)) continue
                const current = safeSumQuantities(totals.get(identity) ?? [])
                if (compareDecimal(current, floor, 6) < 0) {
                    const [recipient] = identity.split("|")
                    issues.push({
                        ...rows[0]!,
                        message: `已发地址（${recipient}）不可删除、改址或低于已发数量 ${compactFixed(floor)}`,
                    })
                }
            }
        }

        const summary = getLineAllocationStatus({
            quantity: line.quantity,
            unit: line.unit,
            allocations,
        })
        if (summary.overAllocated) {
            issues.push({
                ...rows[0]!,
                message: `「${line.itemName}」分配总量超过商品数量（${summary.status}）`,
            })
        }

        const changes = isFullExport
            ? diffLineAllocations(previous, importedEntries)
            : diffLineAllocations(
                  previous,
                  allocations.map((allocation) => ({ allocation })),
              )

        updatedByLine.set(lineId, allocations)
        groups.push({
            line,
            unitName: line.unit,
            label,
            changes,
            allocations,
            summary,
            blocking: summary.overAllocated || summary.hasInvalidRow,
        })
    }

    const totalAfterApply = lines.reduce((sum, line) => {
        const next = updatedByLine.get(line.lineId) ?? line.allocations
        return sum + next.length
    }, 0)

    const overAllocationLimit = totalAfterApply > MAX_ARRANGEMENT_ALLOCATIONS
    if (overAllocationLimit) {
        issues.push({
            row: 1,
            label: "全单汇总",
            cells: [],
            message: `应用后全单共 ${totalAfterApply} 条地址分配，超过上限 ${MAX_ARRANGEMENT_ALLOCATIONS} 条`,
        })
    }

    return {
        groups,
        issues: issues.sort((left, right) => left.row - right.row),
        skipped,
        totalAfterApply,
        overAllocationLimit,
    }
}
