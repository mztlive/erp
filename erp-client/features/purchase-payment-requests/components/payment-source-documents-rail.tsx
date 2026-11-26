"use client"

import { useEffect, useState } from "react"
import {
    ArrowRightIcon,
    CrosshairIcon,
    FileCheck2Icon,
    Maximize2Icon,
    PaperclipIcon,
} from "lucide-react"
import {
    MoneyValue,
    QuantityValue,
    RateValue,
    detailWorkspaceStyles,
} from "@/components/business"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, minFixed } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { fulfillmentLabel } from "../lib/review"
import {
    formatInputTaxRate,
    fulfillmentResponsibilityLabel,
    purchaseTypeLabel,
    salesStatusLabel,
    type PaymentPurchaseSourceEntry,
    type PaymentSalesSourceEntry,
    type PaymentSourceComparisonModel,
} from "../lib/source-comparison"
import type { PaymentSourcePaperTarget } from "./request-materials"

export type PaymentSourceRailMode = "compare" | "purchase" | "sales"

export type PaymentSourceRailFocus = Readonly<{
    mode: PaymentSourceRailMode
    purchaseOrderId?: string
    salesRevisionId?: string
    seq: number
}>

type PaymentSourceDocumentsRailProps = Readonly<{
    model?: PaymentSourceComparisonModel
    loading?: boolean
    idPrefix: string
    focusTarget?: PaymentSourceRailFocus | null
    onOpenPaper: (target: PaymentSourcePaperTarget) => void
    onSelectFile?: (fileId: string) => void
    onLocatePurchase?: (payableAccountId: string) => void
}>

