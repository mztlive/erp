import { compareDecimal } from "@/lib/fixed-decimal"
import { findSourcingOption } from "./options"
import { formatQuantityUnits, quantityUnits } from "./quantity"
import {
    buildDefaultSourcingLines,
    optionCoversRemaining,
} from "./recommendation"
import type {
    SourcingLineInput,
    SourcingProductLine,
    SourcingSalesOrder,
} from "./types"
import { directOptionHasFreightExtra } from "./delivery-terms"

/** 复用当前参与范围的推荐结果；仅为仍采用推荐来源的采购行说明依据。 */
export function sourcingRecommendationReason(
    order: SourcingSalesOrder,
    product: SourcingProductLine,
    line: SourcingLineInput,
    lines: readonly SourcingLineInput[],
): { title: string; detail: string } | undefined {
    const option = findSourcingOption(product, line.basisId)
    if (!line.selected || option?.sourceType !== "PURCHASE") return undefined
    const included = new Set(
        lines
            .filter((entry) => entry.selected)
            .map((entry) => entry.salesOrderLineId),
    )
    const recommended = buildDefaultSourcingLines({
        ...order,
        lines: order.lines.filter((entry) =>
            included.has(entry.salesOrderLineId),
        ),
    }).filter((entry) => entry.salesOrderLineId === product.salesOrderLineId)
    if (!recommended.some((entry) => entry.basisId === option.basisId))
        return undefined

    const stockQuantity = recommended.reduce(
        (sum, entry) =>
            findSourcingOption(product, entry.basisId)?.sourceType ===
            "EXISTING_STOCK"
                ? sum + quantityUnits(entry.quantity)
                : sum,
        BigInt(0),
    )
    const remaining = formatQuantityUnits(
        quantityUnits(product.remainingQuantity) - stockQuantity,
    )
    const purchases = product.options.filter(
        (entry) =>
            entry.sourceType === "PURCHASE" &&
            !(
                entry.priceBasis === "BULK" &&
                entry.fulfillmentResponsibility === "SUPPLIER_DIRECT"
            ),
    )
    const firstPurchaseBasisId = recommended.find(
        (entry) =>
            findSourcingOption(product, entry.basisId)?.sourceType ===
            "PURCHASE",
    )?.basisId

    if (option.inquirySource) {
        const inquiryPeers = purchases.filter((entry) =>
            Boolean(entry.inquirySource),
        )
        if (inquiryPeers.length <= 1) {
            return {
                title: "优先沿用询价报价",
                detail: "销售单源自询价，当前仅此 1 项询价专项报价可用，系统自动优先带入。",
            }
        }
        if (option.basisId !== firstPurchaseBasisId) {
            return {
                title: "询价报价组合补缺",
                detail: "单一询价报价不足以覆盖全部需求，系统优先组合其余询价报价补足缺口。",
            }
        }
        try {
            const costs = inquiryPeers.map((entry) =>
                compareDecimal(entry.unitCostGross, option.unitCostGross, 4),
            )
            if (costs.every((cost) => cost >= 0)) {
                const tied = costs.filter((cost) => cost === 0).length > 1
                return {
                    title: tied ? "询价报价并列最低" : "询价报价最低",
                    detail: `销售单源自询价，系统优先在 ${inquiryPeers.length} 项询价报价中选择含税成本${tied ? "并列" : ""}最低的可用方案。`,
                }
            }
        } catch {
            // ignore and return generic inquiry reason
        }
        return {
            title: "优先沿用询价报价",
            detail: "销售单源自询价，系统按直发、覆盖与配送条件优先带入该询价专项报价。",
        }
    }

    if (
        recommended.some((entry) =>
            Boolean(findSourcingOption(product, entry.basisId)?.inquirySource),
        )
    ) {
        return {
            title: "询价余量由通用供给补缺",
            detail: "询价报价可供量已全部分配，剩余缺口由当前最优通用供给自动补足。",
        }
    }

    if (purchases.length === 1) {
        return {
            title: "当前唯一可用采购方案",
            detail: "当前数据中仅有这一项可用采购方案，系统自动带入。",
        }
    }

    const direct = option.fulfillmentResponsibility === "SUPPLIER_DIRECT"
    const covers = optionCoversRemaining(option, remaining)
    const freightExtra = directOptionHasFreightExtra(option, product)
    const peers = purchases.filter(
        (entry) =>
            (entry.fulfillmentResponsibility === "SUPPLIER_DIRECT") ===
                direct &&
            optionCoversRemaining(entry, remaining) === covers &&
            directOptionHasFreightExtra(entry, product) === freightExtra,
    )
    const scope = direct ? "优先选择供应商直发" : "当前无可用直发方案"
    const coverage = covers ? "可全量覆盖采购缺口" : "仅能部分覆盖采购缺口"
    const freight =
        direct &&
        purchases.some((entry) => directOptionHasFreightExtra(entry, product))
            ? freightExtra
                ? "；部分地址运费另计"
                : "；全部地址包邮优先"
            : ""
    const basis = `${scope}；${coverage}${freight}。`
    if (peers.length === 1) {
        return {
            title: direct ? "直发与供货数量优先" : "供货数量优先",
            detail: `${basis}当前仅这一项方案符合上述优先条件。`,
        }
    }

    try {
        const costs = peers.map((entry) =>
            compareDecimal(entry.unitCostGross, option.unitCostGross, 4),
        )
        if (costs.some((cost) => cost < 0)) return undefined
        const tied = costs.filter((cost) => cost === 0).length > 1
        const supplierCount = new Set(peers.map((entry) => entry.supplierId))
            .size
        return {
            title: tied ? "含税单价并列最低" : "含税单价最低",
            detail: `${basis}在同等条件的 ${supplierCount} 家供应商、${peers.length} 项可用方案中${tied ? "并列" : ""}最低。${tied ? "同价时依次比较交付日、可供量和供应商名称。" : ""}`,
        }
    } catch {
        return undefined
    }
}
