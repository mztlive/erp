import { compareDecimal, formatScaled } from "@/lib/fixed-decimal"
import { sourcingQuantityStep } from "../sourcing-quantity"
import {
    defaultDeliveryCoversQuantity,
    remainingDeliveryAllocations,
} from "./delivery"
import {
    addressDeliverable,
    addressDeliveryTerm,
    directOptionHasFreightExtra,
    directOptionUndeliverable,
} from "./delivery-terms"
import { formatQuantityUnits, minimumUnits, quantityUnits } from "./quantity"
import type {
    SourcingLineInput,
    SourcingProductLine,
    SourcingSalesOrder,
    SourcingSupplierOption,
} from "./types"

/**
 * 为当前销售单生成默认供给分配：现有库存 > 询价报价 > 通用供给，不足时自动多源拆分补足。
 *
 * @param order 当前选源销售单。
 * @returns 可写入表单的选源行。
 */
export function buildDefaultSourcingLines(
    order?: SourcingSalesOrder,
): SourcingLineInput[] {
    if (!order) return []
    const stockCapacity = new Map<string, bigint>()
    const result: SourcingLineInput[] = []
    for (const line of order.lines) {
        const stock = allocateExistingStock(line, stockCapacity)
        for (const allocation of stock.lines) result.push(allocation)
        const purchases = allocatePurchaseResidualLines(
            line,
            stock.remaining,
            stock.lines.length,
            stock.lines.length,
        )
        for (const purchase of purchases) result.push(purchase)
        if (
            !result.some(
                (input) => input.salesOrderLineId === line.salesOrderLineId,
            )
        ) {
            result.push({
                rowKey: `${line.salesOrderLineId}:0`,
                salesOrderLineId: line.salesOrderLineId,
                selected: true,
                quantity: line.remainingQuantity,
                basisId: "",
                targetWarehouseId: "",
                targetWarehouseName: "",
                expectedDeliveryDate: line.deliveryDeadline,
            })
        }
    }
    return result
}

/** 按库存覆盖量分配一条销售明细；容量表在整张销售单内共用。 */
function allocateExistingStock(
    line: SourcingProductLine,
    stockCapacity: Map<string, bigint>,
): { lines: SourcingLineInput[]; remaining: bigint } {
    let remaining = quantityUnits(line.remainingQuantity)
    const lines: SourcingLineInput[] = []
    const stockOptions = line.options
        .filter((option) => option.sourceType === "EXISTING_STOCK")
        .sort(compareStockOptions)
    for (const option of stockOptions) {
        if (remaining <= BigInt(0)) break
        const sourceCapacity =
            stockCapacity.get(option.basisId) ??
            quantityUnits(
                option.sourceAvailableQuantity ?? option.maxCreateQuantity,
            )
        const allocated = minimumUnits(
            remaining,
            sourceCapacity,
            quantityUnits(option.maxCreateQuantity),
        )
        if (allocated <= BigInt(0)) continue
        lines.push(
            sourcingInput(
                line.salesOrderLineId,
                lines.length,
                option,
                allocated,
            ),
        )
        remaining -= allocated
        stockCapacity.set(option.basisId, sourceCapacity - allocated)
    }
    return { lines, remaining }
}

/**
 * 对库存分配后的剩余缺口按「询价报价 > 通用供给」优先推荐采购；
 * 单个方案不足以覆盖缺口时自动拆给次优方案继续补足，并防止同报价/同供给跨履约方式重复占用。
 */