/** 付款申请右侧上下文轨「采销单据」：同屏对照采销价差、客户回款、进项收票及冻结采购/销售单正文。 */
export function PaymentSourceDocumentsRail({
    model,
    loading = false,
    idPrefix,
    focusTarget,
    onOpenPaper,
    onSelectFile,
    onLocatePurchase,
}: PaymentSourceDocumentsRailProps) {
    const [mode, setMode] = useState<PaymentSourceRailMode>("compare")
    const [selectedPurchaseId, setSelectedPurchaseId] = useState<string>()
    const [selectedSalesRevId, setSelectedSalesRevId] = useState<string>()

    useEffect(() => {
        if (!focusTarget) return
        setMode(focusTarget.mode)
        if (focusTarget.purchaseOrderId) {
            setSelectedPurchaseId(focusTarget.purchaseOrderId)
        }
        if (focusTarget.salesRevisionId) {
            setSelectedSalesRevId(focusTarget.salesRevisionId)
        }
    }, [focusTarget])

    const purchases = model?.purchases ?? []
    const sales = model?.sales ?? []
    const hasItems =
        purchases.some((p) => p.snapshot.items.length > 0) ||
        sales.some((s) => s.snapshot.lines.length > 0)
    const { names: unitNames } = useProductUnitNames([], hasItems)

    if (loading && !model) {
        return (
            <p role="status" className="py-6 text-xs text-muted-foreground">
                正在读取来源采购单与销售单…
            </p>
        )
    }

    if (!model || (purchases.length === 0 && sales.length === 0)) {
        return (
            <p className="py-6 text-xs text-muted-foreground">
                本次付款申请暂无可对照的采购单或销售单记录。
            </p>
        )
    }

    const activePurchase =
        purchases.find((p) => p.purchaseOrderId === selectedPurchaseId) ??
        purchases[0]
    const activeSales =
        sales.find((s) => s.revisionId === selectedSalesRevId) ?? sales[0]

    const openPurchasePaper = (entry: PaymentPurchaseSourceEntry) => {
        onOpenPaper({
            kind: "purchase",
            number: entry.purchaseOrderNo,
            version: entry.version,
            snapshot: entry.snapshot,
            fulfillment: entry.line.current_fulfillment
                ? (fulfillmentLabel[entry.line.current_fulfillment] ??
                  entry.line.current_fulfillment)
                : null,
            invoicedTotal: entry.invoicedTotal,
            invoiceableTotal: entry.invoiceableTotal,
        })
    }

    const openSalesPaper = (entry: PaymentSalesSourceEntry) => {
        onOpenPaper({
            kind: "sales",
            snapshot: entry.snapshot,
            paymentTermName: entry.paymentTermName,
            receivedTotal: entry.receivedTotal,
            receivableGrossTotal: entry.receivableGrossTotal,
            salesInvoicedTotal: entry.salesInvoicedTotal,
        })
    }

    const switchToPurchase = (purchaseOrderId: string) => {
        setSelectedPurchaseId(purchaseOrderId)
        setMode("purchase")
    }

    const switchToSales = (salesRevisionId: string) => {
        setSelectedSalesRevId(salesRevisionId)
        setMode("sales")
    }

    return (
        <div
            data-slot="payment-source-documents-rail"
            className="min-w-0 space-y-3.5"
        >
            <div className="flex flex-wrap items-center justify-between gap-2">
                <div
                    role="group"
                    aria-label="采销单据视图切换"
                    className="inline-flex items-center rounded-md bg-surface-sunken p-0.5"
                >
                    {(
                        [
                            { id: "compare", label: "采销对照" },
                            {
                                id: "purchase",
                                label: `采购单 (${purchases.length})`,
                            },
                            {
                                id: "sales",
                                label: `销售单 (${sales.length})`,
                            },
                        ] as const
                    ).map((item) => {
                        const active = mode === item.id
                        return (
                            <button
                                key={item.id}
                                id={`${idPrefix}-mode-${item.id}`}
                                type="button"
                                aria-pressed={active}
                                onClick={() => setMode(item.id)}
                                className={cn(
                                    "num cursor-pointer rounded-sm px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-ring",
                                    active
                                        ? "bg-card text-foreground shadow-xs"
                                        : "text-muted-foreground hover:text-foreground",
                                )}
                            >
                                {item.label}
                            </button>
                        )
                    })}
                </div>
                {mode === "purchase" && activePurchase ? (
                    <Button
                        id={`${idPrefix}-purchase-open-paper`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        className={detailWorkspaceStyles.quietButton}
                        onClick={() => openPurchasePaper(activePurchase)}
                    >
                        <Maximize2Icon aria-hidden="true" />
                        纸质预览
                    </Button>
                ) : mode === "sales" && activeSales ? (
                    <Button
                        id={`${idPrefix}-sales-open-paper`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        className={detailWorkspaceStyles.quietButton}
                        onClick={() => openSalesPaper(activeSales)}
                    >
                        <Maximize2Icon aria-hidden="true" />
                        纸质预览
                    </Button>
                ) : null}
            </div>

            {mode === "compare" ? (
                <CompareOverviewView
                    model={model}
                    idPrefix={idPrefix}
                    unitNames={unitNames}
                    onSwitchPurchase={switchToPurchase}
                    onSwitchSales={switchToSales}
                    onLocatePurchase={onLocatePurchase}
                />
            ) : mode === "purchase" ? (
                activePurchase ? (
                    <PurchaseDocumentView
                        purchases={purchases}
                        active={activePurchase}
                        sales={sales}
                        idPrefix={idPrefix}
                        unitNames={unitNames}
                        onSelectPurchase={setSelectedPurchaseId}
                        onSwitchSales={switchToSales}
                        onLocatePurchase={onLocatePurchase}
                    />
                ) : (
                    <p className="py-4 text-xs text-muted-foreground">
                        暂无采购单预览数据。
                    </p>
                )
            ) : activeSales ? (
                <SalesDocumentView
                    salesList={sales}
                    active={activeSales}
                    purchases={purchases}
                    idPrefix={idPrefix}
                    unitNames={unitNames}
                    onSelectSales={setSelectedSalesRevId}
                    onSwitchPurchase={switchToPurchase}
                    onSelectFile={onSelectFile}
                />
            ) : (
                <p className="py-4 text-xs text-muted-foreground">
                    本次申请未关联销售单预览数据。
                </p>
            )}
        </div>
    )
}

function ProgressBar({
    percent,
    tone = "primary",
}: {
    percent: string | null
    tone?: "primary" | "success" | "warning"
}) {
    const width = percent
        ? `${minFixed(percent, "100", { maxScale: 1, outputScale: 1 })}%`
        : "0%"
    return (
        <div
            aria-hidden="true"
            className="h-1.5 w-full overflow-hidden rounded-full bg-muted"
        >
            <div
                className={cn(
                    "h-full rounded-full transition-all",
                    tone === "success"
                        ? "bg-success"
                        : tone === "warning"
                          ? "bg-warning"
                          : "bg-primary",
                )}
                style={{ width }}
            />
        </div>
    )
}

function CompareOverviewView({
    model,
    idPrefix,
    unitNames,
    onSwitchPurchase,
    onSwitchSales,
    onLocatePurchase,
}: {
    model: PaymentSourceComparisonModel
    idPrefix: string
    unitNames: ReadonlyMap<string, string>
    onSwitchPurchase: (purchaseOrderId: string) => void
    onSwitchSales: (salesRevisionId: string) => void
    onLocatePurchase?: (payableAccountId: string) => void
}) {
    const { summary, purchases, sales, lineComparisons } = model
    const marginNegative = Boolean(
        summary.estimatedMarginGross &&
        compareDecimal(summary.estimatedMarginGross, "0", 4) < 0,
    )

    return (
        <div className="space-y-4">
            <section
                aria-label="采销资金与票税概览"
                className="space-y-3 rounded-lg bg-surface-sunken p-3"
            >
                <div className="grid grid-cols-2 gap-3">
                    <div className="space-y-0.5">
                        <p className="text-tiny text-muted-foreground">
                            关联销售含税总额
                        </p>
                        <div className="text-body-compact font-semibold text-foreground">
                            {summary.totalSalesGross != null ? (
                                <MoneyValue
                                    display="exact"
                                    value={summary.totalSalesGross}
                                />
                            ) : (
                                "—"
                            )}
                        </div>
                        <p className="num text-tiny text-muted-foreground">
                            {summary.salesCount} 张销售单
                            {summary.noContractSalesCount > 0
                                ? ` · ${summary.noContractSalesCount} 笔无合同`
                                : ""}
                        </p>
                    </div>
                    <div className="space-y-0.5">
                        <p className="text-tiny text-muted-foreground">
                            关联采购总额 / 采销差额
                        </p>
                        <div className="text-body-compact font-semibold text-foreground">
                            <MoneyValue
                                display="exact"
                                value={summary.totalPurchaseGross}
                            />
                        </div>
                        {summary.estimatedMarginGross != null ? (
                            <p
                                className={cn(
                                    "num text-tiny font-medium",
                                    marginNegative
                                        ? "text-destructive-soft-foreground"
                                        : "text-success-soft-foreground",
                                )}
                            >
                                差额{" "}
                                <MoneyValue
                                    display="exact"
                                    value={summary.estimatedMarginGross}
                                    inheritColor
                                />
                                {summary.estimatedMarginRatePercent != null
                                    ? ` (${summary.estimatedMarginRatePercent}%)`
                                    : ""}
                            </p>
                        ) : (
                            <p className="num text-tiny text-muted-foreground">
                                {summary.purchaseCount} 张采购单
                            </p>
                        )}
                    </div>
                </div>

                <div className="space-y-2.5 border-t border-border/60 pt-2.5">
                    <div className="space-y-1">
                        <div className="flex flex-wrap items-baseline justify-between gap-2 text-xs">
                            <span className="font-medium text-foreground">
                                客户回款进度
                            </span>
                            {summary.hasReceivableData ? (
                                <span
                                    className={cn(
                                        "num",
                                        summary.uncollectedSalesCount > 0
                                            ? "font-medium text-warning-soft-foreground"
                                            : "text-muted-foreground",
                                    )}
                                >
                                    <MoneyValue
                                        display="exact"
                                        value={summary.totalCustomerReceived}
                                        inheritColor
                                    />{" "}
                                    /{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={summary.totalReceivableGross}
                                        inheritColor
                                    />
                                    {summary.customerReceivedRatePercent !=
                                    null ? (
                                        <>
                                            {" "}
                                            ·{" "}
                                            <RateValue
                                                value={
                                                    summary.customerReceivedRatePercent
                                                }
                                                precision={1}
                                            />
                                        </>
                                    ) : null}
                                </span>
                            ) : (
                                <span className="text-tiny text-muted-foreground">
                                    尚未生成应收子账
                                </span>
                            )}
                        </div>
                        {summary.hasReceivableData ? (
                            <>
                                <ProgressBar
                                    percent={
                                        summary.customerReceivedRatePercent
                                    }
                                    tone={
                                        summary.uncollectedSalesCount > 0
                                            ? "warning"
                                            : "success"
                                    }
                                />
                                <p className="num text-tiny text-muted-foreground">
                                    待回款{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={summary.totalReceivableOpen}
                                    />{" "}
                                    · 销项已开票{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={summary.totalSalesInvoiced}
                                    />
                                </p>
                            </>
                        ) : null}
                    </div>

                    <div className="space-y-1">
                        <div className="flex flex-wrap items-baseline justify-between gap-2 text-xs">
                            <span className="font-medium text-foreground">
                                进项收票进度
                            </span>
                            {summary.hasInvoiceData ? (
                                <span
                                    className={cn(
                                        "num",
                                        summary.uninvoicedPurchaseCount > 0
                                            ? "font-medium text-warning-soft-foreground"
                                            : "text-muted-foreground",
                                    )}
                                >
                                    <MoneyValue
                                        display="exact"
                                        value={summary.totalInvoiced}
                                        inheritColor
                                    />{" "}
                                    /{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={summary.totalInvoiceable}
                                        inheritColor
                                    />
                                    {summary.invoicedRatePercent != null ? (
                                        <>
                                            {" "}
                                            ·{" "}
                                            <RateValue
                                                value={
                                                    summary.invoicedRatePercent
                                                }
                                                precision={1}
                                            />
                                        </>
                                    ) : null}
                                </span>
                            ) : (
                                <span className="text-tiny text-muted-foreground">
                                    暂无收票统计
                                </span>
                            )}
                        </div>
                        {summary.hasInvoiceData ? (
                            <ProgressBar
                                percent={summary.invoicedRatePercent}
                                tone={
                                    summary.uninvoicedPurchaseCount > 0
                                        ? "warning"
                                        : "primary"
                                }
                            />
                        ) : null}
                    </div>
                </div>
            </section>

            <section aria-label="采销单据对应关系" className="space-y-2">
                <div className="flex items-center justify-between">
                    <h3 className="text-xs font-semibold text-foreground">
                        采销对应与账期核对
                    </h3>
                    <span className="num text-tiny text-muted-foreground">
                        {purchases.length} 采 ↔ {sales.length} 销
                    </span>
                </div>
                <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                    {purchases.map((entry) => {
                        const primarySales = entry.linkedSales[0]
                        const salesDetail = primarySales
                            ? sales.find(
                                  (s) =>
                                      s.revisionId ===
                                      primarySales.salesRevisionId,
                              )
                            : undefined
                        const pSeg = toAutomationIdSegment(
                            entry.purchaseOrderId,
                        )
                        const fulfillmentText = entry.line.current_fulfillment
                            ? (fulfillmentLabel[
                                  entry.line.current_fulfillment
                              ] ?? entry.line.current_fulfillment)
                            : "履约待核对"
                        return (
                            <li
                                key={entry.payableAccountId}
                                className="space-y-1.5 p-3"
                            >
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div className="min-w-0 flex-1">
                                        <div className="flex flex-wrap items-center gap-1.5">
                                            <button
                                                id={`${idPrefix}-cmp-po-${pSeg}`}
                                                type="button"
                                                onClick={() =>
                                                    onSwitchPurchase(
                                                        entry.purchaseOrderId,
                                                    )
                                                }
                                                className="num cursor-pointer text-left text-xs font-semibold text-primary underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                            >
                                                {entry.purchaseOrderNo}
                                            </button>
                                            <span className="num text-tiny text-muted-foreground">
                                                V{entry.version}
                                            </span>
                                            {entry.unfulfilledNonPrepay ? (
                                                <StatusBadge
                                                    tone="warning"
                                                    label="未履约"
                                                />
                                            ) : null}
                                            {entry.invertedLineCount > 0 ? (
                                                <StatusBadge
                                                    tone="destructive"
                                                    label={`倒挂 ${entry.invertedLineCount}`}
                                                />
                                            ) : null}
                                        </div>
                                        {primarySales ? (
                                            <div className="mt-0.5 flex flex-wrap items-center gap-1 text-tiny text-muted-foreground">
                                                <span>来源</span>
                                                <button
                                                    id={`${idPrefix}-cmp-so-${pSeg}`}
                                                    type="button"
                                                    onClick={() =>
                                                        onSwitchSales(
                                                            primarySales.salesRevisionId,
                                                        )
                                                    }
                                                    className="num cursor-pointer font-medium text-foreground underline-offset-2 hover:text-primary hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                                >
                                                    {primarySales.salesOrderNo}
                                                </button>
                                                {primarySales.customerName ? (
                                                    <span>
                                                        ·{" "}
                                                        {
                                                            primarySales.customerName
                                                        }
                                                    </span>
                                                ) : null}
                                            </div>
                                        ) : null}
                                    </div>
                                    <div className="flex shrink-0 items-center gap-1">
                                        {onLocatePurchase ? (
                                            <Button
                                                id={`${idPrefix}-cmp-locate-${pSeg}`}
                                                type="button"
                                                variant="ghost"
                                                size="xs"
                                                className={
                                                    detailWorkspaceStyles.quietButton
                                                }
                                                onClick={() =>
                                                    onLocatePurchase(
                                                        entry.payableAccountId,
                                                    )
                                                }
                                            >
                                                <CrosshairIcon aria-hidden="true" />
                                                定位
                                            </Button>
                                        ) : null}
                                    </div>
                                </div>

                                <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-tiny text-muted-foreground">
                                    <span>
                                        客：
                                        {salesDetail?.paymentTermName ??
                                            "未标注"}
                                    </span>
                                    <ArrowRightIcon
                                        aria-hidden="true"
                                        className="size-3 shrink-0 opacity-60"
                                    />
                                    <span className="text-foreground">
                                        采：{entry.line.payment_term_name}
                                    </span>
                                </div>

                                <div className="num flex flex-wrap items-center gap-x-3 gap-y-1 text-tiny text-muted-foreground">
                                    <span>履约：{fulfillmentText}</span>
                                    {entry.earliestDueDate ? (
                                        <span
                                            className={cn(
                                                entry.earlyBeforeDueDate &&
                                                    "font-medium text-warning-soft-foreground",
                                            )}
                                        >
                                            到期 {entry.earliestDueDate}
                                            {entry.earlyBeforeDueDate
                                                ? "（提前请款）"
                                                : ""}
                                        </span>
                                    ) : null}
                                    {entry.invoicedTotal != null &&
                                    entry.invoiceableTotal != null ? (
                                        <span>
                                            收票{" "}
                                            <MoneyValue
                                                display="exact"
                                                value={entry.invoicedTotal}
                                            />
                                            /
                                            <MoneyValue
                                                display="exact"
                                                value={entry.invoiceableTotal}
                                            />
                                        </span>
                                    ) : null}
                                </div>
                            </li>
                        )
                    })}
                </ul>
            </section>

            <section aria-label="逐行商品采销单价对照" className="space-y-2">
                <div className="flex items-center justify-between">
                    <h3 className="text-xs font-semibold text-foreground">
                        逐行商品采销价差
                    </h3>
                    <span className="num text-tiny text-muted-foreground">
                        共 {lineComparisons.length} 项
                    </span>
                </div>
                <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                    {lineComparisons.map((row) => {
                        const taxLabel = formatInputTaxRate(
                            row.item.input_tax_rate,
                        )
                        const unitLabel =
                            unitNames.get(row.item.unit?.trim() ?? "") ??
                            row.item.unit ??
                            ""
                        const salesUnitLabel = row.matchedSalesLine
                            ? (unitNames.get(
                                  row.matchedSalesLine.unit?.trim() ?? "",
                              ) ??
                              row.matchedSalesLine.unit ??
                              "")
                            : ""
                        return (
                            <li
                                key={`${row.purchaseOrderId}-${row.item.id}`}
                                className={cn(
                                    "space-y-1 p-2.5 text-xs",
                                    row.unitPriceInverted &&
                                        "border-l-2 border-l-destructive bg-destructive-soft/45",
                                )}
                            >
                                <div className="flex items-start justify-between gap-2">
                                    <div className="min-w-0 flex-1">
                                        <p className="font-medium wrap-anywhere text-foreground">
                                            {row.item.item_name}
                                        </p>
                                        {row.item.spec ? (
                                            <p className="text-tiny text-muted-foreground">
                                                {row.item.spec}
                                            </p>
                                        ) : null}
                                    </div>
                                    {row.unitPriceDelta != null ? (
                                        <span
                                            className={cn(
                                                "num shrink-0 rounded-sm px-1.5 py-0.5 text-tiny font-medium",
                                                row.unitPriceInverted
                                                    ? "bg-destructive-soft text-destructive-soft-foreground"
                                                    : "bg-success-soft text-success-soft-foreground",
                                            )}
                                        >
                                            {row.unitPriceInverted
                                                ? "单价倒挂 "
                                                : "单价差 +"}
                                            <MoneyValue
                                                display="exact"
                                                value={row.unitPriceDelta}
                                                inheritColor
                                            />
                                        </span>
                                    ) : (
                                        <Badge variant="neutral">
                                            {row.item.expense_category ||
                                            row.item.line_type ===
                                                "LOGISTICS_FEE"
                                                ? "费用项"
                                                : "未匹配销行"}
                                        </Badge>
                                    )}
                                </div>
                                <div className="num flex flex-wrap items-baseline justify-between gap-x-3 gap-y-0.5 text-tiny text-muted-foreground">
                                    <span>
                                        采：
                                        <QuantityValue
                                            value={row.item.quantity}
                                            unit={unitLabel}
                                        />{" "}
                                        ×{" "}
                                        <MoneyValue
                                            display="exact"
                                            value={row.item.unit_price}
                                        />
                                        {taxLabel ? ` · 税 ${taxLabel}` : ""}
                                    </span>
                                    {row.matchedSalesLine ? (
                                        <span>
                                            销：
                                            <QuantityValue
                                                value={
                                                    row.matchedSalesLine
                                                        .quantity
                                                }
                                                unit={salesUnitLabel}
                                            />{" "}
                                            ×{" "}
                                            <MoneyValue
                                                display="exact"
                                                value={
                                                    row.matchedSalesLine
                                                        .unitPriceGross
                                                }
                                            />
                                        </span>
                                    ) : null}
                                </div>
                                {row.quantityExceedsSales &&
                                row.matchedSalesLine ? (
                                    <p className="text-tiny font-medium text-warning-soft-foreground">
                                        采购数量大于来源销售行数量（销售{" "}
                                        <QuantityValue
                                            value={
                                                row.matchedSalesLine.quantity
                                            }
                                            unit={salesUnitLabel}
                                        />
                                        ）
                                    </p>
                                ) : null}
                            </li>
                        )
                    })}
                </ul>
            </section>
        </div>
    )
}

function PurchaseDocumentView({
    purchases,
    active,
    sales,
    idPrefix,
    unitNames,
    onSelectPurchase,
    onSwitchSales,
    onLocatePurchase,
}: {
    purchases: readonly PaymentPurchaseSourceEntry[]
    active: PaymentPurchaseSourceEntry
    sales: readonly PaymentSalesSourceEntry[]
    idPrefix: string
    unitNames: ReadonlyMap<string, string>
    onSelectPurchase: (purchaseOrderId: string) => void
    onSwitchSales: (salesRevisionId: string) => void
    onLocatePurchase?: (payableAccountId: string) => void
}) {
    const pType = purchaseTypeLabel(active.snapshot.purchase_type)
    const responsibility = fulfillmentResponsibilityLabel(
        active.snapshot.fulfillment_responsibility,
    )
    const fulfillmentText = active.line.current_fulfillment
        ? (fulfillmentLabel[active.line.current_fulfillment] ??
          active.line.current_fulfillment)
        : "履约待核对"

    return (
        <div className="space-y-3.5">
            {purchases.length > 1 ? (
                <div
                    role="group"
                    aria-label="切换查看采购单"
                    className="flex flex-wrap gap-1.5"
                >
                    {purchases.map((entry) => {
                        const selected =
                            entry.purchaseOrderId === active.purchaseOrderId
                        return (
                            <button
                                key={entry.purchaseOrderId}
                                id={`${idPrefix}-select-po-${toAutomationIdSegment(entry.purchaseOrderId)}`}
                                type="button"
                                aria-pressed={selected}
                                onClick={() =>
                                    onSelectPurchase(entry.purchaseOrderId)
                                }
                                className={cn(
                                    "num cursor-pointer rounded-md border px-2 py-1 text-tiny transition-colors focus-visible:outline-2 focus-visible:outline-ring",
                                    selected
                                        ? "border-primary bg-info-soft text-info-soft-foreground font-medium"
                                        : "border-border/60 bg-card text-muted-foreground hover:text-foreground",
                                )}
                            >
                                {entry.purchaseOrderNo}
                            </button>
                        )
                    })}
                </div>
            ) : null}

            <div className="space-y-2 rounded-lg bg-surface-sunken p-3">
                <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="min-w-0 space-y-0.5">
                        <div className="flex flex-wrap items-center gap-1.5">
                            <span className="num select-all text-body-compact font-semibold text-foreground">
                                {active.purchaseOrderNo}
                            </span>
                            <Badge variant="neutral" className="num">
                                V{active.version}
                            </Badge>
                            <StatusBadge
                                tone={
                                    active.unfulfilledNonPrepay
                                        ? "warning"
                                        : "neutral"
                                }
                                label={fulfillmentText}
                            />
                        </div>
                        <p className="text-xs text-muted-foreground">
                            {active.snapshot.supplier_name}
                        </p>
                    </div>
                    {onLocatePurchase ? (
                        <Button
                            id={`${idPrefix}-po-locate`}
                            type="button"
                            variant="ghost"
                            size="xs"
                            className={detailWorkspaceStyles.quietButton}
                            onClick={() =>
                                onLocatePurchase(active.payableAccountId)
                            }
                        >
                            <CrosshairIcon aria-hidden="true" />
                            定位左表
                        </Button>
                    ) : null}
                </div>

                <dl className="grid grid-cols-2 gap-x-4 gap-y-2 border-t border-border/60 pt-2.5 text-xs">
                    <div>
                        <dt className="text-tiny text-muted-foreground">
                            我方付款主体
                        </dt>
                        <dd className="mt-0.5 font-medium text-foreground">
                            {active.snapshot.our_company_name}
                        </dd>
                    </div>
                    <div>
                        <dt className="text-tiny text-muted-foreground">
                            付款条件
                        </dt>
                        <dd className="mt-0.5 font-medium text-foreground">
                            {active.snapshot.payment_term_name}
                        </dd>
                    </div>
                    {pType ? (
                        <div>
                            <dt className="text-tiny text-muted-foreground">
                                采购类型 / 履约方式
                            </dt>
                            <dd className="mt-0.5 text-foreground">
                                {responsibility
                                    ? `${pType} · ${responsibility}`
                                    : pType}
                            </dd>
                        </div>
                    ) : null}
                    <div>
                        <dt className="text-tiny text-muted-foreground">
                            应付到期日
                        </dt>
                        <dd
                            className={cn(
                                "num mt-0.5",
                                active.earlyBeforeDueDate
                                    ? "font-medium text-warning-soft-foreground"
                                    : "text-foreground",
                            )}
                        >
                            {active.earliestDueDate ?? "—"}
                            {active.earlyBeforeDueDate ? "（早于到期日）" : ""}
                        </dd>
                    </div>
                    {active.invoicedTotal != null &&
                    active.invoiceableTotal != null ? (
                        <div className="col-span-2 space-y-1">
                            <div className="flex items-baseline justify-between gap-2">
                                <dt className="text-tiny text-muted-foreground">
                                    进项收票进度
                                </dt>
                                <dd className="num text-tiny text-foreground">
                                    <MoneyValue
                                        display="exact"
                                        value={active.invoicedTotal}
                                    />{" "}
                                    /{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={active.invoiceableTotal}
                                    />
                                    {active.invoicedRatePercent != null
                                        ? `（${active.invoicedRatePercent}%）`
                                        : ""}
                                </dd>
                            </div>
                            <ProgressBar
                                percent={active.invoicedRatePercent}
                                tone={active.uninvoiced ? "warning" : "primary"}
                            />
                        </div>
                    ) : null}
                </dl>

                {active.linkedSales.length > 0 ? (
                    <div className="flex flex-wrap items-center gap-1.5 border-t border-border/60 pt-2">
                        <span className="text-tiny text-muted-foreground">
                            关联销售单：
                        </span>
                        {active.linkedSales.map((linked) => {
                            const matched = sales.find(
                                (s) => s.revisionId === linked.salesRevisionId,
                            )
                            return (
                                <button
                                    key={linked.salesRevisionId}
                                    id={`${idPrefix}-po-jump-so-${toAutomationIdSegment(linked.salesRevisionId)}`}
                                    type="button"
                                    onClick={() =>
                                        onSwitchSales(linked.salesRevisionId)
                                    }
                                    className="num inline-flex cursor-pointer items-center gap-1 rounded-sm bg-card px-1.5 py-0.5 text-tiny font-medium text-primary ring-1 ring-border/60 hover:bg-info-soft focus-visible:outline-2 focus-visible:outline-ring"
                                >
                                    <span>{linked.salesOrderNo}</span>
                                    {matched?.customerName ? (
                                        <span className="text-muted-foreground">
                                            · {matched.customerName}
                                        </span>
                                    ) : null}
                                </button>
                            )
                        })}
                    </div>
                ) : null}
            </div>

            <section aria-label="采购单明细" className="space-y-2">
                <div className="flex items-center justify-between">
                    <h3 className="text-xs font-semibold text-foreground">
                        采购商品与费用明细
                    </h3>
                    <span className="num text-tiny text-muted-foreground">
                        共 {active.snapshot.items.length} 项
                    </span>
                </div>
                <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                    {active.snapshot.items.map((item) => {
                        const unitLabel =
                            unitNames.get(item.unit?.trim() ?? "") ??
                            item.unit ??
                            ""
                        const taxLabel = formatInputTaxRate(item.input_tax_rate)
                        return (
                            <li
                                key={item.id}
                                className="space-y-1 p-2.5 text-xs"
                            >
                                <div className="flex items-start justify-between gap-2">
                                    <div className="min-w-0 flex-1">
                                        <p className="font-medium wrap-anywhere text-foreground">
                                            {item.item_name}
                                        </p>
                                        {item.spec ||
                                        item.expected_delivery_date ? (
                                            <p className="text-tiny text-muted-foreground">
                                                {[
                                                    item.spec,
                                                    item.expected_delivery_date
                                                        ? `预计交期 ${item.expected_delivery_date}`
                                                        : null,
                                                ]
                                                    .filter(Boolean)
                                                    .join(" · ")}
                                            </p>
                                        ) : null}
                                    </div>
                                    <span className="num shrink-0 font-semibold text-foreground">
                                        <MoneyValue
                                            display="exact"
                                            value={item.amount}
                                        />
                                    </span>
                                </div>
                                <div className="num flex flex-wrap items-center justify-between gap-2 text-tiny text-muted-foreground">
                                    <span>
                                        <QuantityValue
                                            value={item.quantity}
                                            unit={unitLabel}
                                        />{" "}
                                        ×{" "}
                                        <MoneyValue
                                            display="exact"
                                            value={item.unit_price}
                                        />
                                    </span>
                                    {taxLabel ? (
                                        <span>进项税率 {taxLabel}</span>
                                    ) : null}
                                </div>
                            </li>
                        )
                    })}
                </ul>
                <div className="space-y-1 rounded-lg bg-surface-sunken px-3 py-2.5 text-xs">
                    {active.snapshot.totals ? (
                        <div className="num flex flex-wrap items-center justify-between gap-2 text-tiny text-muted-foreground">
                            <span>
                                不含税{" "}
                                <MoneyValue
                                    display="exact"
                                    value={active.snapshot.totals.net}
                                />
                            </span>
                            <span>
                                税额{" "}
                                <MoneyValue
                                    display="exact"
                                    value={active.snapshot.totals.tax}
                                />
                            </span>
                        </div>
                    ) : null}
                    <div className="flex items-baseline justify-between gap-2">
                        <span className="font-medium text-muted-foreground">
                            采购含税总额
                        </span>
                        <span className="num text-body-compact font-semibold text-foreground">
                            <MoneyValue
                                display="exact"
                                value={active.snapshot.total_amount}
                            />
                        </span>
                    </div>
                    <div className="flex items-baseline justify-between gap-2 text-tiny text-muted-foreground">
                        <span>本申请请款金额</span>
                        <span className="num font-medium text-foreground">
                            <MoneyValue
                                display="exact"
                                value={active.line.requested_amount}
                            />
                        </span>
                    </div>
                </div>
            </section>
        </div>
    )
}

function SalesDocumentView({
    salesList,
    active,
    purchases,
    idPrefix,
    unitNames,
    onSelectSales,
    onSwitchPurchase,
    onSelectFile,
}: {
    salesList: readonly PaymentSalesSourceEntry[]
    active: PaymentSalesSourceEntry
    purchases: readonly PaymentPurchaseSourceEntry[]
    idPrefix: string
    unitNames: ReadonlyMap<string, string>
    onSelectSales: (salesRevisionId: string) => void
    onSwitchPurchase: (purchaseOrderId: string) => void
    onSelectFile?: (fileId: string) => void
}) {
    const statusText = salesStatusLabel(active.status)
    const linkedPurchases = purchases.filter((p) =>
        active.linkedPurchaseOrderIds.includes(p.purchaseOrderId),
    )

    return (
        <div className="space-y-3.5">
            {salesList.length > 1 ? (
                <div
                    role="group"
                    aria-label="切换查看销售单"
                    className="flex flex-wrap gap-1.5"
                >
                    {salesList.map((entry) => {
                        const selected = entry.revisionId === active.revisionId
                        return (
                            <button
                                key={entry.revisionId}
                                id={`${idPrefix}-select-so-${toAutomationIdSegment(entry.revisionId)}`}
                                type="button"
                                aria-pressed={selected}
                                onClick={() => onSelectSales(entry.revisionId)}
                                className={cn(
                                    "num cursor-pointer rounded-md border px-2 py-1 text-tiny transition-colors focus-visible:outline-2 focus-visible:outline-ring",
                                    selected
                                        ? "border-primary bg-info-soft text-info-soft-foreground font-medium"
                                        : "border-border/60 bg-card text-muted-foreground hover:text-foreground",
                                )}
                            >
                                {entry.salesOrderNo}
                            </button>
                        )
                    })}
                </div>
            ) : null}

            <div className="space-y-2 rounded-lg bg-surface-sunken p-3">
                <div className="space-y-0.5">
                    <div className="flex flex-wrap items-center gap-1.5">
                        <span className="num select-all text-body-compact font-semibold text-foreground">
                            {active.salesOrderNo}
                        </span>
                        <Badge variant="neutral" className="num">
                            V{active.revisionNo}
                        </Badge>
                        {statusText ? (
                            <StatusBadge tone="neutral" label={statusText} />
                        ) : null}
                        {active.contractNo ? (
                            <span className="num inline-flex items-center gap-1 text-tiny text-muted-foreground">
                                <FileCheck2Icon
                                    aria-hidden="true"
                                    className="size-3 shrink-0"
                                />
                                {active.contractNo}
                            </span>
                        ) : (
                            <Badge variant="neutral">无合同</Badge>
                        )}
                    </div>
                    <p className="text-xs font-medium text-foreground">
                        {active.customerName}
                    </p>
                </div>

                <dl className="grid grid-cols-2 gap-x-4 gap-y-2 border-t border-border/60 pt-2.5 text-xs">
                    <div>
                        <dt className="text-tiny text-muted-foreground">
                            客户付款条件
                        </dt>
                        <dd className="mt-0.5 font-medium text-foreground">
                            {active.paymentTermName ?? "未标注"}
                        </dd>
                    </div>
                    <div>
                        <dt className="text-tiny text-muted-foreground">
                            销售负责人
                        </dt>
                        <dd className="mt-0.5 text-foreground">
                            {active.salesOwnerName ?? "—"}
                        </dd>
                    </div>
                    <div className="col-span-2 space-y-1">
                        <div className="flex flex-wrap items-baseline justify-between gap-2">
                            <dt className="text-tiny text-muted-foreground">
                                客户回款进度
                            </dt>
                            {active.hasReceivableAccounts &&
                            active.receivedTotal != null &&
                            active.receivableGrossTotal != null ? (
                                <dd
                                    className={cn(
                                        "num text-tiny",
                                        active.uncollected
                                            ? "font-medium text-warning-soft-foreground"
                                            : "text-foreground",
                                    )}
                                >
                                    <MoneyValue
                                        display="exact"
                                        value={active.receivedTotal}
                                        inheritColor
                                    />{" "}
                                    /{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={active.receivableGrossTotal}
                                        inheritColor
                                    />
                                    {active.receivedRatePercent != null
                                        ? `（${active.receivedRatePercent}%）`
                                        : ""}
                                </dd>
                            ) : (
                                <dd className="text-tiny text-muted-foreground">
                                    尚未生成应收子账
                                </dd>
                            )}
                        </div>
                        {active.hasReceivableAccounts ? (
                            <>
                                <ProgressBar
                                    percent={active.receivedRatePercent}
                                    tone={
                                        active.uncollected
                                            ? "warning"
                                            : "success"
                                    }
                                />
                                <p className="num text-tiny text-muted-foreground">
                                    待回款{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={
                                            active.receivableOpenTotal ?? "0"
                                        }
                                    />
                                    {active.salesInvoicedTotal != null ? (
                                        <>
                                            {" "}
                                            · 销项已开票{" "}
                                            <MoneyValue
                                                display="exact"
                                                value={
                                                    active.salesInvoicedTotal
                                                }
                                            />
                                        </>
                                    ) : null}
                                </p>
                            </>
                        ) : null}
                    </div>
                </dl>

                {linkedPurchases.length > 0 || active.materials.length > 0 ? (
                    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-2">
                        {linkedPurchases.length > 0 ? (
                            <div className="flex flex-wrap items-center gap-1.5">
                                <span className="text-tiny text-muted-foreground">
                                    关联本申请采购：
                                </span>
                                {linkedPurchases.map((po) => (
                                    <button
                                        key={po.purchaseOrderId}
                                        id={`${idPrefix}-so-jump-po-${toAutomationIdSegment(po.purchaseOrderId)}`}
                                        type="button"
                                        onClick={() =>
                                            onSwitchPurchase(po.purchaseOrderId)
                                        }
                                        className="num cursor-pointer rounded-sm bg-card px-1.5 py-0.5 text-tiny font-medium text-primary ring-1 ring-border/60 hover:bg-info-soft focus-visible:outline-2 focus-visible:outline-ring"
                                    >
                                        {po.purchaseOrderNo}
                                    </button>
                                ))}
                            </div>
                        ) : null}
                        {active.materials.length > 0 && onSelectFile ? (
                            <Button
                                id={`${idPrefix}-so-open-materials`}
                                type="button"
                                variant="ghost"
                                size="xs"
                                className={
                                    detailWorkspaceStyles.inlineLinkButton
                                }
                                onClick={() =>
                                    onSelectFile(
                                        active.materials[0]!.file_asset_id,
                                    )
                                }
                            >
                                <PaperclipIcon aria-hidden="true" />
                                销售合同/凭证 ({active.materials.length})
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </div>

            <section aria-label="销售单明细" className="space-y-2">
                <div className="flex items-center justify-between">
                    <h3 className="text-xs font-semibold text-foreground">
                        销售成交明细
                    </h3>
                    <span className="num text-tiny text-muted-foreground">
                        共 {active.snapshot.lines.length} 项
                    </span>
                </div>
                <ul className="divide-y divide-border/60 rounded-lg border border-border/60 bg-card">
                    {active.snapshot.lines.map((line) => {
                        const unitLabel =
                            unitNames.get(line.unit?.trim() ?? "") ??
                            line.unit ??
                            ""
                        return (
                            <li
                                key={line.sales_order_revision_line_id}
                                className="space-y-1 p-2.5 text-xs"
                            >
                                <div className="flex items-start justify-between gap-2">
                                    <div className="min-w-0 flex-1">
                                        <p className="font-medium wrap-anywhere text-foreground">
                                            <span className="num mr-1.5 text-tiny text-muted-foreground">
                                                #{line.line_no}
                                            </span>
                                            {line.item_name}
                                        </p>
                                        {line.specification ? (
                                            <p className="text-tiny text-muted-foreground">
                                                {line.specification}
                                            </p>
                                        ) : null}
                                    </div>
                                    <span className="num shrink-0 font-semibold text-foreground">
                                        <MoneyValue
                                            display="exact"
                                            value={line.gross_amount}
                                        />
                                    </span>
                                </div>
                                <p className="num text-tiny text-muted-foreground">
                                    <QuantityValue
                                        value={line.quantity}
                                        unit={unitLabel}
                                    />{" "}
                                    ×{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={line.unit_price_gross}
                                    />
                                </p>
                            </li>
                        )
                    })}
                </ul>
                <div className="space-y-1 rounded-lg bg-surface-sunken px-3 py-2.5 text-xs">
                    <div className="num flex flex-wrap items-center justify-between gap-2 text-tiny text-muted-foreground">
                        <span>
                            不含税{" "}
                            <MoneyValue
                                display="exact"
                                value={active.totals.net}
                            />
                        </span>
                        <span>
                            税额{" "}
                            <MoneyValue
                                display="exact"
                                value={active.totals.tax}
                            />
                        </span>
                    </div>
                    <div className="flex items-baseline justify-between gap-2">
                        <span className="font-medium text-muted-foreground">
                            销售含税总额
                        </span>
                        <span className="num text-body-compact font-semibold text-foreground">
                            <MoneyValue
                                display="exact"
                                value={active.totals.gross}
                            />
                        </span>
                    </div>
                </div>
            </section>
        </div>
    )
}
