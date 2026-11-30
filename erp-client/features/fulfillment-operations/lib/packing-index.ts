import {
    compactFixed,
    compareDecimal,
    subtractFixed,
} from "@/lib/fixed-decimal"
import {
    packingSum,
    type DeliveryAddressSnapshot,
    type DeliveryDestination,
    type DeliveryPackage,
    type DeliveryPacking,
} from "./delivery-packing"

export type PackingLineBalanceStatus =
    | "zero"
    | "balanced"
    | "unpacked"
    | "overpacked"
    | "invalid"

export type PackingLineBalance = {
    limit: string
    dispatch: string
    packed: string
    remaining: string
    status: PackingLineBalanceStatus
}

export type PackingLineAssignment = {
    parcelId: string
    parcelNo: number
    quantity: string
}

export type DestinationPackingSummary = {
    totalItems: number
    activeItems: number
    balancedItems: number
    unpackedItems: number
    overpackedItems: number
    zeroItems: number
    parcelCount: number
    filledParcelCount: number
    missingLogisticsCount: number
    duplicateCount: number
    ready: boolean
    skipped: boolean
}

export type PackingIndex = {
    parcelsByDest: Map<string, DeliveryPackage[]>
    parcelGlobalIndex: Map<string, number>
    duplicateTrackingKeys: Set<string>
    duplicateParcelIds: Set<string>
    sameDestDuplicatePeer: Map<
        string,
        { peerParcelId: string; peerParcelNo: number }
    >
    lineAssignments: Map<string, PackingLineAssignment[]>
    lineBalance: Map<string, PackingLineBalance>
    destSummary: Map<string, DestinationPackingSummary>
    totalItemRows: number
    totalPackageItemLinks: number
    hasMixedAllocation: boolean
}

const PRECISION = { maxScale: 6, outputScale: 6 } as const

export function packingLineKey(destKey: string, lineId: string): string {
    return `${destKey}\0${lineId}`
}

function isPerItemDestinationPackages(
    destination: DeliveryDestination,
    parcels: readonly DeliveryPackage[],
): boolean {
    return (
        destination.items.length > 1 &&
        parcels.length > 0 &&
        parcels.every((parcel) => parcel.items.length === 1)
    )
}

function isMergedDestinationPackages(
    destination: DeliveryDestination,
    parcels: readonly DeliveryPackage[],
): boolean {
    return (
        destination.items.length > 1 &&
        parcels.length === 1 &&
        parcels[0].items.length > 1
    )
}

/**
 * 单遍 O(N) 预聚合包裹、配平状态、重复单号与跨栏交叉索引。
 * 彻底替代组件渲染中的嵌套 O(N^2) 查询。
 */
