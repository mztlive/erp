import {
    compactFixed,
    compareDecimal,
    subtractFixed,
} from "@/lib/fixed-decimal"
import {
    packingSum,
    type DeliveryPackage,
    type DeliveryPacking,
    type PackingItem,
} from "./delivery-packing"

const precision = { maxScale: 6, outputScale: 6 } as const
const MAX_PACKAGES = 100
const MAX_PACKAGE_ITEMS = 100
export function normalizePackingQuantity(value: string): string {
    try {
        return compactFixed(value)
    } catch {
        return value
    }
}

export function packingQuantity(value: string): string {
    return normalizePackingQuantity(value) || "—"
}

/** 剩余量保留正负，超分不能截成零。 */
export function allocationBalance(
    packing: DeliveryPacking,
    address: string,
    line: string,
    exceptPackage?: string,
) {
    const required =
        packing.dispatch
            .find((row) => row.destination_key === address)
            ?.items.find((item) => item.delivery_line_id === line)?.quantity ??
        "0"
    const assigned = packingSum(
        packing.packages
            .filter(
                (row) =>
                    row.destination_key === address && row.id !== exceptPackage,
            )
            .flatMap((row) =>
                row.items
                    .filter((item) => item.delivery_line_id === line)
                    .map((item) => item.quantity),
            ),
    )
    return {
        required,
        assigned,
        remaining: subtractFixed(required, assigned, precision),
    }
}

export function dispatchItems(
    packing: DeliveryPacking,
    address: string,
): PackingItem[] {
    return (
        packing.dispatch.find((row) => row.destination_key === address)
            ?.items ?? []
    )
        .map((item) => {
            if (compareDecimal(item.quantity, "0", 6) < 0)
                throw new Error("本次发货数量不能为负")
            return { ...item, quantity: compactFixed(item.quantity) }
        })
        .filter((item) => compareDecimal(item.quantity, "0", 6) > 0)
}

/**
 * 为尚未保存包裹的地址生成默认虚拟包裹：
 * - 单品地址：1 个包裹（保留 `initial-${address}` 兼容既有约定）；
 * - 多品地址：默认按商品行各自生成独立包裹，用户可直接逐行填单号，也可一键合包；
 *   若超出包裹上限则自动回退为单包裹。
 */
export function defaultDestinationPackages(
    packing: DeliveryPacking,
    address: string,
    maxNewPackages: number = MAX_PACKAGES - packing.packages.length,
): DeliveryPackage[] {
    if (maxNewPackages <= 0) return []
    const items = dispatchItems(packing, address)
    if (!items.length) return []
    if (items.length === 1 || items.length > maxNewPackages) {
        return [
            {
                id: `initial-${address}`,
                destination_key: address,
                carrier: "",
                tracking_no: "",
                items,
            },
        ]
    }
    return items.map((item) => ({
        id: `initial-${address}-${item.delivery_line_id}`,
        destination_key: address,
        carrier: "",
        tracking_no: "",
        items: [item],
    }))
}

/** 该地址现有包裹是否全部为单品包裹（可按商品行水平对齐展示）。 */
export function isPerItemDestination(
    packing: DeliveryPacking,
    address: string,
): boolean {
    const packages = packing.packages.filter(
        (row) => row.destination_key === address,
    )
    return (
        packages.length > 0 &&
        packages.every((parcel) => parcel.items.length === 1)
    )
}

/** 该地址当前是否为多商品合并发 1 个包裹。 */
export function isMergedDestination(
    packing: DeliveryPacking,
    address: string,
): boolean {
    const packages = packing.packages.filter(
        (row) => row.destination_key === address,
    )
    return packages.length === 1 && packages[0].items.length > 1
}

/** 将同一地址的所有本次发货商品合并为 1 个包裹，保留首个已填的物流公司和单号。 */
export function mergeDestinationPackages(
    packing: DeliveryPacking,
    address: string,
): DeliveryPacking {
    const items = dispatchItems(packing, address)
    if (!items.length) return packing
    const current = packing.packages.filter(
        (row) => row.destination_key === address,
    )
    const others = packing.packages.filter(
        (row) => row.destination_key !== address,
    )
    const firstWithTracking = current.find(
        (parcel) => parcel.tracking_no.trim() || parcel.carrier.trim(),
    )
    const firstWithCarrier = current.find((parcel) => parcel.carrier.trim())
    const merged: DeliveryPackage = {
        id: `merged-${address}`,
        destination_key: address,
        carrier: firstWithTracking?.carrier || firstWithCarrier?.carrier || "",
        tracking_no: firstWithTracking?.tracking_no || "",
        items,
    }
    const insertAt = packing.packages.findIndex(
        (row) => row.destination_key === address,
    )
    if (insertAt < 0) {
        return { ...packing, packages: [...others, merged] }
    }
    const before = packing.packages
        .slice(0, insertAt)
        .filter((row) => row.destination_key !== address)
    const after = packing.packages
        .slice(insertAt)
        .filter((row) => row.destination_key !== address)
    return { ...packing, packages: [...before, merged, ...after] }
}

