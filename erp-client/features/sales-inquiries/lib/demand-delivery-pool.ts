import { compactFixed, sumFixed } from "@/lib/fixed-decimal"
import type { InquiryAllocation, InquiryLine, SalesInquiry } from "../types"
import { allocationRestrictions, deliveryProgress } from "./delivery-progress"

export type InquiryAddressInput = {
    recipient: string
    phone: string
    region_code: string
    region_name?: string
    address: string
}

export type InquiryAddressGroup = {
    key: string
    recipient: string
    phone: string
    region_code: string
    region_name: string
    address: string
    lineIds: string[]
    lineNames: string[]
    lineCount: number
    allocationCount: number
    frozenCount: number
    occupiedCount: number
    incomplete: boolean
}

export type InquiryDeliverySummary = {
    groups: InquiryAddressGroup[]
    uniqueAddressCount: number
    physicalCount: number
    completePhysicalCount: number
    pendingPhysicalCount: number
    unsetPhysicalCount: number
    unifiedAddress?: InquiryAddressInput
}

export function inquiryAllocationKey(
    allocation: Pick<
        InquiryAllocation,
        "recipient" | "phone" | "region_code" | "address"
    >,
): string {
    return JSON.stringify([
        allocation.recipient.trim(),
        allocation.phone.trim(),
        allocation.region_code.trim(),
        allocation.address.trim(),
    ])
}

export function isAllocationAddressComplete(
    allocation: Pick<
        InquiryAllocation,
        "recipient" | "phone" | "region_code" | "address"
    >,
): boolean {
    return Boolean(
        allocation.recipient.trim() &&
        allocation.phone.trim() &&
        allocation.region_code.trim() &&
        allocation.address.trim(),
    )
}

export function allocationOccupiedQuantity(
    inquiry: SalesInquiry | undefined,
    lineId: string,
    allocationId: string,
    scale: number,
): string {
    const quantities = (inquiry?.quantity_ledger ?? [])
        .filter((entry) => entry.state !== "released")
        .flatMap((entry) =>
            entry.selections
                .filter(
                    (item) =>
                        item.line_id === lineId &&
                        item.allocation_id === allocationId,
                )
                .map((item) => item.quantity),
        )
    if (quantities.length === 0) return "0"
    try {
        return compactFixed(
            sumFixed(quantities, { maxScale: scale, outputScale: scale }),
        )
    } catch {
        return "0"
    }
}

export function lineHasOccupiedAllocation(
    inquiry: SalesInquiry | undefined,
    line: InquiryLine,
): boolean {
    return line.allocations.some(
        (allocation) =>
            allocationRestrictions(inquiry, allocation.allocation_id).occupied,
    )
}

/** 仅当全部实物商品都完整且唯一指向同一收货地址时返回该地址。 */
export function detectUnifiedInquiryAddress(
    lines: readonly InquiryLine[],
): InquiryAddressInput | undefined {
    const physicalLines = lines.filter(
        (line) => line.fulfillment_kind === "physical",
    )
    const first = physicalLines[0]?.allocations[0]
    if (!first || physicalLines.length === 0) return undefined
    const firstKey = inquiryAllocationKey(first)
    const allMatch = physicalLines.every((line) => {
        if (line.allocations.length !== 1) return false
        const row = line.allocations[0]
        if (!row || !isAllocationAddressComplete(row)) return false
        return inquiryAllocationKey(row) === firstKey
    })
    if (!allMatch) return undefined
    return {
        recipient: first.recipient.trim(),
        phone: first.phone.trim(),
        region_code: first.region_code.trim(),
        region_name: first.region_name.trim(),
        address: first.address.trim(),
    }
}

/** 汇总跨全部商品行的去重配送地址池与实物商品配送完善度。 */
export function summarizeInquiryDelivery(
    lines: readonly InquiryLine[],
    inquiry?: SalesInquiry,
): InquiryDeliverySummary {
    const map = new Map<
        string,
        {
            sample: InquiryAllocation
            lineIds: Set<string>
            lineNames: string[]
            allocationCount: number
            frozenCount: number
            occupiedCount: number
            incomplete: boolean
        }
    >()

    let physicalCount = 0
    let completePhysicalCount = 0
    let pendingPhysicalCount = 0
    let unsetPhysicalCount = 0

    for (let index = 0; index < lines.length; index += 1) {
        const line = lines[index]!
        const lineName = line.product_name.trim() || `商品 ${index + 1}`

        if (line.fulfillment_kind === "physical") {
            physicalCount += 1
            if (line.allocations.length === 0) {
                unsetPhysicalCount += 1
            }
            const progress = deliveryProgress(line)
            if (progress.complete) {
                completePhysicalCount += 1
            } else {
                pendingPhysicalCount += 1
            }
        }

        for (const allocation of line.allocations) {
            if (
                !allocation.recipient.trim() &&
                !allocation.phone.trim() &&
                !allocation.region_code &&
                !allocation.address.trim()
            ) {
                continue
            }
            const key = inquiryAllocationKey(allocation)
            const restrictions = allocationRestrictions(
                inquiry,
                allocation.allocation_id,
            )
            const incomplete = !isAllocationAddressComplete(allocation)
            const existing = map.get(key)
            if (existing) {
                existing.allocationCount += 1
                if (restrictions.frozen) existing.frozenCount += 1
                if (restrictions.occupied) existing.occupiedCount += 1
                if (incomplete) existing.incomplete = true
                if (!existing.lineIds.has(line.line_id)) {
                    existing.lineIds.add(line.line_id)
                    existing.lineNames.push(lineName)
                }
                if (!existing.sample.region_name && allocation.region_name) {
                    existing.sample = {
                        ...existing.sample,
                        region_name: allocation.region_name,
                    }
                }
            } else {
                map.set(key, {
                    sample: allocation,
                    lineIds: new Set([line.line_id]),
                    lineNames: [lineName],
                    allocationCount: 1,
                    frozenCount: restrictions.frozen ? 1 : 0,
                    occupiedCount: restrictions.occupied ? 1 : 0,
                    incomplete,
                })
            }
        }
    }

    const groups: InquiryAddressGroup[] = [...map.entries()]
        .map(([key, entry]) => ({
            key,
            recipient: entry.sample.recipient.trim(),
            phone: entry.sample.phone.trim(),
            region_code: entry.sample.region_code.trim(),
            region_name: entry.sample.region_name.trim(),
            address: entry.sample.address.trim(),
            lineIds: [...entry.lineIds],
            lineNames: entry.lineNames,
            lineCount: entry.lineIds.size,
            allocationCount: entry.allocationCount,
            frozenCount: entry.frozenCount,
            occupiedCount: entry.occupiedCount,
            incomplete: entry.incomplete,
        }))
        .sort((left, right) => right.lineCount - left.lineCount)

    return {
        groups,
        uniqueAddressCount: groups.length,
        physicalCount,
        completePhysicalCount,
        pendingPhysicalCount,
        unsetPhysicalCount,
        unifiedAddress: detectUnifiedInquiryAddress(lines),
    }
}

