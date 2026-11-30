import {
    compactFixed,
    compareDecimal,
    formatScaled,
    parseDecimal,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import {
    MAX_PACKING_ITEM_LINKS,
    MAX_PACKING_PACKAGES,
    packingSum,
    unpackedItems,
    type DeliveryAddressSnapshot,
    type DeliveryPackage,
    type DeliveryPacking,
    type PackingItem,
} from "./delivery-packing"

const precision = { maxScale: 6, outputScale: 6 } as const
const MAX_PACKAGES = MAX_PACKING_PACKAGES
const MAX_PACKAGE_ITEMS = MAX_PACKING_ITEM_LINKS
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
    if (packing.packages.length >= MAX_PACKAGES) {
        throw new Error(`最多登记${MAX_PACKAGES}个包裹`)
    }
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
    if (packages.flatMap((row) => row.items).length > MAX_PACKAGE_ITEMS) {
        throw new Error(
            `包裹商品明细行数超过${MAX_PACKAGE_ITEMS}项，请减少拆分`,
        )
    }
    return { ...packing, packages }
}

function insertDestinationPackages(
    packing: DeliveryPacking,
    address: string,
    nextDestPackages: DeliveryPackage[],
): DeliveryPacking {
    const insertAt = packing.packages.findIndex(
        (row) => row.destination_key === address,
    )
    if (insertAt < 0) {
        return {
            ...packing,
            packages: [...packing.packages, ...nextDestPackages],
        }
    }
    const before = packing.packages
        .slice(0, insertAt)
        .filter((row) => row.destination_key !== address)
    const after = packing.packages
        .slice(insertAt)
        .filter((row) => row.destination_key !== address)
    return {
        ...packing,
        packages: [...before, ...nextDestPackages, ...after],
    }
}

function unallocatedMap(
    packing: DeliveryPacking,
    destKey: string,
): Map<string, string> {
    const map = new Map<string, string>()
    for (const entry of unpackedItems(packing, destKey)) {
        map.set(entry.delivery_line_id, compactFixed(entry.quantity))
    }
    return map
}

/** 将同地址已勾选的若干商品未装箱余量打成 1 个新包裹。 */
export function packItemsIntoNewPackage(
    packing: DeliveryPacking,
    destKey: string,
    lineIds: readonly string[],
    options?: {
        carrier?: string
        trackingNo?: string
        quantities?: ReadonlyMap<string, string>
        newId?: string
    },
): DeliveryPacking {
    if (packing.packages.length >= MAX_PACKAGES) {
        throw new Error(`最多登记${MAX_PACKAGES}个包裹`)
    }
    const remaining = unallocatedMap(packing, destKey)
    const seen = new Set<string>()
    const items: PackingItem[] = []
    for (const lineId of lineIds) {
        if (seen.has(lineId)) continue
        seen.add(lineId)
        const qty = options?.quantities?.get(lineId) ?? remaining.get(lineId)
        if (!qty) continue
        if (compareDecimal(qty, "0", 6) > 0) {
            items.push({
                delivery_line_id: lineId,
                quantity: compactFixed(qty),
            })
        }
    }
    if (!items.length) return packing
    const nextLinks =
        packing.packages.reduce((sum, row) => sum + row.items.length, 0) +
        items.length
    if (nextLinks > MAX_PACKAGE_ITEMS) {
        throw new Error(`包裹商品明细行数不能超过${MAX_PACKAGE_ITEMS}项`)
    }
    const newParcel: DeliveryPackage = {
        id: options?.newId ?? crypto.randomUUID(),
        destination_key: destKey,
        carrier: options?.carrier?.trim() ?? "",
        tracking_no: options?.trackingNo?.trim() ?? "",
        items,
    }
    return {
        ...packing,
        packages: [...packing.packages, newParcel],
    }
}

