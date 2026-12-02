import {
    addressColumns,
    allocationAddressKey,
    allocationDigestKey,
    diffLineAllocations,
    digestJson,
    parseAddressAllocationCells,
    sameAllocationQuantity,
    type DeliveryChangeCore,
    type DeliveryImportIssueCore,
} from "@/features/delivery-arrangements/lib/delivery-sheet-codec"
import type { RegionIndex } from "@/features/regions/lib/region-index"
import type {
    SalesDeliveryAllocation,
    SalesOrderDraftLineInput,
} from "../types"
import { allocationSummary } from "./sales-delivery-allocation-summary"

export { addressColumns }

export type DeliveryImportRow = {
    row: number
    lineKey: string
    label: string
    cells: string[]
    addressId?: string
    errors: string[]
}

export type DeliveryImportSource = {
    rows: DeliveryImportRow[]
    baselines?: ReadonlyMap<string, string>
}

export type DeliveryWorkbookContext = {
    scope: string
    customerId: string
    lines: SalesOrderDraftLineInput[]
    unitNames?: ReadonlyMap<string, string>
}

export type DeliveryImportIssue = DeliveryImportIssueCore

type DeliveryChange = DeliveryChangeCore<SalesDeliveryAllocation>

export type DeliveryImportGroup = {
    line: SalesOrderDraftLineInput
    unitName: string
    label: string
    changes: DeliveryChange[]
    allocations: SalesDeliveryAllocation[]
    summary: ReturnType<typeof allocationSummary>
}

export function addressKey(row: SalesDeliveryAllocation) {
    return allocationAddressKey(row)
}

export function workbookScope(context: DeliveryWorkbookContext) {
    return digestJson([context.scope, context.customerId])
}

export function allocationBaseline(line: SalesOrderDraftLineInput) {
    return digestJson((line.deliveryAllocations ?? []).map(allocationDigestKey))
}

export function productIdentity(line: SalesOrderDraftLineInput) {
    return JSON.stringify([line.sku, line.skuRevisionId, line.unit])
}

export function workbookSnapshot(context: DeliveryWorkbookContext) {
    return JSON.stringify([
        context.scope,
        context.customerId,
        context.lines.map((line) => [
            line.rowKey,
            productIdentity(line),
            line.name,
            line.specification,
            line.quantity,
            line.deliveryAllocations ?? [],
        ]),
    ])
}

export function productLabel(line: SalesOrderDraftLineInput, index: number) {
    return [index + 1, line.name, line.specification]
        .filter(Boolean)
        .join(" · ")
}

export function isWorkbookProduct(line: SalesOrderDraftLineInput) {
    return Boolean(line.sku && line.skuRevisionId && line.name.trim())
}

export async function buildDeliveryImportPreview(
    source: DeliveryImportSource,
    lines: SalesOrderDraftLineInput[],
    regions: RegionIndex,
    fillOne: boolean,
    unitNames?: ReadonlyMap<string, string>,
) {
    const issues: DeliveryImportIssue[] = []
    const buckets = new Map<string, DeliveryImportRow[]>()
    for (const row of source.rows) {
        if (row.errors.length) {
            issues.push({ ...row, message: row.errors.join("，") })
            continue
        }
        const bucket = buckets.get(row.lineKey) ?? []
        bucket.push(row)
        buckets.set(row.lineKey, bucket)
    }
    const groups: DeliveryImportGroup[] = []
    let skipped = 0
    for (const [key, rows] of buckets) {
        const line = lines.find((item) => item.rowKey === key)
        if (!line) continue
        const label = rows[0].label
        const previous = line.deliveryAllocations ?? []
        const incoming = new Map<
            string,
            { allocation: SalesDeliveryAllocation; addressId?: string }
        >()
        const previousByKey = new Map(
            previous.map((allocation) => [addressKey(allocation), allocation]),
        )
        for (const row of rows) {
            try {
                const allocation = parseAddressAllocationCells(
                    row.cells,
                    regions,
                    fillOne,
                )
                const signature = addressKey(allocation)
                const duplicate =
                    incoming.get(signature)?.allocation ??
                    (!source.baselines
                        ? previousByKey.get(signature)
                        : undefined)
                if (duplicate) {
                    if (
                        !sameAllocationQuantity(
                            duplicate.quantity,
                            allocation.quantity,
                        )
                    )
                        throw new Error(
                            "相同地址的配送数量有冲突，请核对后修改",
                        )
                    skipped++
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
        const imported = [...incoming.values()]
        const allocations = [
            ...(source.baselines ? [] : previous),
            ...imported.map((entry) => entry.allocation),
        ]
        const changes = source.baselines
            ? diffLineAllocations(previous, imported)
            : imported.map(({ allocation }) => ({ after: allocation }))
        if (
            source.baselines &&
            changes.length &&
            source.baselines.get(key) !== (await allocationBaseline(line))
        )
            issues.push({
                ...rows[0],
                message: "页面已修改该商品的地址，请重新导出收货安排后再编辑",
            })
        if (allocations.length > 100)
            issues.push({ ...rows[0], message: "每条商品最多分配 100 个地址" })
        const unitName = unitNames?.get(line.unit.trim()) ?? ""
        groups.push({
            line,
            unitName,
            label,
            changes,
            allocations,
            summary: allocationSummary({
                ...line,
                unit: unitName,
                deliveryAllocations: allocations,
            }),
        })
    }
    return {
        groups,
        issues: issues.sort((left, right) => left.row - right.row),
        skipped,
    }
}

export type DeliveryImportPreview = Awaited<
    ReturnType<typeof buildDeliveryImportPreview>
>