export function buildPackingIndex(
    packing: DeliveryPacking,
    source: DeliveryAddressSnapshot,
): PackingIndex {
    const parcelsByDest = new Map<string, DeliveryPackage[]>()
    for (const parcel of packing.packages) {
        const list = parcelsByDest.get(parcel.destination_key)
        if (list) list.push(parcel)
        else parcelsByDest.set(parcel.destination_key, [parcel])
    }

    const parcelGlobalIndex = new Map<string, number>()
    let nextParcelNo = 1
    for (const destination of source.destinations) {
        const destParcels = parcelsByDest.get(destination.key) ?? []
        if (isPerItemDestinationPackages(destination, destParcels)) {
            const byLine = new Map<string, DeliveryPackage[]>()
            for (const parcel of destParcels) {
                const lineId = parcel.items[0]?.delivery_line_id
                if (!lineId) continue
                const bucket = byLine.get(lineId)
                if (bucket) bucket.push(parcel)
                else byLine.set(lineId, [parcel])
            }
            for (const item of destination.items) {
                for (const parcel of byLine.get(item.delivery_line_id) ?? []) {
                    if (!parcelGlobalIndex.has(parcel.id)) {
                        parcelGlobalIndex.set(parcel.id, nextParcelNo++)
                    }
                }
            }
        }
        for (const parcel of destParcels) {
            if (!parcelGlobalIndex.has(parcel.id)) {
                parcelGlobalIndex.set(parcel.id, nextParcelNo++)
            }
        }
    }
    for (const parcel of packing.packages) {
        if (!parcelGlobalIndex.has(parcel.id)) {
            parcelGlobalIndex.set(parcel.id, nextParcelNo++)
        }
    }

    const trackingBuckets = new Map<string, DeliveryPackage[]>()
    for (const parcel of packing.packages) {
        const carrier = parcel.carrier.trim()
        const tracking = parcel.tracking_no.trim()
        if (!carrier || !tracking) continue
        const key = `${carrier}\0${tracking}`
        const bucket = trackingBuckets.get(key)
        if (bucket) bucket.push(parcel)
        else trackingBuckets.set(key, [parcel])
    }

    const duplicateTrackingKeys = new Set<string>()
    const duplicateParcelIds = new Set<string>()
    const sameDestDuplicatePeer = new Map<
        string,
        { peerParcelId: string; peerParcelNo: number }
    >()
    for (const [key, bucket] of trackingBuckets) {
        if (bucket.length < 2) continue
        duplicateTrackingKeys.add(key)
        for (const parcel of bucket) {
            duplicateParcelIds.add(parcel.id)
        }
        const byDest = new Map<string, DeliveryPackage[]>()
        for (const parcel of bucket) {
            const list = byDest.get(parcel.destination_key)
            if (list) list.push(parcel)
            else byDest.set(parcel.destination_key, [parcel])
        }
        for (const sameDest of byDest.values()) {
            if (sameDest.length < 2) continue
            const sorted = [...sameDest].sort(
                (a, b) =>
                    (parcelGlobalIndex.get(a.id) ?? 0) -
                    (parcelGlobalIndex.get(b.id) ?? 0),
            )
            const first = sorted[0]!
            const firstNo = parcelGlobalIndex.get(first.id) ?? 1
            for (const parcel of sorted) {
                const peer = parcel.id === first.id ? sorted[1]! : first
                const peerNo =
                    parcel.id === first.id
                        ? (parcelGlobalIndex.get(sorted[1]!.id) ?? 2)
                        : firstNo
                sameDestDuplicatePeer.set(parcel.id, {
                    peerParcelId: peer.id,
                    peerParcelNo: peerNo,
                })
            }
        }
    }

    const lineAssignments = new Map<string, PackingLineAssignment[]>()
    const packedValues = new Map<string, string[]>()
    let totalPackageItemLinks = 0
    for (const parcel of packing.packages) {
        const parcelNo = parcelGlobalIndex.get(parcel.id) ?? 1
        for (const item of parcel.items) {
            totalPackageItemLinks += 1
            const key = packingLineKey(
                parcel.destination_key,
                item.delivery_line_id,
            )
            const assignList = lineAssignments.get(key)
            const entry: PackingLineAssignment = {
                parcelId: parcel.id,
                parcelNo,
                quantity: item.quantity,
            }
            if (assignList) assignList.push(entry)
            else lineAssignments.set(key, [entry])

            const valList = packedValues.get(key)
            if (valList) valList.push(item.quantity)
            else packedValues.set(key, [item.quantity])
        }
    }

    const dispatchByDest = new Map<string, Map<string, string>>()
    for (const row of packing.dispatch) {
        const map = new Map<string, string>()
        for (const item of row.items) {
            map.set(item.delivery_line_id, item.quantity)
        }
        dispatchByDest.set(row.destination_key, map)
    }

    const lineBalance = new Map<string, PackingLineBalance>()
    const destSummary = new Map<string, DestinationPackingSummary>()
    let totalItemRows = 0
    let hasMixedAllocation = false

    for (const destination of source.destinations) {
        totalItemRows += destination.items.length
        const destParcels = parcelsByDest.get(destination.key) ?? []
        const dispatchMap = dispatchByDest.get(destination.key)

        if (
            destParcels.length > 1 &&
            !isPerItemDestinationPackages(destination, destParcels) &&
            !isMergedDestinationPackages(destination, destParcels)
        ) {
            hasMixedAllocation = true
        }
        if (
            destParcels.length === 1 &&
            destination.items.length > 1 &&
            destParcels[0]!.items.length !== destination.items.length &&
            destParcels[0]!.items.length >= 1
        ) {
            const activeCount = destination.items.filter((item) => {
                const qty = dispatchMap?.get(item.delivery_line_id) ?? "0"
                try {
                    return compareDecimal(qty, "0", 6) > 0
                } catch {
                    return false
                }
            }).length
            if (activeCount > 1 && destParcels[0]!.items.length < activeCount) {
                hasMixedAllocation = true
            }
        }

        let activeItems = 0
        let balancedItems = 0
        let unpackedItems = 0
        let overpackedItems = 0
        let zeroItems = 0
        let hasInvalidLine = false

        for (const item of destination.items) {
            const key = packingLineKey(destination.key, item.delivery_line_id)
            const dispatchQty = dispatchMap?.get(item.delivery_line_id) ?? "0"
            let status: PackingLineBalanceStatus = "invalid"
            let packed = "0"
            let remaining = dispatchQty

            try {
                const cmpZero = compareDecimal(dispatchQty, "0", 6)
                const cmpLimit = compareDecimal(dispatchQty, item.quantity, 6)
                if (cmpZero < 0 || cmpLimit > 0) {
                    status = "invalid"
                    hasInvalidLine = true
                } else {
                    const values = packedValues.get(key)
                    packed = values?.length
                        ? compactFixed(packingSum(values))
                        : "0"
                    remaining = compactFixed(
                        subtractFixed(dispatchQty, packed, PRECISION),
                    )
                    const cmpRem = compareDecimal(remaining, "0", 6)
                    if (cmpZero === 0 && cmpRem === 0) {
                        status = "zero"
                        zeroItems += 1
                    } else if (cmpRem === 0) {
                        status = "balanced"
                        activeItems += 1
                        balancedItems += 1
                    } else if (cmpRem > 0) {
                        status = "unpacked"
                        activeItems += 1
                        unpackedItems += 1
                    } else {
                        status = "overpacked"
                        activeItems += 1
                        overpackedItems += 1
                    }
                }
            } catch {
                status = "invalid"
                hasInvalidLine = true
            }

            lineBalance.set(key, {
                limit: item.quantity,
                dispatch: dispatchQty,
                packed,
                remaining,
                status,
            })
        }

        const parcelCount = destParcels.length
        let filledParcelCount = 0
        let missingLogisticsCount = 0
        let duplicateCount = 0
        let hasEmptyOrInvalidParcel = false

        for (const parcel of destParcels) {
            const carrierOk = Boolean(parcel.carrier.trim())
            const trackingOk = Boolean(parcel.tracking_no.trim())
            if (carrierOk && trackingOk) {
                filledParcelCount += 1
            } else {
                missingLogisticsCount += 1
            }
            if (duplicateParcelIds.has(parcel.id)) {
                duplicateCount += 1
            }
            if (!parcel.items.length) {
                hasEmptyOrInvalidParcel = true
            } else {
                try {
                    if (
                        parcel.items.some(
                            (item) =>
                                compareDecimal(item.quantity, "0", 6) <= 0,
                        )
                    ) {
                        hasEmptyOrInvalidParcel = true
                    }
                } catch {
                    hasEmptyOrInvalidParcel = true
                }
            }
        }

        const skipped =
            !destination.pending_address &&
            parcelCount === 0 &&
            destination.items.length > 0 &&
            zeroItems === destination.items.length &&
            !hasInvalidLine
        const ready =
            !destination.pending_address &&
            (skipped ||
                (parcelCount > 0 &&
                    missingLogisticsCount === 0 &&
                    duplicateCount === 0 &&
                    !hasInvalidLine &&
                    !hasEmptyOrInvalidParcel &&
                    unpackedItems === 0 &&
                    overpackedItems === 0 &&
                    activeItems > 0))

        destSummary.set(destination.key, {
            totalItems: destination.items.length,
            activeItems,
            balancedItems,
            unpackedItems,
            overpackedItems,
            zeroItems,
            parcelCount,
            filledParcelCount,
            missingLogisticsCount,
            duplicateCount,
            ready,
            skipped,
        })
    }

    return {
        parcelsByDest,
        parcelGlobalIndex,
        duplicateTrackingKeys,
        duplicateParcelIds,
        sameDestDuplicatePeer,
        lineAssignments,
        lineBalance,
        destSummary,
        totalItemRows,
        totalPackageItemLinks,
        hasMixedAllocation,
    }
}