/** 将同一地址按本次发货商品行拆分为每行 1 个独立包裹。 */
export function splitDestinationByItems(
    packing: DeliveryPacking,
    address: string,
): DeliveryPacking {
    const items = dispatchItems(packing, address)
    if (!items.length) return packing
    const current = packing.packages.filter(
        (row) => row.destination_key === address,
    )
    const others = packing.packages.filter(
        (row) => row.destination_key !== address,
    )
    if (others.length + items.length > MAX_PACKAGES) return packing
    const totalItemRows =
        others.reduce((sum, row) => sum + row.items.length, 0) + items.length
    if (totalItemRows > MAX_PACKAGE_ITEMS) return packing

    const inheritedCarrier =
        current.find((parcel) => parcel.carrier.trim())?.carrier ?? ""
    const fallbackTracking = current.length === 1 ? current[0].tracking_no : ""
    const usedTracking = new Set<string>()
    const perItemPackages: DeliveryPackage[] = items.map((item, idx) => {
        const dedicated = current.find(
            (parcel) =>
                parcel.items.length === 1 &&
                parcel.items[0].delivery_line_id === item.delivery_line_id,
        )
        const carrier = dedicated?.carrier ?? inheritedCarrier
        let trackingNo =
            dedicated?.tracking_no ?? (idx === 0 ? fallbackTracking : "")
        if (carrier.trim() && trackingNo.trim()) {
            const key = `${carrier.trim()}:${trackingNo.trim()}`
            if (usedTracking.has(key)) {
                trackingNo = ""
            } else {
                usedTracking.add(key)
            }
        }
        return {
            id: dedicated?.id ?? `initial-${address}-${item.delivery_line_id}`,
            destination_key: address,
            carrier,
            tracking_no: trackingNo,
            items: [item],
        }
    })
    const insertAt = packing.packages.findIndex(
        (row) => row.destination_key === address,
    )
    if (insertAt < 0) {
        return { ...packing, packages: [...others, ...perItemPackages] }
    }
    const before = packing.packages
        .slice(0, insertAt)
        .filter((row) => row.destination_key !== address)
    const after = packing.packages
        .slice(insertAt)
        .filter((row) => row.destination_key !== address)
    return {
        ...packing,
        packages: [...before, ...perItemPackages, ...after],
    }
}

/** 只有完整承接本次数量的单包裹自动跟随；删包后未分配的商品须明确重新分配。 */
export function automaticPackage(
    packing: DeliveryPacking,
    address: string,
): boolean {
    const packages = packing.packages.filter(
        (row) => row.destination_key === address,
    )
    if (packages.length !== 1) return false
    try {
        const expected = dispatchItems(packing, address)
        return (
            expected.length === packages[0].items.length &&
            expected.every((item) =>
                packages[0].items.some(
                    (value) =>
                        value.delivery_line_id === item.delivery_line_id &&
                        compareDecimal(value.quantity, item.quantity, 6) === 0,
                ),
            )
        )
    } catch {
        return false
    }
}