export function allocatePurchaseResidualLines(
    line: SourcingProductLine,
    remaining: bigint,
    startIndex: number,
    stockCount = startIndex,
): SourcingLineInput[] {
    const stepStr = sourcingQuantityStep(line.quantityScale)
    const stepUnits = stepStr ? quantityUnits(stepStr) : BigInt(1)
    if (remaining < stepUnits) return []

    const remainingAddressRows =
        line.deliveryAllocations.length > 0
            ? remainingDeliveryAllocations(line)
            : []
    const addressRemainingUnits = remainingAddressRows.map((row) =>
        quantityUnits(row.quantity),
    )

    const usedBasisIds = new Set<string>()
    const poolRemaining = new Map<string, bigint>()
    const result: SourcingLineInput[] = []

    while (remaining >= stepUnits) {
        const candidates = line.options
            .filter(
                (option) =>
                    option.sourceType === "PURCHASE" &&
                    !usedBasisIds.has(option.basisId) &&
                    // 集采直发须与供应商确认集采订单，不自动推荐，由采购按需改选。
                    !(
                        option.priceBasis === "BULK" &&
                        option.fulfillmentResponsibility === "SUPPLIER_DIRECT"
                    ) &&
                    !directOptionUndeliverable(option, line),
            )
            .map((option) => {
                const poolKey = optionPoolKey(option)
                const poolCap =
                    poolRemaining.get(poolKey) ??
                    quantityUnits(option.maxCreateQuantity)
                const capacity = purchaseStepCapacity(
                    remaining,
                    poolCap,
                    stepUnits,
                    option,
                    remainingAddressRows,
                    addressRemainingUnits,
                )
                return { option, poolKey, poolCap, capacity }
            })
            .filter(({ capacity }) => capacity > BigInt(0))

        if (candidates.length === 0) break

        const purchase = pickBestSourcingOption(
            candidates.map(({ option }) => option),
            formatScaled(remaining, 6),
            line,
        )
        if (!purchase) break

        const chosen = candidates.find(
            ({ option }) => option.basisId === purchase.basisId,
        )
        if (!chosen) break

        let allocated = chosen.capacity
        let assignedRows: typeof remainingAddressRows | undefined

        if (
            purchase.fulfillmentResponsibility === "SUPPLIER_DIRECT" &&
            remainingAddressRows.length > 0
        ) {
            const allocation = allocateDirectAddresses(
                purchase,
                allocated,
                stepUnits,
                remainingAddressRows,
                addressRemainingUnits,
            )
            allocated = allocation.allocated
            assignedRows = allocation.rows
            if (allocated <= BigInt(0)) break
        }

        result.push(
            sourcingInput(
                line.salesOrderLineId,
                startIndex + result.length,
                purchase,
                allocated,
                assignedRows,
            ),
        )
        usedBasisIds.add(purchase.basisId)
        poolRemaining.set(chosen.poolKey, chosen.poolCap - allocated)
        remaining -= allocated
    }

    if (
        stockCount === 0 &&
        result.length === 1 &&
        result[0]?.deliveryAllocations &&
        defaultDeliveryCoversQuantity(line, {
            ...result[0],
            deliveryAllocations: undefined,
        })
    ) {
        result[0] = { ...result[0], deliveryAllocations: undefined }
    }

    return result
}

function optionPoolKey(option: SourcingSupplierOption): string {
    if (option.inquirySource) {
        return `inquiry:${option.inquirySource.quote_revision_id}`
    }
    return `offering:${option.delivery?.supplierOfferingId || option.supplierId}`
}

function purchaseStepCapacity(
    remaining: bigint,
    poolCap: bigint,
    stepUnits: bigint,
    option: SourcingSupplierOption,
    remainingAddressRows: ReturnType<typeof remainingDeliveryAllocations>,
    addressRemainingUnits: readonly bigint[],
): bigint {
    if (
        option.fulfillmentResponsibility === "SUPPLIER_DIRECT" &&
        remainingAddressRows.length > 0
    ) {
        let deliverableUnits = BigInt(0)
        for (let i = 0; i < remainingAddressRows.length; i += 1) {
            if (
                !addressDeliverable(
                    option,
                    remainingAddressRows[i]!.region_code,
                )
            )
                continue
            deliverableUnits +=
                (addressRemainingUnits[i]! / stepUnits) * stepUnits
        }
        const raw = minimumUnits(remaining, poolCap, deliverableUnits)
        return (raw / stepUnits) * stepUnits
    }
    const raw = minimumUnits(remaining, poolCap)
    return (raw / stepUnits) * stepUnits
}