/**
 * 将统一收货地址应用到全部或已勾选的实物商品行。
 * 自动跳过非实物行及含销售占用地址（`occupied`）的行，并返回跳过统计。
 */
export function applyUnifiedAddressToLines(
    lines: readonly InquiryLine[],
    address: InquiryAddressInput,
    options?: {
        inquiry?: SalesInquiry
        targetLineIds?: ReadonlySet<string>
    },
): {
    nextLines: InquiryLine[]
    appliedCount: number
    skippedOccupiedCount: number
    skippedNonPhysicalCount: number
} {
    const clean = {
        recipient: address.recipient.trim(),
        phone: address.phone.trim(),
        region_code: address.region_code.trim(),
        region_name: address.region_name?.trim() ?? "",
        address: address.address.trim(),
    }
    const targetIds = options?.targetLineIds
    let appliedCount = 0
    let skippedOccupiedCount = 0
    let skippedNonPhysicalCount = 0

    const nextLines = lines.map((line) => {
        if (targetIds && !targetIds.has(line.line_id)) {
            return line
        }
        if (line.fulfillment_kind !== "physical") {
            skippedNonPhysicalCount += 1
            return line
        }
        if (lineHasOccupiedAllocation(options?.inquiry, line)) {
            skippedOccupiedCount += 1
            return line
        }
        appliedCount += 1
        return {
            ...line,
            allocations: [
                {
                    allocation_id: crypto.randomUUID(),
                    ...clean,
                    quantity: line.quantity,
                },
            ],
        }
    })

    return {
        nextLines,
        appliedCount,
        skippedOccupiedCount,
        skippedNonPhysicalCount,
    }
}

/** 跨商品同步更新匹配地址的收件信息（自动跳过已冻结/已占用记录，保留原分配数量）。 */
export function syncAddressAcrossInquiryLines(
    lines: readonly InquiryLine[],
    oldKey: string,
    nextAddress: InquiryAddressInput,
    inquiry?: SalesInquiry,
): {
    nextLines: InquiryLine[]
    affectedLineCount: number
    updatedAllocationCount: number
    skippedFrozenCount: number
} {
    const clean = {
        recipient: nextAddress.recipient.trim(),
        phone: nextAddress.phone.trim(),
        region_code: nextAddress.region_code.trim(),
        region_name: nextAddress.region_name?.trim() ?? "",
        address: nextAddress.address.trim(),
    }
    let affectedLineCount = 0
    let updatedAllocationCount = 0
    let skippedFrozenCount = 0

    const nextLines = lines.map((line) => {
        let lineChanged = false
        const nextAllocations = line.allocations.map((allocation) => {
            if (inquiryAllocationKey(allocation) !== oldKey) {
                return allocation
            }
            if (
                allocationRestrictions(inquiry, allocation.allocation_id).frozen
            ) {
                skippedFrozenCount += 1
                return allocation
            }
            lineChanged = true
            updatedAllocationCount += 1
            return {
                ...allocation,
                ...clean,
            }
        })
        if (!lineChanged) return line
        affectedLineCount += 1
        return {
            ...line,
            allocations: nextAllocations,
        }
    })

    return {
        nextLines,
        affectedLineCount,
        updatedAllocationCount,
        skippedFrozenCount,
    }
}

/** 一键将指定收货地址补齐到当前所有尚未设置地址的实物商品行。 */
export function applyAddressToUnsetPhysicalLines(
    lines: readonly InquiryLine[],
    address: InquiryAddressInput,
): {
    nextLines: InquiryLine[]
    updatedCount: number
} {
    const clean = {
        recipient: address.recipient.trim(),
        phone: address.phone.trim(),
        region_code: address.region_code.trim(),
        region_name: address.region_name?.trim() ?? "",
        address: address.address.trim(),
    }
    let updatedCount = 0

    const nextLines = lines.map((line) => {
        if (line.fulfillment_kind !== "physical") return line
        if (line.allocations.length > 0) return line
        updatedCount += 1
        return {
            ...line,
            allocations: [
                {
                    allocation_id: crypto.randomUUID(),
                    ...clean,
                    quantity: line.quantity,
                },
            ],
        }
    })

    return {
        nextLines,
        updatedCount,
    }
}