/** 将同地址若干商品装入已有包裹；同品自动叠加数量。 */
export function addItemsToExistingPackage(
    packing: DeliveryPacking,
    destKey: string,
    targetParcelId: string,
    lineIds: readonly string[],
    quantities?: ReadonlyMap<string, string>,
): DeliveryPacking {
    const target = packing.packages.find(
        (row) => row.id === targetParcelId && row.destination_key === destKey,
    )
    if (!target) return packing
    const remaining = unallocatedMap(packing, destKey)
    const nextItems = [...target.items]
    let changed = false
    const seen = new Set<string>()
    for (const lineId of lineIds) {
        if (seen.has(lineId)) continue
        seen.add(lineId)
        const addQty = quantities?.get(lineId) ?? remaining.get(lineId)
        if (!addQty || compareDecimal(addQty, "0", 6) <= 0) continue
        const existingIndex = nextItems.findIndex(
            (entry) => entry.delivery_line_id === lineId,
        )
        if (existingIndex >= 0) {
            nextItems[existingIndex] = {
                ...nextItems[existingIndex]!,
                quantity: compactFixed(
                    sumFixed(
                        [nextItems[existingIndex]!.quantity, addQty],
                        precision,
                    ),
                ),
            }
        } else {
            nextItems.push({
                delivery_line_id: lineId,
                quantity: compactFixed(addQty),
            })
        }
        changed = true
    }
    if (!changed) return packing
    const nextPackages = packing.packages.map((row) =>
        row.id === targetParcelId ? { ...row, items: nextItems } : row,
    )
    if (
        nextPackages.reduce((sum, row) => sum + row.items.length, 0) >
        MAX_PACKAGE_ITEMS
    ) {
        throw new Error(`包裹商品明细行数不能超过${MAX_PACKAGE_ITEMS}项`)
    }
    return { ...packing, packages: nextPackages }
}

/** 将同地址已勾选的若干商品未装箱余量各自拆成独立包裹。 */
export function packItemsIndividually(
    packing: DeliveryPacking,
    destKey: string,
    lineIds: readonly string[],
    options?: { carrier?: string },
): DeliveryPacking {
    const remaining = unallocatedMap(packing, destKey)
    const seen = new Set<string>()
    const created: DeliveryPackage[] = []
    for (const lineId of lineIds) {
        if (seen.has(lineId)) continue
        seen.add(lineId)
        const qty = remaining.get(lineId)
        if (!qty || compareDecimal(qty, "0", 6) <= 0) continue
        created.push({
            id: crypto.randomUUID(),
            destination_key: destKey,
            carrier: options?.carrier?.trim() ?? "",
            tracking_no: "",
            items: [{ delivery_line_id: lineId, quantity: compactFixed(qty) }],
        })
    }
    if (!created.length) return packing
    if (packing.packages.length + created.length > MAX_PACKAGES) {
        throw new Error(`包裹数量不能超过${MAX_PACKAGES}个`)
    }
    if (
        packing.packages.reduce((sum, row) => sum + row.items.length, 0) +
            created.length >
        MAX_PACKAGE_ITEMS
    ) {
        throw new Error(`包裹商品明细行数不能超过${MAX_PACKAGE_ITEMS}项`)
    }
    return {
        ...packing,
        packages: [...packing.packages, ...created],
    }
}

/** 按指定箱数精确均分总量，严格保证所有分箱之和等于总量。 */
export function splitQuantityByCount(total: string, count: number): string[] {
    if (!Number.isInteger(count) || count < 2 || count > 50) {
        throw new Error("拆箱数量须为 2 到 50 的整数")
    }
    const parsed = parseDecimal(total, { maxScale: 6 })
    if (parsed.unscaled <= BigInt(0)) {
        throw new Error("可拆数量必须大于0")
    }
    const countBig = BigInt(count)
    const base = parsed.unscaled / countBig
    const remainder = parsed.unscaled % countBig
    const parts: string[] = []
    for (let index = 0; index < count; index += 1) {
        const value = BigInt(index) < remainder ? base + BigInt(1) : base
        if (value <= BigInt(0)) {
            throw new Error("当前数量不足以拆分为指定包裹数")
        }
        parts.push(compactFixed(formatScaled(value, parsed.scale)))
    }
    return parts
}

