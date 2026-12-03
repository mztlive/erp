import {
    multiplyFixed,
    splitGrossByPercentRate,
    sumFixed,
} from "@/lib/fixed-decimal"
import { inputTaxRatePercent } from "@/features/purchase-orders/lib/input-tax-rate"
import { sourcingDeliveryAllocations } from "./delivery"
import { findSourcingOption } from "./options"
import type {
    PurchaseOrderPreview,
    PurchaseOrderPreviewLine,
    SourcingLineInput,
    SourcingProductLine,
    SourcingSalesOrder,
    SourcingSupplierOption,
    StockAllocationPreviewLine,
} from "./types"
import { sourcingRouteLabel } from "./delivery-terms"

type PreviewGroup = {
    preview: Omit<PurchaseOrderPreview, "lines" | "totals">
    lines: PurchaseOrderPreviewLine[]
}

/**
 * 把已选定履约方案的明细按 §7.4 拆分维度预览成多张采购单。
 *
 * @param order 当前选源销售单。
 * @param lines 表单选源行。
 * @returns 按表头条件合单的预览单，每张采购单只包含一次同一销售明细。
 */
export function buildPurchaseOrderPreviews(
    order: SourcingSalesOrder | undefined,
    lines: readonly SourcingLineInput[],
): PurchaseOrderPreview[] {
    if (!order) return []
    const groups = new Map<string, PreviewGroup[]>()
    const selectedByLine = new Map<string, SourcingLineInput[]>()
    for (const input of lines) {
        if (!input.selected || !input.basisId) continue
        const selected = selectedByLine.get(input.salesOrderLineId)
        if (selected) selected.push(input)
        else selectedByLine.set(input.salesOrderLineId, [input])
    }
    // 同一销售明细拆到多个来源时，与正式建单采用相同的选源顺序。
    const selected = Array.from(selectedByLine.values()).flatMap((inputs) =>
        inputs.sort((left, right) => left.basisId.localeCompare(right.basisId)),
    )
    for (const input of selected) {
        const product = order.lines.find(
            (line) => line.salesOrderLineId === input.salesOrderLineId,
        )
        const option = findSourcingOption(product, input.basisId)
        if (!product || !option) continue
        if (option.sourceType === "EXISTING_STOCK") continue
        const previewLine = purchasePreviewLine(product, option, input)
        const key = [
            option.supplierId,
            option.purchaseType,
            option.paymentTermCode,
            option.fulfillmentResponsibility,
            option.priceBasis ?? "",
            input.targetWarehouseId,
        ].join("|")
        const orders = groups.get(key) ?? []
        const existing = orders.find(
            (group) =>
                group.lines.at(-1)?.salesOrderLineId !== input.salesOrderLineId,
        )
        if (existing) {
            existing.lines.push(previewLine)
            continue
        }
        const orderKey = orders.length
            ? `${key}|${input.salesOrderLineId}|${input.basisId}`
            : key
        orders.push(purchasePreviewGroup(orderKey, option, input, previewLine))
        groups.set(key, orders)
    }
    return Array.from(groups.values()).flatMap((orders) =>
        orders.map((group) => ({
            ...group.preview,
            lines: group.lines,
            totals: sumPreviewTotals(group.lines),
        })),
    )
}

/** 预览金额按行先舍入；表头只汇总已舍入结果。 */
function purchasePreviewLine(
    product: SourcingProductLine,
    option: SourcingSupplierOption,
    input: SourcingLineInput,
): PurchaseOrderPreviewLine {
    const amounts = previewLineAmounts(
        option.unitCostGross,
        option.inputTaxRate,
        input.quantity,
    )
    return {
        salesOrderLineId: product.salesOrderLineId,
        deliveryAllocations: sourcingDeliveryAllocations(product, input),
        itemName: product.itemName,
        itemSku: product.itemSku,
        unit: product.unitName ?? "",
        quantity: input.quantity.trim(),
        unitCostGross: option.unitCostGross,
        inputTaxRate: option.inputTaxRate,
        expectedDeliveryDate: input.expectedDeliveryDate,
        grossAmount: amounts.gross,
        netAmount: amounts.net,
        taxAmount: amounts.tax,
    }
}