function allocateDirectAddresses(
    option: SourcingSupplierOption,
    targetAllocated: bigint,
    stepUnits: bigint,
    remainingAddressRows: ReturnType<typeof remainingDeliveryAllocations>,
    addressRemainingUnits: bigint[],
): {
    allocated: bigint
    rows: ReturnType<typeof remainingDeliveryAllocations>
} {
    const orderedIndexes = remainingAddressRows
        .map((row, index) => ({
            index,
            deliverable: addressDeliverable(option, row.region_code),
            freightExtra:
                addressDeliveryTerm(option, row.region_code) ===
                "FREIGHT_EXTRA",
        }))
        .filter(
            (item) =>
                item.deliverable &&
                addressRemainingUnits[item.index]! >= stepUnits,
        )
        .sort((a, b) =>
            a.freightExtra === b.freightExtra ? 0 : a.freightExtra ? 1 : -1,
        )

    const takenByIndex = new Map<number, bigint>()
    let need = targetAllocated
    let totalTaken = BigInt(0)

    for (const item of orderedIndexes) {
        if (need < stepUnits) break
        const avail = addressRemainingUnits[item.index]!
        const rawTake = minimumUnits(avail, need)
        const take = (rawTake / stepUnits) * stepUnits
        if (take <= BigInt(0)) continue
        addressRemainingUnits[item.index] = avail - take
        takenByIndex.set(item.index, take)
        totalTaken += take
        need -= take
    }

    const rows = remainingAddressRows.map((row, index) => ({
        ...row,
        quantity: formatQuantityUnits(takenByIndex.get(index) ?? BigInt(0)),
    }))
    return { allocated: totalTaken, rows }
}

/** 把推荐供给与定点数量投影为表单行。 */
const sourcingInput = (
    salesOrderLineId: string,
    index: number,
    option: SourcingSupplierOption,
    quantity: bigint,
    deliveryAllocations?: SourcingLineInput["deliveryAllocations"],
): SourcingLineInput => ({
    rowKey: `${salesOrderLineId}:${index}`,
    salesOrderLineId,
    selected: true,
    quantity: formatQuantityUnits(quantity),
    basisId: option.basisId,
    targetWarehouseId: "",
    targetWarehouseName: "",
    expectedDeliveryDate: option.expectedDeliveryDate,
    ...(deliveryAllocations ? { deliveryAllocations } : {}),
})

/** 现有库存推荐按可覆盖量降序，再按仓库名称稳定排序。 */
const compareStockOptions = (
    left: SourcingSupplierOption,
    right: SourcingSupplierOption,
): number => {
    const quantity = compareDecimalSafe(
        right.maxCreateQuantity,
        left.maxCreateQuantity,
        6,
    )
    if (quantity !== 0) return quantity
    return (left.warehouseName ?? left.supplierName).localeCompare(
        right.warehouseName ?? right.supplierName,
        "zh-CN",
    )
}

/**
 * 为一条销售明细选出最优供给。
 *
 * 排序：现有库存优先；采购方案中询价报价优先于通用供给，再按供应商直发、
 * 代发优先于集采直发、剩余数量覆盖能力、全部地址包邮、含税成本、交期、可创建量与供给方名称。
 *
 * @param options 该明细的可用供给。
 * @param remainingQuantity 销售剩余待分配数量；缺省时不比较覆盖能力。
 * @param product 所属明细；提供时比较直发方案是否全部地址包邮。
 * @returns 最优选项；无合格供给时为空。
 */