/** 按每箱上限自动拆分总量，尾箱放余量，严格守恒。 */
export function splitQuantityByMaxPerBox(
    total: string,
    maxPerBox: string,
): string[] {
    const parsedTotal = parseDecimal(total, { maxScale: 6 })
    const parsedMax = parseDecimal(maxPerBox, { maxScale: 6 })
    if (parsedTotal.unscaled <= BigInt(0)) {
        throw new Error("可拆数量必须大于0")
    }
    if (parsedMax.unscaled <= BigInt(0)) {
        throw new Error("每箱数量上限必须大于0")
    }
    const scale = Math.max(parsedTotal.scale, parsedMax.scale)
    const scaleUp = (value: ReturnType<typeof parseDecimal>) =>
        value.scale === scale
            ? value.unscaled
            : value.unscaled * BigInt(10) ** BigInt(scale - value.scale)
    const totalUnscaled = scaleUp(parsedTotal)
    const maxUnscaled = scaleUp(parsedMax)
    if (maxUnscaled >= totalUnscaled) {
        throw new Error("每箱上限须小于可拆总量")
    }
    const boxCount = totalUnscaled / maxUnscaled
    const tail = totalUnscaled % maxUnscaled
    const totalBoxes = tail > BigInt(0) ? boxCount + BigInt(1) : boxCount
    if (totalBoxes > BigInt(50)) {
        throw new Error("单次拆箱不能超过 50 个包裹，请增大每箱数量")
    }
    const parts: string[] = []
    const fullBoxLabel = compactFixed(formatScaled(maxUnscaled, scale))
    for (let i = BigInt(0); i < boxCount; i += BigInt(1)) {
        parts.push(fullBoxLabel)
    }
    if (tail > BigInt(0)) {
        parts.push(compactFixed(formatScaled(tail, scale)))
    }
    return parts
}

/** 将某商品从指定单品包裹或未装箱余量拆分为多个包裹。 */
export function splitLineByParts(
    packing: DeliveryPacking,
    destKey: string,
    lineId: string,
    parts: readonly string[],
    options?: { sourceParcelId?: string; carrier?: string },
): DeliveryPacking {
    const normalizedParts = parts
        .map((part) => compactFixed(part))
        .filter((part) => compareDecimal(part, "0", 6) > 0)
    if (normalizedParts.length < 2) {
        throw new Error("至少需要拆分为 2 个大于0的包裹")
    }
    const partSum = compactFixed(sumFixed(normalizedParts, precision))
    if (options?.sourceParcelId) {
        const source = packing.packages.find(
            (row) =>
                row.id === options.sourceParcelId &&
                row.destination_key === destKey,
        )
        if (!source) throw new Error("原包裹已变化，请重试")
        if (
            source.items.length !== 1 ||
            source.items[0]!.delivery_line_id !== lineId
        ) {
            throw new Error("仅单品包裹支持按策略整包重拆")
        }
        if (compareDecimal(partSum, source.items[0]!.quantity, 6) !== 0) {
            throw new Error("拆箱数量之和必须等于原包裹数量")
        }
        const newCount = normalizedParts.length - 1
        if (packing.packages.length + newCount > MAX_PACKAGES) {
            throw new Error(`最多登记${MAX_PACKAGES}个包裹`)
        }
        const fallbackCarrier = options.carrier?.trim() ?? ""
        const created: DeliveryPackage[] = normalizedParts.map((qty, idx) =>
            idx === 0
                ? {
                      ...source,
                      carrier: source.carrier || fallbackCarrier,
                      items: [{ delivery_line_id: lineId, quantity: qty }],
                  }
                : {
                      id: crypto.randomUUID(),
                      destination_key: destKey,
                      carrier: source.carrier || fallbackCarrier,
                      tracking_no: "",
                      items: [{ delivery_line_id: lineId, quantity: qty }],
                  },
        )
        const nextPackages = packing.packages.flatMap((row) =>
            row.id === source.id ? created : [row],
        )
        if (
            nextPackages.reduce((sum, row) => sum + row.items.length, 0) >
            MAX_PACKAGE_ITEMS
        ) {
            throw new Error(
                `包裹商品明细行数超过${MAX_PACKAGE_ITEMS}项，请减少拆分`,
            )
        }
        return { ...packing, packages: nextPackages }
    }

    const remaining = unallocatedMap(packing, destKey).get(lineId) ?? "0"
    if (compareDecimal(partSum, remaining, 6) > 0) {
        throw new Error("拆箱数量之和超过当前未装箱余量")
    }
    if (packing.packages.length + normalizedParts.length > MAX_PACKAGES) {
        throw new Error(`最多登记${MAX_PACKAGES}个包裹`)
    }
    const created: DeliveryPackage[] = normalizedParts.map((qty) => ({
        id: crypto.randomUUID(),
        destination_key: destKey,
        carrier: options?.carrier?.trim() ?? "",
        tracking_no: "",
        items: [{ delivery_line_id: lineId, quantity: qty }],
    }))
    const nextPackages = [...packing.packages, ...created]
    if (
        nextPackages.reduce((sum, row) => sum + row.items.length, 0) >
        MAX_PACKAGE_ITEMS
    ) {
        throw new Error(
            `包裹商品明细行数超过${MAX_PACKAGE_ITEMS}项，请减少拆分`,
        )
    }
    return { ...packing, packages: nextPackages }
}

