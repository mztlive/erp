import {
    regionFullName,
    type RegionIndex,
} from "@/features/regions/lib/region-index"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { fullDeliveryAddress } from "@/lib/delivery-address"
import {
    clampZeroFixed,
    compactFixed,
    compareDecimal,
    divideFixed,
    minFixed,
    multiplyFixed,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import type { AddressAllocation, ArrangementView } from "../api"
import {
    formatArrangementQuantity,
    stableAddressIdSegment,
    type ArrangementLineMeta,
} from "./arrangement-model"
import { allocationAddressKey } from "./delivery-sheet-codec"

export const MAX_ARRANGEMENT_LINES = 500
export const MAX_ARRANGEMENT_ALLOCATIONS = 2000
export const ARRANGEMENT_QTY_PRECISION = {
    maxScale: 6,
    outputScale: 6,
} as const

export type EditableAllocation = AddressAllocation

export type UnifiedAddressValue = {
    recipient: string
    phone: string
    region_code: string
    region_name?: string
    address: string
}

export type ShippedAddressFloorItem = {
    key: string
    recipient: string
    phone: string
    address: string
    quantity: string
}

export type ArrangementEditLine = {
    lineId: string
    itemName: string
    sku?: string
    unit: string
    unitCode: string
    quantity: string
    allocations: EditableAllocation[]
    shippedAddresses: ShippedAddressFloorItem[]
    /** key = shippedIdentityKey(recipient, phone, fullAddress), value = sum of shipped quantities */
    shippedFloors: ReadonlyMap<string, string>
}

export type ArrangementEditAddressGroupItem = {
    lineId: string
    itemName: string
    unit: string
    quantity: string
    shippedQuantity: string
    hasShipped: boolean
}

export type ArrangementEditAddressGroup = {
    key: string
    idSegment: string
    recipient: string
    phone: string
    region_code: string
    region_name: string
    address: string
    fullAddress: string
    items: ArrangementEditAddressGroupItem[]
    lineKeys: string[]
    lineNames: string[]
    lineCount: number
    shippedLineCount: number
    hasShipped: boolean
    allShippedLocked: boolean
}

export type ArrangementEditableSummary = {
    lines: ArrangementEditLine[]
    addressGroups: ArrangementEditAddressGroup[]
    totalLines: number
    completeLineCount: number
    partialLineCount: number
    unsetLineCount: number
    pendingLineCount: number
    shippedLineCount: number
    uniqueAddressCount: number
    totalAllocationCount: number
    unified?: EditableAllocation
}

export type ArrangementDiffSummary = {
    hasChanges: boolean
    requiresReason: boolean
    addedCount: number
    modifiedCount: number
    removedCount: number
    totalAllocationCount: number
    overAllocationLimit: boolean
}

export function shippedIdentityKey(
    recipient: string,
    phone: string,
    fullAddress: string,
): string {
    return [recipient.trim(), phone.trim(), fullAddress.trim()].join("|")
}

export function resolveRegionName(
    row: { region_code: string; region_name?: string },
    regions?: RegionIndex,
): string {
    const existing = row.region_name?.trim() ?? ""
    if (existing) return existing
    if (regions && row.region_code) {
        return regionFullName(regions, row.region_code)
    }
    return ""
}

export function resolveFullAddress(
    row: { region_code: string; region_name?: string; address: string },
    regions?: RegionIndex,
): string {
    return fullDeliveryAddress({
        region_name: resolveRegionName(row, regions),
        address: row.address.trim(),
    })
}

export function safeSumQuantities(values: readonly string[]): string {
    if (!values.length) return "0.000000"
    try {
        return sumFixed(values, ARRANGEMENT_QTY_PRECISION)
    } catch {
        return "0.000000"
    }
}

export function isPositiveDecimal(value: string): boolean {
    try {
        return compareDecimal(value.trim() || "0", "0", 6) > 0
    } catch {
        return false
    }
}

export function buildShippedFloors(
    shippedAddresses: readonly ShippedAddressFloorItem[],
): ReadonlyMap<string, string> {
    const buckets = new Map<string, string[]>()
    for (const row of shippedAddresses) {
        const key = shippedIdentityKey(row.recipient, row.phone, row.address)
        const list = buckets.get(key)
        if (list) list.push(row.quantity)
        else buckets.set(key, [row.quantity])
    }
    const floors = new Map<string, string>()
    for (const [key, quantities] of buckets.entries()) {
        floors.set(key, safeSumQuantities(quantities))
    }
    return floors
}

export function getShippedFloor(
    row: Pick<
        EditableAllocation,
        "recipient" | "phone" | "region_code" | "region_name" | "address"
    >,
    shippedFloors: ReadonlyMap<string, string>,
    regions?: RegionIndex,
): string {
    const identity = shippedIdentityKey(
        row.recipient,
        row.phone,
        resolveFullAddress(row, regions),
    )
    return shippedFloors.get(identity) ?? "0.000000"
}

export function mergeLineAllocations(
    rows: readonly EditableAllocation[],
    regions?: RegionIndex,
): EditableAllocation[] {
    const map = new Map<
        string,
        { sample: EditableAllocation; quantities: string[] }
    >()
    for (const row of rows) {
        const normalized: EditableAllocation = {
            recipient: row.recipient.trim(),
            phone: row.phone.trim(),
            region_code: row.region_code.trim(),
            region_name: resolveRegionName(row, regions),
            address: row.address.trim(),
            quantity: row.quantity.trim(),
        }
        const key = allocationAddressKey(normalized)
        const existing = map.get(key)
        if (existing) {
            existing.quantities.push(normalized.quantity)
            if (!existing.sample.region_name && normalized.region_name) {
                existing.sample = {
                    ...existing.sample,
                    region_name: normalized.region_name,
                }
            }
        } else {
            map.set(key, {
                sample: normalized,
                quantities: [normalized.quantity],
            })
        }
    }
    return [...map.values()].map(({ sample, quantities }) => ({
        ...sample,
        quantity: compactFixed(safeSumQuantities(quantities)),
    }))
}

export function buildInitialEditLines(
    data: ArrangementView,
    options?: {
        unitLabels?: Readonly<Record<string, string>>
        unitNames?: ReadonlyMap<string, string>
        lineMeta?: Readonly<Record<string, ArrangementLineMeta>>
        regions?: RegionIndex
    },
): ArrangementEditLine[] {
    return data.lines.map((line) => {
        const meta = options?.lineMeta?.[line.line_id]
        const unitCode = meta?.unit?.trim() || line.unit
        const unit =
            options?.unitLabels?.[line.line_id] ??
            meta?.unitName ??
            options?.unitNames?.get(unitCode.trim()) ??
            ""
        const sku = meta?.sku && meta.sku !== "无规格" ? meta.sku : undefined
        const shippedAddresses: ShippedAddressFloorItem[] =
            line.shipped_addresses.map((row) => ({
                key: row.key,
                recipient: row.recipient,
                phone: row.phone,
                address: row.address,
                quantity: row.quantity,
            }))
        return {
            lineId: line.line_id,
            itemName: line.item_name,
            sku,
            unit,
            unitCode,
            quantity: line.quantity,
            allocations: mergeLineAllocations(
                line.allocations,
                options?.regions,
            ),
            shippedAddresses,
            shippedFloors: buildShippedFloors(shippedAddresses),
        }
    })
}

export function lineAllocatedQuantity(
    rows: readonly { quantity: string }[],
): string {
    if (!rows.length) return "0.000000"
    try {
        return sumFixed(
            rows.map((row) => row.quantity.trim() || "0"),
            ARRANGEMENT_QTY_PRECISION,
        )
    } catch {
        return "0.000000"
    }
}

export function lineRemainingQuantity(
    totalQuantity: string,
    rows: readonly { quantity: string }[],
): string {
    try {
        if (compareDecimal(totalQuantity || "0", "0", 6) <= 0) return ""
        const total = sumFixed(
            rows.map((row) => row.quantity.trim() || "0"),
            ARRANGEMENT_QTY_PRECISION,
        )
        if (compareDecimal(total, totalQuantity, 6) >= 0) return ""
        return compactFixed(
            subtractFixed(totalQuantity, total, ARRANGEMENT_QTY_PRECISION),
        )
    } catch {
        return ""
    }
}

export function lineExcessQuantity(
    totalQuantity: string,
    rows: readonly { quantity: string }[],
): string {
    try {
        const total = sumFixed(
            rows.map((row) => row.quantity.trim() || "0"),
            ARRANGEMENT_QTY_PRECISION,
        )
        if (compareDecimal(total, totalQuantity, 6) <= 0) return ""
        return compactFixed(
            subtractFixed(total, totalQuantity, ARRANGEMENT_QTY_PRECISION),
        )
    } catch {
        return ""
    }
}

export function lineAllocatedPercent(
    totalQuantity: string,
    rows: readonly { quantity: string }[],
): string {
    try {
        if (compareDecimal(totalQuantity || "0", "0", 6) <= 0) return "0"
        const total = sumFixed(
            rows.map((row) => row.quantity.trim() || "0"),
            ARRANGEMENT_QTY_PRECISION,
        )
        const clamped = clampZeroFixed(total, ARRANGEMENT_QTY_PRECISION)
        const ratio = divideFixed(clamped, totalQuantity, {
            numeratorMaxScale: 6,
            denominatorMaxScale: 6,
            outputScale: 4,
        })
        const pct = multiplyFixed(ratio, "100", {
            leftMaxScale: 4,
            rightMaxScale: 0,
            outputScale: 0,
        })
        return compactFixed(
            minFixed(pct, "100", { maxScale: 0, outputScale: 0 }),
        )
    } catch {
        return "0"
    }
}

export function getLineAllocationStatus(line: {
    quantity: string
    unit: string
    allocations: readonly EditableAllocation[]
}): {
    summary: string
    status: string
    complete: boolean
    overAllocated: boolean
    hasInvalidRow: boolean
} {
    const rows = line.allocations
    if (rows.length === 0) {
        return {
            summary: "暂未设置收货地址",
            status: "待补地址",
            complete: false,
            overAllocated: false,
            hasInvalidRow: false,
        }
    }
    const detailsComplete = rows.every(
        (row) =>
            row.recipient.trim() &&
            row.recipient.trim().length <= 64 &&
            row.phone.trim() &&
            row.phone.trim().length <= 32 &&
            row.region_code &&
            row.address.trim() &&
            row.address.trim().length <= 512,
    )
    try {
        const total = sumFixed(
            rows.map((row) => row.quantity.trim() || "0"),
            ARRANGEMENT_QTY_PRECISION,
        )
        const comparison = compareDecimal(total, line.quantity, 6)
        const summary = `已分配 ${formatArrangementQuantity(total, line.unit)} / ${formatArrangementQuantity(line.quantity, line.unit)}`
        const hasInvalidQty = rows.some(
            (row) => compareDecimal(row.quantity.trim() || "0", "0", 6) <= 0,
        )
        if (hasInvalidQty) {
            return {
                summary,
                status: "分配数量须大于 0",
                complete: false,
                overAllocated: comparison > 0,
                hasInvalidRow: true,
            }
        }
        if (comparison > 0) {
            const diff = subtractFixed(
                total,
                line.quantity,
                ARRANGEMENT_QTY_PRECISION,
            )
            return {
                summary,
                status: `超出 ${formatArrangementQuantity(diff, line.unit)}`,
                complete: false,
                overAllocated: true,
                hasInvalidRow: false,
            }
        }
        if (comparison < 0) {
            const diff = subtractFixed(
                line.quantity,
                total,
                ARRANGEMENT_QTY_PRECISION,
            )
            return {
                summary,
                status: `待补 ${formatArrangementQuantity(diff, line.unit)}`,
                complete: false,
                overAllocated: false,
                hasInvalidRow: !detailsComplete,
            }
        }
        return {
            summary,
            status: detailsComplete ? "已配齐" : "待补收件资料",
            complete: detailsComplete,
            overAllocated: false,
            hasInvalidRow: !detailsComplete,
        }
    } catch {
        return {
            summary: "数量待核对",
            status: "请填写有效数量（最多 6 位小数）",
            complete: false,
            overAllocated: false,
            hasInvalidRow: true,
        }
    }
}

/** 精确镜像后端 `requires_change_reason`，并统计新增/修改/移除数量。 */
export function computeArrangementDiff(
    initialLines: readonly ArrangementEditLine[],
    currentLines: readonly ArrangementEditLine[],
    regions?: RegionIndex,
): ArrangementDiffSummary {
    const collectAmounts = (lines: readonly ArrangementEditLine[]) => {
        const result = new Map<string, string>()
        for (const line of lines) {
            for (const row of line.allocations) {
                const key = [
                    line.lineId,
                    row.recipient.trim(),
                    row.phone.trim(),
                    resolveFullAddress(row, regions),
                ].join("|")
                const qty = row.quantity.trim() || "0"
                const prev = result.get(key)
                try {
                    result.set(
                        key,
                        prev
                            ? sumFixed([prev, qty], ARRANGEMENT_QTY_PRECISION)
                            : sumFixed([qty], ARRANGEMENT_QTY_PRECISION),
                    )
                } catch {
                    result.set(key, qty)
                }
            }
        }
        return result
    }

    const previous = collectAmounts(initialLines)
    const next = collectAmounts(currentLines)

    let addedCount = 0
    let modifiedCount = 0
    let removedCount = 0
    let requiresReason = false

    for (const [key, prevQty] of previous.entries()) {
        const nextQty = next.get(key)
        if (nextQty === undefined) {
            removedCount += 1
            requiresReason = true
        } else {
            try {
                const cmp = compareDecimal(nextQty, prevQty, 6)
                if (cmp !== 0) {
                    modifiedCount += 1
                }
                if (cmp < 0) {
                    requiresReason = true
                }
            } catch {
                modifiedCount += 1
                requiresReason = true
            }
        }
    }

    for (const key of next.keys()) {
        if (!previous.has(key)) {
            addedCount += 1
        }
    }

    const totalAllocationCount = currentLines.reduce(
        (sum, line) => sum + line.allocations.length,
        0,
    )

    return {
        hasChanges: addedCount > 0 || modifiedCount > 0 || removedCount > 0,
        requiresReason,
        addedCount,
        modifiedCount,
        removedCount,
        totalAllocationCount,
        overAllocationLimit: totalAllocationCount > MAX_ARRANGEMENT_ALLOCATIONS,
    }
}

export function summarizeEditableArrangement(
    lines: ArrangementEditLine[],
    regions?: RegionIndex,
): ArrangementEditableSummary {
    const groupMap = new Map<
        string,
        {
            sample: EditableAllocation
            regionName: string
            fullAddress: string
            items: ArrangementEditAddressGroupItem[]
            lineKeys: Set<string>
            lineNames: string[]
            shippedLineCount: number
        }
    >()

    let completeLineCount = 0
    let partialLineCount = 0
    let unsetLineCount = 0
    let shippedLineCount = 0
    let totalAllocationCount = 0

    for (const line of lines) {
        if (line.shippedAddresses.length > 0) {
            shippedLineCount += 1
        }
        totalAllocationCount += line.allocations.length
        const status = getLineAllocationStatus(line)
        if (line.allocations.length === 0) {
            unsetLineCount += 1
        } else if (status.complete) {
            completeLineCount += 1
        } else {
            partialLineCount += 1
        }

        for (const row of line.allocations) {
            if (
                !row.recipient.trim() &&
                !row.phone.trim() &&
                !row.region_code &&
                !row.address.trim()
            ) {
                continue
            }
            const key = allocationAddressKey(row)
            const regionName = resolveRegionName(row, regions)
            const fullAddress = resolveFullAddress(row, regions)
            const shippedQuantity = getShippedFloor(
                row,
                line.shippedFloors,
                regions,
            )
            const hasShipped = isPositiveDecimal(shippedQuantity)
            const item: ArrangementEditAddressGroupItem = {
                lineId: line.lineId,
                itemName: line.itemName,
                unit: line.unit,
                quantity: row.quantity,
                shippedQuantity,
                hasShipped,
            }
            const existing = groupMap.get(key)
            if (existing) {
                existing.items.push(item)
                if (!existing.lineKeys.has(line.lineId)) {
                    existing.lineKeys.add(line.lineId)
                    existing.lineNames.push(line.itemName)
                }
                if (hasShipped) {
                    existing.shippedLineCount += 1
                }
            } else {
                groupMap.set(key, {
                    sample: row,
                    regionName,
                    fullAddress,
                    items: [item],
                    lineKeys: new Set([line.lineId]),
                    lineNames: [line.itemName],
                    shippedLineCount: hasShipped ? 1 : 0,
                })
            }
        }
    }

    const addressGroups: ArrangementEditAddressGroup[] = [...groupMap.entries()]
        .map(([key, entry]) => {
            const allShippedLocked = entry.items.every((item) => {
                if (!item.hasShipped) return false
                try {
                    return (
                        compareDecimal(
                            item.quantity,
                            item.shippedQuantity,
                            6,
                        ) <= 0
                    )
                } catch {
                    return false
                }
            })
            return {
                key,
                idSegment: stableAddressIdSegment(
                    key,
                    entry.sample.phone || "addr",
                ),
                recipient: entry.sample.recipient.trim(),
                phone: entry.sample.phone.trim(),
                region_code: entry.sample.region_code.trim(),
                region_name: entry.regionName,
                address: entry.sample.address.trim(),
                fullAddress: entry.fullAddress,
                items: entry.items,
                lineKeys: [...entry.lineKeys],
                lineNames: entry.lineNames,
                lineCount: entry.lineKeys.size,
                shippedLineCount: entry.shippedLineCount,
                hasShipped: entry.shippedLineCount > 0,
                allShippedLocked,
            }
        })
        .sort((left, right) => right.lineCount - left.lineCount)

    let unified: EditableAllocation | undefined
    if (
        lines.length > 0 &&
        completeLineCount === lines.length &&
        addressGroups.length === 1
    ) {
        const first = lines[0]?.allocations[0]
        if (first && lines.every((l) => l.allocations.length === 1)) {
            unified = first
        }
    }

    return {
        lines,
        addressGroups,
        totalLines: lines.length,
        completeLineCount,
        partialLineCount,
        unsetLineCount,
        pendingLineCount: partialLineCount + unsetLineCount,
        shippedLineCount,
        uniqueAddressCount: addressGroups.length,
        totalAllocationCount,
        unified,
    }
}

/**
 * 在商品行内保留已发锁定部分（按 shippedFloors），用新地址替换或补全其余数量。
 */
export function applyUnifiedAddressToArrangement(
    lines: readonly ArrangementEditLine[],
    address: UnifiedAddressValue,
    mode: "pending_only" | "all_unshipped",
    regions?: RegionIndex,
): {
    nextLines: ArrangementEditLine[]
    updatedLineCount: number
    preservedShippedLineCount: number
} {
    const normalized: UnifiedAddressValue = {
        recipient: address.recipient.trim(),
        phone: address.phone.trim(),
        region_code: address.region_code.trim(),
        region_name: resolveRegionName(address, regions),
        address: address.address.trim(),
    }

    let updatedLineCount = 0
    let preservedShippedLineCount = 0

    const nextLines = lines.map((line) => {
        if (mode === "pending_only") {
            const rem = lineRemainingQuantity(line.quantity, line.allocations)
            if (!rem) return line
            updatedLineCount += 1
            const nextAllocations = mergeLineAllocations(
                [
                    ...line.allocations,
                    {
                        recipient: normalized.recipient,
                        phone: normalized.phone,
                        region_code: normalized.region_code,
                        region_name: normalized.region_name ?? "",
                        address: normalized.address,
                        quantity: rem,
                    },
                ],
                regions,
            )
            return { ...line, allocations: nextAllocations }
        }

        // all_unshipped：保留每行已发锁定下限，将剩余全部配给新地址
        const lockedRows: EditableAllocation[] = []
        for (const row of line.allocations) {
            const floor = getShippedFloor(row, line.shippedFloors, regions)
            if (isPositiveDecimal(floor)) {
                lockedRows.push({
                    ...row,
                    quantity: compactFixed(floor),
                })
            }
        }
        const mergedLocked = mergeLineAllocations(lockedRows, regions)
        const remaining = lineRemainingQuantity(line.quantity, mergedLocked)
        if (mergedLocked.length > 0) {
            preservedShippedLineCount += 1
        }
        if (!remaining) {
            // 全部数量均已发货，原样保留
            return line
        }
        updatedLineCount += 1
        const nextAllocations = mergeLineAllocations(
            [
                ...mergedLocked,
                {
                    recipient: normalized.recipient,
                    phone: normalized.phone,
                    region_code: normalized.region_code,
                    region_name: normalized.region_name ?? "",
                    address: normalized.address,
                    quantity: remaining,
                },
            ],
            regions,
        )
        return { ...line, allocations: nextAllocations }
    })

    return { nextLines, updatedLineCount, preservedShippedLineCount }
}

/** 批量修改全单某地址的收件信息：自动保护已发部分、拆分部分已发行，并合并重合地址。 */
export function replaceAddressAcrossArrangement(
    lines: readonly ArrangementEditLine[],
    targetKey: string,
    nextAddress: UnifiedAddressValue,
    regions?: RegionIndex,
): {
    nextLines: ArrangementEditLine[]
    updatedLineCount: number
    splitShippedLineCount: number
    skippedShippedLineCount: number
} {
    const normalized: UnifiedAddressValue = {
        recipient: nextAddress.recipient.trim(),
        phone: nextAddress.phone.trim(),
        region_code: nextAddress.region_code.trim(),
        region_name: resolveRegionName(nextAddress, regions),
        address: nextAddress.address.trim(),
    }

    let updatedLineCount = 0
    let splitShippedLineCount = 0
    let skippedShippedLineCount = 0

    const nextLines = lines.map((line) => {
        if (
            !line.allocations.some(
                (row) => allocationAddressKey(row) === targetKey,
            )
        ) {
            return line
        }

        const nextRows: EditableAllocation[] = []
        let lineUpdated = false

        for (const row of line.allocations) {
            if (allocationAddressKey(row) !== targetKey) {
                nextRows.push(row)
                continue
            }

            const floor = getShippedFloor(row, line.shippedFloors, regions)
            if (!isPositiveDecimal(floor)) {
                nextRows.push({
                    ...row,
                    recipient: normalized.recipient,
                    phone: normalized.phone,
                    region_code: normalized.region_code,
                    region_name: normalized.region_name ?? "",
                    address: normalized.address,
                })
                lineUpdated = true
                continue
            }

            // 已发保护：计算可改未发余量
            let unshipped = "0"
            try {
                if (compareDecimal(row.quantity, floor, 6) > 0) {
                    unshipped = compactFixed(
                        subtractFixed(
                            row.quantity,
                            floor,
                            ARRANGEMENT_QTY_PRECISION,
                        ),
                    )
                }
            } catch {
                unshipped = "0"
            }

            if (!isPositiveDecimal(unshipped)) {
                nextRows.push(row)
                skippedShippedLineCount += 1
                continue
            }

            // 保留已发下限在原地址，未发差值迁移到新地址
            nextRows.push({
                ...row,
                quantity: compactFixed(floor),
            })
            nextRows.push({
                recipient: normalized.recipient,
                phone: normalized.phone,
                region_code: normalized.region_code,
                region_name: normalized.region_name ?? "",
                address: normalized.address,
                quantity: unshipped,
            })
            lineUpdated = true
            splitShippedLineCount += 1
        }

        if (!lineUpdated) return line
        updatedLineCount += 1
        return {
            ...line,
            allocations: mergeLineAllocations(nextRows, regions),
        }
    })

    return {
        nextLines,
        updatedLineCount,
        splitShippedLineCount,
        skippedShippedLineCount,
    }
}

/** 从全单中移除指定地址：未发部分删除，含已发部分收紧至已发下限。 */
export function removeAddressAcrossArrangement(
    lines: readonly ArrangementEditLine[],
    targetKey: string,
    regions?: RegionIndex,
): {
    nextLines: ArrangementEditLine[]
    affectedLineCount: number
    skippedShippedLineCount: number
} {
    let affectedLineCount = 0
    let skippedShippedLineCount = 0

    const nextLines = lines.map((line) => {
        if (
            !line.allocations.some(
                (row) => allocationAddressKey(row) === targetKey,
            )
        ) {
            return line
        }

        let changed = false
        const nextRows: EditableAllocation[] = []
        for (const row of line.allocations) {
            if (allocationAddressKey(row) !== targetKey) {
                nextRows.push(row)
                continue
            }
            const floor = getShippedFloor(row, line.shippedFloors, regions)
            if (!isPositiveDecimal(floor)) {
                changed = true
                continue
            }
            try {
                if (compareDecimal(row.quantity, floor, 6) > 0) {
                    nextRows.push({ ...row, quantity: compactFixed(floor) })
                    changed = true
                } else {
                    nextRows.push(row)
                    skippedShippedLineCount += 1
                }
            } catch {
                nextRows.push(row)
            }
        }
        if (!changed) return line
        affectedLineCount += 1
        return { ...line, allocations: nextRows }
    })

    return { nextLines, affectedLineCount, skippedShippedLineCount }
}

/** 仅清空本商品未发地址，已发记录收紧至已发下限保留。 */
export function clearUnshippedOnArrangementLine(
    line: ArrangementEditLine,
    regions?: RegionIndex,
): {
    nextAllocations: EditableAllocation[]
    removedCount: number
    preservedCount: number
} {
    const kept: EditableAllocation[] = []
    let removedCount = 0
    for (const row of line.allocations) {
        const floor = getShippedFloor(row, line.shippedFloors, regions)
        if (isPositiveDecimal(floor)) {
            kept.push({ ...row, quantity: compactFixed(floor) })
        } else {
            removedCount += 1
        }
    }
    const nextAllocations = mergeLineAllocations(kept, regions)
    return {
        nextAllocations,
        removedCount,
        preservedCount: nextAllocations.length,
    }
}

/** 拆分某条含已发地址的未发数量：原行锁定为已发下限，返回可移至新地址的未发数量。 */
export function splitUnshippedOnAllocationRow(
    line: ArrangementEditLine,
    rowIndex: number,
    regions?: RegionIndex,
): {
    nextAllocations: EditableAllocation[]
    unshippedQuantity: string
} | null {
    const row = line.allocations[rowIndex]
    if (!row) return null
    const floor = getShippedFloor(row, line.shippedFloors, regions)
    if (!isPositiveDecimal(floor)) return null
    try {
        if (compareDecimal(row.quantity, floor, 6) <= 0) return null
        const unshipped = compactFixed(
            subtractFixed(row.quantity, floor, ARRANGEMENT_QTY_PRECISION),
        )
        const nextAllocations = line.allocations.map((entry, idx) =>
            idx === rowIndex
                ? { ...entry, quantity: compactFixed(floor) }
                : entry,
        )
        return { nextAllocations, unshippedQuantity: unshipped }
    } catch {
        return null
    }
}

export function applyAddressToPendingLines(
    lines: readonly ArrangementEditLine[],
    address: UnifiedAddressValue,
    regions?: RegionIndex,
): { nextLines: ArrangementEditLine[]; updatedCount: number } {
    const result = applyUnifiedAddressToArrangement(
        lines,
        address,
        "pending_only",
        regions,
    )
    return {
        nextLines: result.nextLines,
        updatedCount: result.updatedLineCount,
    }
}

/** 完整校验保存前的全单收货安排，返回首条错误提示或 undefined。 */
export function validateArrangementForSubmit(
    lines: readonly ArrangementEditLine[],
    regions?: RegionIndex,
): string | undefined {
    const totalCount = lines.reduce(
        (sum, line) => sum + line.allocations.length,
        0,
    )
    if (totalCount > MAX_ARRANGEMENT_ALLOCATIONS) {
        return `单次最多登记 ${MAX_ARRANGEMENT_ALLOCATIONS} 条地址分配（当前 ${totalCount} 条）`
    }
    try {
        for (const line of lines) {
            for (const row of line.allocations) {
                if (
                    !row.recipient.trim() ||
                    !row.phone.trim() ||
                    !row.region_code.trim() ||
                    !row.address.trim()
                ) {
                    return `「${line.itemName}」存在不完整的收件信息，地区须选择到区县`
                }
                if (row.recipient.trim().length > 64) {
                    return `「${line.itemName}」收货人最多 64 个字`
                }
                if (row.phone.trim().length > 32) {
                    return `「${line.itemName}」联系电话最多 32 个字符`
                }
                if (row.address.trim().length > 512) {
                    return `「${line.itemName}」详细地址最多 512 个字`
                }
                if (compareDecimal(row.quantity.trim(), "0", 6) <= 0) {
                    return `「${line.itemName}」的地址分配数量必须大于 0`
                }
            }
            const total = sumFixed(
                line.allocations.map((row) => row.quantity.trim()),
                ARRANGEMENT_QTY_PRECISION,
            )
            if (compareDecimal(total, line.quantity, 6) > 0) {
                return `「${line.itemName}」的地址分配数量超过商品数量`
            }

            // 校验已发地址与已发数量下限未被破坏
            if (line.shippedFloors.size > 0) {
                const currentTotals = new Map<string, string[]>()
                for (const row of line.allocations) {
                    const identity = shippedIdentityKey(
                        row.recipient,
                        row.phone,
                        resolveFullAddress(row, regions),
                    )
                    const list = currentTotals.get(identity)
                    if (list) list.push(row.quantity.trim())
                    else currentTotals.set(identity, [row.quantity.trim()])
                }
                for (const [identity, floor] of line.shippedFloors.entries()) {
                    if (!isPositiveDecimal(floor)) continue
                    const current = safeSumQuantities(
                        currentTotals.get(identity) ?? [],
                    )
                    if (compareDecimal(current, floor, 6) < 0) {
                        const [recipient] = identity.split("|")
                        return `「${line.itemName}」已发地址（${recipient}）不可修改或低于已发数量 ${compactFixed(floor)}`
                    }
                }
            }
        }
    } catch {
        return "请填写有效数量，最多 6 位小数"
    }
    return undefined
}

export function stableArrangementLineSegment(lineId: string): string {
    return toAutomationIdSegment(lineId)
}