/** 新分组保留首行方案身份，只有入仓采购显示目标仓资料。 */
function purchasePreviewGroup(
    key: string,
    option: SourcingSupplierOption,
    input: SourcingLineInput,
    line: PurchaseOrderPreviewLine,
): PreviewGroup {
    return {
        preview: {
            key,
            supplierId: option.supplierId,
            supplierName: option.supplierName,
            purchaseType: option.purchaseType,
            fulfillmentResponsibility: option.fulfillmentResponsibility,
            routeLabel: sourcingRouteLabel(option),
            paymentTermCode: option.paymentTermCode,
            paymentTermLabel: option.paymentTermLabel,
            workItemId: option.workItemId,
            basisId: option.basisId,
            targetWarehouseId:
                option.fulfillmentResponsibility === "WAREHOUSE"
                    ? input.targetWarehouseId || undefined
                    : undefined,
            targetWarehouseName:
                option.fulfillmentResponsibility === "WAREHOUSE"
                    ? input.targetWarehouseName || undefined
                    : undefined,
        },
        lines: [line],
    }
}

/** 把已选现有库存方案投影为确认清单。 */
export function buildStockAllocationPreviews(
    order: SourcingSalesOrder | undefined,
    lines: readonly SourcingLineInput[],
): StockAllocationPreviewLine[] {
    if (!order) return []
    return lines.flatMap((input) => {
        if (!input.selected || !input.basisId) return []
        const product = order.lines.find(
            (line) => line.salesOrderLineId === input.salesOrderLineId,
        )
        const option = findSourcingOption(product, input.basisId)
        if (!product || option?.sourceType !== "EXISTING_STOCK") return []
        return [
            {
                salesOrderLineId: product.salesOrderLineId,
                deliveryAllocations: sourcingDeliveryAllocations(
                    product,
                    input,
                ),
                itemName: product.itemName,
                warehouseName:
                    option.warehouseName ?? option.supplierName ?? "公司仓库",
                quantity: input.quantity.trim(),
                unit: product.unitName ?? "",
            },
        ]
    })
}

/**
 * 按含税成本和进项税率预估一行金额。
 *
 * @param unitCostGross 含税成本。
 * @param inputTaxRate 进项税率（小数，如 `0.13`）。
 * @param quantity 本次分配数量。
 * @returns 行含税、不含税和税额；非法数值时返回零。
 */
export function previewLineAmounts(
    unitCostGross: string,
    inputTaxRate: string,
    quantity: string,
): { gross: string; net: string; tax: string } {
    try {
        const gross = multiplyFixed(unitCostGross, quantity, {
            leftMaxScale: 4,
            rightMaxScale: 6,
            outputScale: 2,
        })
        const taxRatePercent = inputTaxRatePercent(inputTaxRate)
        return splitGrossByPercentRate(gross, taxRatePercent)
    } catch {
        return { gross: "0.00", net: "0.00", tax: "0.00" }
    }
}

/**
 * 汇总预览行已舍入金额。
 *
 * @param lines 预览明细。
 * @returns 表头含税、不含税和税额。
 */
export function sumPreviewTotals(lines: readonly PurchaseOrderPreviewLine[]): {
    gross: string
    net: string
    tax: string
} {
    return {
        gross: sumFixed(
            lines.map((line) => line.grossAmount),
            { maxScale: 2, outputScale: 2 },
        ),
        net: sumFixed(
            lines.map((line) => line.netAmount),
            { maxScale: 2, outputScale: 2 },
        ),
        tax: sumFixed(
            lines.map((line) => line.taxAmount),
            { maxScale: 2, outputScale: 2 },
        ),
    }
}