/** 合并同地址选中的 2+ 个包裹，自动汇总同类商品数量。 */
export function mergeSelectedPackages(
    packing: DeliveryPacking,
    destKey: string,
    parcelIds: readonly string[],
    preferredPrimaryId?: string,
): DeliveryPacking {
    const selectedSet = new Set(parcelIds)
    const selected = packing.packages.filter(
        (row) => row.destination_key === destKey && selectedSet.has(row.id),
    )
    if (selected.length < 2) return packing
    const primary =
        (preferredPrimaryId
            ? selected.find((row) => row.id === preferredPrimaryId)
            : undefined) ??
        selected.find((row) => row.tracking_no.trim() && row.carrier.trim()) ??
        selected.find((row) => row.tracking_no.trim() || row.carrier.trim()) ??
        selected[0]!
    const itemOrder: string[] = []
    const sums = new Map<string, string[]>()
    for (const parcel of selected) {
        for (const item of parcel.items) {
            const bucket = sums.get(item.delivery_line_id)
            if (bucket) {
                bucket.push(item.quantity)
            } else {
                itemOrder.push(item.delivery_line_id)
                sums.set(item.delivery_line_id, [item.quantity])
            }
        }
    }
    const mergedItems: PackingItem[] = itemOrder.map((lineId) => ({
        delivery_line_id: lineId,
        quantity: compactFixed(sumFixed(sums.get(lineId)!, precision)),
    }))
    const mergedParcel: DeliveryPackage = {
        ...primary,
        carrier:
            primary.carrier.trim() ||
            selected.find((row) => row.carrier.trim())?.carrier.trim() ||
            "",
        tracking_no:
            primary.tracking_no.trim() ||
            selected
                .find((row) => row.tracking_no.trim())
                ?.tracking_no.trim() ||
            "",
        items: mergedItems,
    }
    const destParcels = packing.packages
        .filter((row) => row.destination_key === destKey)
        .flatMap((row) => {
            if (row.id === selected[0]!.id) return [mergedParcel]
            if (selectedSet.has(row.id)) return []
            return [row]
        })
    return insertDestinationPackages(packing, destKey, destParcels)
}