export function pickBestSourcingOption(
    options: readonly SourcingSupplierOption[],
    remainingQuantity?: string,
    product?: SourcingProductLine,
): SourcingSupplierOption | undefined {
    if (options.length === 0) return undefined
    return [...options].sort((left, right) => {
        if (left.sourceType !== right.sourceType) {
            return left.sourceType === "EXISTING_STOCK" ? -1 : 1
        }
        if (left.sourceType === "PURCHASE") {
            const leftInquiry = Boolean(left.inquirySource)
            const rightInquiry = Boolean(right.inquirySource)
            if (leftInquiry !== rightInquiry) return leftInquiry ? -1 : 1
            const leftDirect =
                left.fulfillmentResponsibility === "SUPPLIER_DIRECT"
            const rightDirect =
                right.fulfillmentResponsibility === "SUPPLIER_DIRECT"
            if (leftDirect !== rightDirect) return leftDirect ? -1 : 1
            if (leftDirect && rightDirect) {
                const leftBulk = left.priceBasis === "BULK"
                const rightBulk = right.priceBasis === "BULK"
                if (leftBulk !== rightBulk) return leftBulk ? 1 : -1
            }
        }
        const leftCovers = optionCoversRemaining(left, remainingQuantity)
        const rightCovers = optionCoversRemaining(right, remainingQuantity)
        if (leftCovers !== rightCovers) return leftCovers ? -1 : 1
        if (product) {
            // 运费金额未知，全部地址包邮的方案优先于含运费另计的方案。
            const leftExtra = directOptionHasFreightExtra(left, product)
            const rightExtra = directOptionHasFreightExtra(right, product)
            if (leftExtra !== rightExtra) return leftExtra ? 1 : -1
        }
        const cost = compareDecimalSafe(
            left.unitCostGross,
            right.unitCostGross,
            4,
        )
        if (cost !== 0) return cost
        const leftDate = left.expectedDeliveryDate.trim()
        const rightDate = right.expectedDeliveryDate.trim()
        if (leftDate && rightDate) {
            const dateCmp = leftDate.localeCompare(rightDate)
            if (dateCmp !== 0) return dateCmp
        } else if (leftDate) return -1
        else if (rightDate) return 1
        const quantity = compareDecimalSafe(
            right.maxCreateQuantity,
            left.maxCreateQuantity,
            6,
        )
        if (quantity !== 0) return quantity
        const nameCmp = left.supplierName.localeCompare(
            right.supplierName,
            "zh-CN",
        )
        if (nameCmp !== 0) return nameCmp
        return left.basisId.localeCompare(right.basisId, "en")
    })[0]
}

/** 只重新推荐参与本次分配的商品；暂停的商品保留完整方案且不占推荐库存。 */
export function assignBestSourcingOptions(
    order: SourcingSalesOrder | undefined,
    lines: readonly SourcingLineInput[],
): SourcingLineInput[] {
    if (!order) return lines.map((line) => ({ ...line }))
    const included = new Set(
        lines
            .filter((line) => line.selected)
            .map((line) => line.salesOrderLineId),
    )
    const recommended = buildDefaultSourcingLines({
        ...order,
        lines: order.lines.filter((product) =>
            included.has(product.salesOrderLineId),
        ),
    })
    return order.lines.flatMap((product) => {
        const current = lines.filter(
            (line) => line.salesOrderLineId === product.salesOrderLineId,
        )
        const next = recommended.filter(
            (line) => line.salesOrderLineId === product.salesOrderLineId,
        )
        return included.has(product.salesOrderLineId) &&
            next.some((line) => line.basisId)
            ? next
            : current.map((line) => ({ ...line }))
    })
}

export function optionCoversRemaining(
    option: SourcingSupplierOption,
    remainingQuantity: string | undefined,
): boolean {
    if (!remainingQuantity) return true
    try {
        return (
            compareDecimal(option.maxCreateQuantity, remainingQuantity, 6) >= 0
        )
    } catch {
        return false
    }
}

function compareDecimalSafe(
    left: string,
    right: string,
    maxScale: number,
): -1 | 0 | 1 {
    try {
        return compareDecimal(left, right, maxScale)
    } catch {
        return left.localeCompare(right, "en") as -1 | 0 | 1
    }
}