/** 上层数量变化同步完整单包裹或按商品独立包裹；手工拆成多包的明细保留原分配，由界面提示差额。 */
export function changeDispatch(
    packing: DeliveryPacking,
    address: string,
    line: string,
    quantity: string,
    followSingle = automaticPackage(packing, address),
): DeliveryPacking {
    const previousDispatchRow = packing.dispatch.find(
        (row) => row.destination_key === address,
    )
    const previousDispatchQty =
        previousDispatchRow?.items.find(
            (item) => item.delivery_line_id === line,
        )?.quantity ?? "0"
    const next: DeliveryPacking = {
        ...packing,
        dispatch: packing.dispatch.map((row) =>
            row.destination_key === address
                ? {
                      ...row,
                      items: row.items.map((item) =>
                          item.delivery_line_id === line
                              ? { ...item, quantity }
                              : item,
                      ),
                  }
                : row,
        ),
    }
    const destPackages = packing.packages.filter(
        (row) => row.destination_key === address,
    )
    if (destPackages.length === 0) return next

    const isSingleMergedOrSingleLine =
        destPackages.length === 1 &&
        (destPackages[0].items.length > 1 ||
            destPackages[0].id === `initial-${address}` ||
            destPackages[0].id === `merged-${address}` ||
            (previousDispatchRow?.items.length ?? 0) <= 1)

    let prevUnparseable = false
    try {
        compareDecimal(previousDispatchQty, "0", 6)
    } catch {
        prevUnparseable = true
    }

    if ((followSingle || prevUnparseable) && isSingleMergedOrSingleLine) {
        try {
            const items = dispatchItems(next, address)
            if (!items.length) {
                return {
                    ...next,
                    packages: next.packages.filter(
                        (row) => row.destination_key !== address,
                    ),
                }
            }
            return {
                ...next,
                packages: next.packages.map((row) =>
                    row.destination_key === address ? { ...row, items } : row,
                ),
            }
        } catch {
            return next
        }
    }

    if (destPackages.every((parcel) => parcel.items.length === 1)) {
        try {
            const cmpZero = compareDecimal(quantity, "0", 6)
            if (cmpZero < 0) return next
            const normalized = compactFixed(quantity)
            const owners = destPackages.filter(
                (parcel) => parcel.items[0].delivery_line_id === line,
            )
            if (owners.length === 1) {
                const owner = owners[0]
                let wasAligned = prevUnparseable
                if (!wasAligned) {
                    try {
                        wasAligned =
                            compareDecimal(
                                owner.items[0].quantity,
                                previousDispatchQty,
                                6,
                            ) === 0
                    } catch {
                        wasAligned = true
                    }
                }
                if (!wasAligned) return next
                if (cmpZero === 0) {
                    return {
                        ...next,
                        packages: next.packages.filter(
                            (row) => row.id !== owner.id,
                        ),
                    }
                }
                return {
                    ...next,
                    packages: next.packages.map((row) =>
                        row.id === owner.id
                            ? {
                                  ...row,
                                  items: [
                                      {
                                          delivery_line_id: line,
                                          quantity: normalized,
                                      },
                                  ],
                              }
                            : row,
                    ),
                }
            }
            if (owners.length === 0 && cmpZero > 0) {
                let wasZero = false
                try {
                    wasZero = compareDecimal(previousDispatchQty, "0", 6) === 0
                } catch {
                    wasZero = false
                }
                if (
                    wasZero &&
                    next.packages.length < MAX_PACKAGES &&
                    next.packages.reduce((s, p) => s + p.items.length, 0) <
                        MAX_PACKAGE_ITEMS
                ) {
                    const candidateId = `initial-${address}-${line}`
                    const id = next.packages.some(
                        (row) => row.id === candidateId,
                    )
                        ? crypto.randomUUID()
                        : candidateId
                    return {
                        ...next,
                        packages: [
                            ...next.packages,
                            {
                                id,
                                destination_key: address,
                                carrier: "",
                                tracking_no: "",
                                items: [
                                    {
                                        delivery_line_id: line,
                                        quantity: normalized,
                                    },
                                ],
                            },
                        ],
                    }
                }
            }
        } catch {
            return next
        }
    }

    return next
}

export function changePackageItem(
    items: PackingItem[],
    line: string,
    quantity: string,
): PackingItem[] {
    try {
        if (quantity.trim() && compareDecimal(quantity, "0", 6) === 0)
            return items.filter((item) => item.delivery_line_id !== line)
    } catch {
        /* 保留输入中的小数，统一校验提示。 */
    }
    return items.some((item) => item.delivery_line_id === line)
        ? items.map((item) =>
              item.delivery_line_id === line ? { ...item, quantity } : item,
          )
        : [...items, { delivery_line_id: line, quantity }]
}

/** 从指定包裹移出商品，原物流保留；一次性更新两个包裹，取消弹窗不改变草稿。 */
export function splitPackage(
    packing: DeliveryPacking,
    packageId: string,
    moved: PackingItem[],
    newId: string,
): DeliveryPacking {
    const source = packing.packages.find((row) => row.id === packageId)
    if (!source) throw new Error("原包裹已变化，请关闭后重试")
    if (packing.packages.length >= 100) throw new Error("最多登记100个包裹")
    const remaining = source.items
        .map((item) => {
            const quantity =
                moved.find(
                    (row) => row.delivery_line_id === item.delivery_line_id,
                )?.quantity ?? "0"
            if (
                compareDecimal(quantity, "0", 6) < 0 ||
                compareDecimal(quantity, item.quantity, 6) > 0
            )
                throw new Error("拆出数量须在0与原包裹数量之间")
            return {
                ...item,
                quantity: compactFixed(
                    subtractFixed(item.quantity, quantity, precision),
                ),
            }
        })
        .filter((item) => compareDecimal(item.quantity, "0", 6) > 0)
    if (
        new Set(moved.map((item) => item.delivery_line_id)).size !==
            moved.length ||
        moved.some(
            (item) =>
                !source.items.some(
                    (row) => row.delivery_line_id === item.delivery_line_id,
                ),
        )
    )
        throw new Error("商品不属于原包裹或重复")
    const items = moved
        .filter((item) => compareDecimal(item.quantity, "0", 6) > 0)
        .map((item) => ({ ...item, quantity: compactFixed(item.quantity) }))
    if (!items.length) throw new Error("请填写需要拆到新包裹的数量")
    if (!remaining.length)
        throw new Error("原包裹至少需保留一项商品；无需全部移到新包裹")
    const packages = [
        ...packing.packages.map((row) =>
            row.id === packageId ? { ...row, items: remaining } : row,
        ),
        {
            id: newId,
            destination_key: source.destination_key,
            carrier: "",
            tracking_no: "",
            items,
        },
    ]
    if (packages.flatMap((row) => row.items).length > 100)
        throw new Error("包裹商品明细行数超过100项，请减少拆分")
    return { ...packing, packages }
}