/** 从包裹中移出指定商品（回到未装池）；源包裹无剩余商品时自动移除空包。 */
export function removeItemFromPackage(
    packing: DeliveryPacking,
    parcelId: string,
    lineId: string,
): DeliveryPacking {
    const parcel = packing.packages.find((row) => row.id === parcelId)
    if (!parcel) return packing
    const nextItems = parcel.items.filter(
        (item) => item.delivery_line_id !== lineId,
    )
    if (nextItems.length === 0) {
        return {
            ...packing,
            packages: packing.packages.filter((row) => row.id !== parcelId),
        }
    }
    return {
        ...packing,
        packages: packing.packages.map((row) =>
            row.id === parcelId ? { ...row, items: nextItems } : row,
        ),
    }
}

/** 将包裹内某商品移入同地址另一包裹（或全部数量移出后自动删空源包）。 */
export function movePackageItem(
    packing: DeliveryPacking,
    fromParcelId: string,
    toParcelId: string,
    lineId: string,
    quantity?: string,
): DeliveryPacking {
    if (fromParcelId === toParcelId) return packing
    const source = packing.packages.find((row) => row.id === fromParcelId)
    const target = packing.packages.find((row) => row.id === toParcelId)
    if (
        !source ||
        !target ||
        source.destination_key !== target.destination_key
    ) {
        return packing
    }
    const entry = source.items.find((item) => item.delivery_line_id === lineId)
    if (!entry) return packing
    const moveQty = compactFixed(quantity ?? entry.quantity)
    if (
        compareDecimal(moveQty, "0", 6) <= 0 ||
        compareDecimal(moveQty, entry.quantity, 6) > 0
    ) {
        throw new Error("转移数量须在 0 与原包裹数量之间")
    }
    const left = compactFixed(subtractFixed(entry.quantity, moveQty, precision))
    const nextSourceItems =
        compareDecimal(left, "0", 6) > 0
            ? source.items.map((item) =>
                  item.delivery_line_id === lineId
                      ? { ...item, quantity: left }
                      : item,
              )
            : source.items.filter((item) => item.delivery_line_id !== lineId)
    const existingTarget = target.items.find(
        (item) => item.delivery_line_id === lineId,
    )
    const nextTargetItems = existingTarget
        ? target.items.map((item) =>
              item.delivery_line_id === lineId
                  ? {
                        ...item,
                        quantity: compactFixed(
                            sumFixed([item.quantity, moveQty], precision),
                        ),
                    }
                  : item,
          )
        : [...target.items, { delivery_line_id: lineId, quantity: moveQty }]
    const nextPackages = packing.packages.flatMap((row) => {
        if (row.id === fromParcelId) {
            return nextSourceItems.length
                ? [{ ...row, items: nextSourceItems }]
                : []
        }
        if (row.id === toParcelId) {
            return [{ ...row, items: nextTargetItems }]
        }
        return [row]
    })
    if (
        nextPackages.reduce((sum, row) => sum + row.items.length, 0) >
        MAX_PACKAGE_ITEMS
    ) {
        throw new Error(`包裹商品明细行数超过${MAX_PACKAGE_ITEMS}项`)
    }
    return { ...packing, packages: nextPackages }
}

/** 原地配平自愈：按最新本次发货量，从该商品所在最后一个包裹起倒序扣减超装数量。 */
export function rebalanceOverpackedLine(
    packing: DeliveryPacking,
    destKey: string,
    lineId: string,
): DeliveryPacking {
    const balance = allocationBalance(packing, destKey, lineId)
    if (compareDecimal(balance.remaining, "0", 6) >= 0) return packing
    let excess = compactFixed(subtractFixed("0", balance.remaining, precision))
    const nextPackages = [...packing.packages]
    for (let idx = nextPackages.length - 1; idx >= 0; idx -= 1) {
        if (compareDecimal(excess, "0", 6) <= 0) break
        const parcel = nextPackages[idx]!
        if (parcel.destination_key !== destKey) continue
        const item = parcel.items.find(
            (entry) => entry.delivery_line_id === lineId,
        )
        if (!item) continue
        const cmp = compareDecimal(item.quantity, excess, 6)
        if (cmp > 0) {
            const nextQty = compactFixed(
                subtractFixed(item.quantity, excess, precision),
            )
            nextPackages[idx] = {
                ...parcel,
                items: parcel.items.map((entry) =>
                    entry.delivery_line_id === lineId
                        ? { ...entry, quantity: nextQty }
                        : entry,
                ),
            }
            excess = "0"
        } else {
            excess = compactFixed(
                subtractFixed(excess, item.quantity, precision),
            )
            nextPackages[idx] = {
                ...parcel,
                items: parcel.items.filter(
                    (entry) => entry.delivery_line_id !== lineId,
                ),
            }
        }
    }
    return {
        ...packing,
        packages: nextPackages.filter((row) => row.items.length > 0),
    }
}

/** 从指定包裹拆分到新包裹或转移到同地址已有包裹。 */
export function splitPackageToTarget(
    packing: DeliveryPacking,
    sourceParcelId: string,
    moved: PackingItem[],
    target:
        | { mode: "new"; newId: string; carrier?: string }
        | { mode: "existing"; targetParcelId: string },
): DeliveryPacking {
    if (target.mode === "new") {
        const next = splitPackage(packing, sourceParcelId, moved, target.newId)
        if (!target.carrier?.trim()) return next
        return {
            ...next,
            packages: next.packages.map((row) =>
                row.id === target.newId
                    ? { ...row, carrier: target.carrier!.trim() }
                    : row,
            ),
        }
    }
    const source = packing.packages.find((row) => row.id === sourceParcelId)
    const destParcel = packing.packages.find(
        (row) => row.id === target.targetParcelId,
    )
    if (!source || !destParcel || source.id === destParcel.id) {
        throw new Error("目标包裹无效，请重新选择")
    }
    if (source.destination_key !== destParcel.destination_key) {
        throw new Error("禁止跨收货地址合并包裹")
    }
    let current = packing
    let movedAny = false
    for (const item of moved) {
        if (compareDecimal(item.quantity, "0", 6) <= 0) continue
        movedAny = true
        current = movePackageItem(
            current,
            sourceParcelId,
            target.targetParcelId,
            item.delivery_line_id,
            item.quantity,
        )
    }
    if (!movedAny) {
        throw new Error("请填写需要移出的商品数量")
    }
    return current
}

/** 根据常见物流单号前缀/规则猜测承运商（返回 CARRIER_OPTIONS 的稳定 value）。 */
export function guessCarrierFromTrackingNo(trackingNo: string): string | null {
    const code = trackingNo.trim().toUpperCase()
    if (!code) return null
    if (/^SF\d{10,}$/.test(code)) return "顺丰速运"
    if (/^(?:JD|JDV|JDVA|JDX|JDA)\d{8,}/.test(code)) return "京东物流"
    if (/^(?:YT|YTO)\d{8,}/.test(code)) return "圆通速递"
    if (/^(?:ZT|ZTO)\d{8,}/.test(code) || /^(?:73|75|78)\d{12}$/.test(code)) {
        return "中通快递"
    }
    if (/^(?:DP|DPK)\d{8,}/.test(code)) return "德邦物流"
    return null
}

export type BatchPastePreviewRow = {
    parcelId: string
    parcelNo: number
    destinationKey: string
    recipient: string
    carrier: string
    carrierGuessed: boolean
    trackingNo: string
    conflict?: string
}

/** 解析批量粘贴的物流单号文本并预览填充结果。 */
export function previewBatchPasteTracking(
    packing: DeliveryPacking,
    source: DeliveryAddressSnapshot,
    destKeys: readonly string[],
    rawText: string,
    options: {
        onlyEmpty: boolean
        autoDetectCarrier?: boolean
        defaultCarrier?: string
        parcelNumbers?: ReadonlyMap<string, number>
    },
): {
    rows: BatchPastePreviewRow[]
    nextPacking: DeliveryPacking
    unmatchedLines: number
} {
    const lines = rawText
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean)
    const parsedEntries = lines.map((line) => {
        const tabParts = line
            .split(/[\t,，;；]+/)
            .map((part) => part.trim())
            .filter(Boolean)
        if (tabParts.length >= 2) {
            return {
                explicitCarrier: tabParts[0]!,
                trackingNo: tabParts[1]!,
            }
        }
        const spaceParts = line.split(/\s+/).filter(Boolean)
        if (spaceParts.length >= 2) {
            return {
                explicitCarrier: spaceParts[0]!,
                trackingNo: spaceParts[1]!,
            }
        }
        return {
            explicitCarrier: "",
            trackingNo: line,
        }
    })

    const targetKeySet = new Set(destKeys)
    const recipientByDest = new Map(
        source.destinations.map((dest) => [
            dest.key,
            dest.recipient || "收货地址",
        ]),
    )
    const targetParcels = packing.packages.filter(
        (parcel) =>
            targetKeySet.has(parcel.destination_key) &&
            (!options.onlyEmpty || !parcel.tracking_no.trim()),
    )

    const existingKeys = new Set<string>()
    for (const parcel of packing.packages) {
        if (targetParcels.some((t) => t.id === parcel.id)) continue
        const c = parcel.carrier.trim()
        const t = parcel.tracking_no.trim()
        if (c && t) existingKeys.add(`${c}\0${t}`)
    }

    const rows: BatchPastePreviewRow[] = []
    const patchMap = new Map<string, { carrier: string; tracking_no: string }>()
    const assignedKeys = new Set<string>()

    const autoDetectCarrier = options.autoDetectCarrier ?? true
    const limit = Math.min(targetParcels.length, parsedEntries.length)
    for (let idx = 0; idx < limit; idx += 1) {
        const parcel = targetParcels[idx]!
        const entry = parsedEntries[idx]!
        const guessed =
            !entry.explicitCarrier &&
            (autoDetectCarrier || !parcel.carrier.trim())
                ? guessCarrierFromTrackingNo(entry.trackingNo)
                : null
        const carrier =
            entry.explicitCarrier ||
            (autoDetectCarrier ? guessed : null) ||
            parcel.carrier.trim() ||
            guessed ||
            options.defaultCarrier?.trim() ||
            ""
        const key =
            carrier && entry.trackingNo ? `${carrier}\0${entry.trackingNo}` : ""
        let conflict: string | undefined
        if (!carrier) {
            conflict = "缺少物流公司"
        } else if (existingKeys.has(key) || assignedKeys.has(key)) {
            conflict = "单号重复"
        }
        if (key) assignedKeys.add(key)

        rows.push({
            parcelId: parcel.id,
            parcelNo: options.parcelNumbers?.get(parcel.id) ?? idx + 1,
            destinationKey: parcel.destination_key,
            recipient:
                recipientByDest.get(parcel.destination_key) ?? "收货地址",
            carrier,
            carrierGuessed: Boolean(
                guessed && carrier === guessed && !entry.explicitCarrier,
            ),
            trackingNo: entry.trackingNo,
            conflict,
        })
        patchMap.set(parcel.id, {
            carrier,
            tracking_no: entry.trackingNo,
        })
    }

    const nextPacking: DeliveryPacking = {
        ...packing,
        packages: packing.packages.map((parcel) => {
            const patch = patchMap.get(parcel.id)
            return patch ? { ...parcel, ...patch } : parcel
        }),
    }

    return {
        rows,
        nextPacking,
        unmatchedLines: Math.max(
            0,
            parsedEntries.length - targetParcels.length,
        ),
    }
}
