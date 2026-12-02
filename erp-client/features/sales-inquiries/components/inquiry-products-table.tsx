"use client"

import * as React from "react"
import {
    ChevronLeftIcon,
    ChevronRightIcon,
    ChevronsLeftIcon,
    ChevronsRightIcon,
    MapPinIcon,
    RefreshCwIcon,
    TrendingDownIcon,
    TrendingUpIcon,
    TriangleAlertIcon,
    TruckIcon,
} from "lucide-react"
import {
    BusinessFailureState,
    DetailInlineTable,
    ListSelectionBar,
    MoneyValue,
    OptionCombobox,
    QuantityValue,
    QuickPreviewSheet,
    RateValue,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    compareDecimal,
    formatCurrencyFixed,
    multiplyFixed,
} from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { useInquirySkuDetailsQuery } from "../hooks/queries"
import { deliveryAttention } from "../lib/delivery-progress"
import { summarizeFeedback } from "../lib/feedback-summary"
import { inquiryDateInput } from "../lib/format"
import {
    analyzeInquiryProducts,
    computePriceMargin,
    type AnalyzedInquiryProduct,
} from "../lib/products-comparison"
import {
    INQUIRY_CONCLUSION_LABEL,
    type InquiryFeedback,
    type InquiryRequirement,
} from "../types"
import { InquiryProductImage } from "./inquiry-product-image"
import { InquiryRequirementDetail } from "./inquiry-requirement-detail"

type PageSizeOption = "20" | "50" | "100" | "all"

const PAGE_SIZE_NUMERIC_MAP: Record<Exclude<PageSizeOption, "all">, number> = {
    "20": 20,
    "50": 50,
    "100": 100,
}

const PAGE_SIZE_OPTIONS: readonly { value: PageSizeOption; label: string }[] = [
    { value: "20", label: "20" },
    { value: "50", label: "50" },
    { value: "100", label: "100" },
    { value: "all", label: "全部" },
]

export function InquiryProductsTable({
    requirement,
    feedback,
    previousFeedback,
    waiting,
    rows,
    showDiff = false,
    selectable = false,
    onRequestReinquiry,
}: {
    requirement: InquiryRequirement
    feedback?: InquiryFeedback
    previousFeedback?: InquiryFeedback
    waiting: boolean
    rows?: readonly AnalyzedInquiryProduct[]
    showDiff?: boolean
    selectable?: boolean
    onRequestReinquiry?: (lineIds: string[]) => void
}) {
    const [activeLineId, setActiveLineId] = React.useState<string | null>(null)
    const [pageSizeKey, setPageSizeKey] = React.useState<PageSizeOption>("20")
    const [pageIndex, setPageIndex] = React.useState(0)
    const [selectedIds, setSelectedIds] = React.useState<ReadonlySet<string>>(
        () => new Set(),
    )
    const lastAnchorIdRef = React.useRef<string | null>(null)
    const shiftPressedRef = React.useRef(false)
    const lastNonZeroSelectedCountRef = React.useRef(0)
    const returnFocus = React.useRef<HTMLButtonElement | null>(null)

    const details = useInquirySkuDetailsQuery(
        requirement.lines.map((line) => line.sku_id),
    )

    const orderedRows = React.useMemo(
        () =>
            rows ??
            analyzeInquiryProducts(
                requirement.lines,
                feedback,
                previousFeedback,
            ),
        [rows, requirement.lines, feedback, previousFeedback],
    )

    const validLineIdSet = React.useMemo(
        () => new Set(requirement.lines.map((line) => line.line_id)),
        [requirement.lines],
    )

    const effectiveSelectedIds = React.useMemo(() => {
        if (!selectable || selectedIds.size === 0) return new Set<string>()
        const next = new Set<string>()
        for (const id of selectedIds) {
            if (validLineIdSet.has(id)) next.add(id)
        }
        return next
    }, [selectable, selectedIds, validLineIdSet])

    if (effectiveSelectedIds.size > 0) {
        lastNonZeroSelectedCountRef.current = effectiveSelectedIds.size
    }

    const pageLimit =
        pageSizeKey === "all" ? null : PAGE_SIZE_NUMERIC_MAP[pageSizeKey]
    const pageCount =
        pageLimit == null
            ? 1
            : Math.max(1, Math.ceil(orderedRows.length / pageLimit))
    const safePageIndex = Math.min(pageIndex, Math.max(0, pageCount - 1))
    const visibleRows = React.useMemo(() => {
        if (pageLimit == null) return orderedRows
        const start = safePageIndex * pageLimit
        return orderedRows.slice(start, start + pageLimit)
    }, [orderedRows, pageLimit, safePageIndex])

    const filteredLineIds = React.useMemo(
        () => orderedRows.map((item) => item.line.line_id),
        [orderedRows],
    )
    const selectedFilteredCount = React.useMemo(
        () =>
            filteredLineIds.filter((id) => effectiveSelectedIds.has(id)).length,
        [filteredLineIds, effectiveSelectedIds],
    )
    const allFilteredSelected =
        filteredLineIds.length > 0 &&
        selectedFilteredCount === filteredLineIds.length
    const someFilteredSelected =
        selectedFilteredCount > 0 && !allFilteredSelected

    const activeIndex = React.useMemo(
        () =>
            activeLineId
                ? orderedRows.findIndex(
                      (item) => item.line.line_id === activeLineId,
                  )
                : -1,
        [activeLineId, orderedRows],
    )
    const activeLine =
        requirement.lines.find((line) => line.line_id === activeLineId) ?? null

    const results = React.useMemo(
        () => new Map(feedback?.data.lines.map((line) => [line.line_id, line])),
        [feedback],
    )
    const feedbackSummary = React.useMemo(
        () =>
            feedback
                ? summarizeFeedback(
                      feedback.data.lines,
                      requirement.lines,
                      feedback.data.fees,
                  )
                : null,
        [feedback, requirement.lines],
    )
    const unitLabel = (code: string) =>
        details.units.get(code) ?? (details.isPending ? "加载中" : "")

    const handleRowSelect = React.useCallback(
        (lineId: string, checked: boolean) => {
            const isShift = shiftPressedRef.current
            shiftPressedRef.current = false
            setSelectedIds((prev) => {
                const next = new Set(prev)
                if (isShift && lastAnchorIdRef.current) {
                    const anchorIndex = filteredLineIds.indexOf(
                        lastAnchorIdRef.current,
                    )
                    const currentIndex = filteredLineIds.indexOf(lineId)
                    if (anchorIndex >= 0 && currentIndex >= 0) {
                        const start = Math.min(anchorIndex, currentIndex)
                        const end = Math.max(anchorIndex, currentIndex)
                        for (const targetId of filteredLineIds.slice(
                            start,
                            end + 1,
                        )) {
                            if (checked) next.add(targetId)
                            else next.delete(targetId)
                        }
                        return next
                    }
                }
                if (checked) next.add(lineId)
                else next.delete(lineId)
                lastAnchorIdRef.current = lineId
                return next
            })
        },
        [filteredLineIds],
    )

    const selectAllFiltered = React.useCallback(() => {
        setSelectedIds((prev) => {
            const next = new Set(prev)
            for (const id of filteredLineIds) next.add(id)
            return next
        })
    }, [filteredLineIds])

    const toggleAllFiltered = React.useCallback(
        (checked: boolean) => {
            setSelectedIds((prev) => {
                const next = new Set(prev)
                for (const id of filteredLineIds) {
                    if (checked) next.add(id)
                    else next.delete(id)
                }
                return next
            })
        },
        [filteredLineIds],
    )

    const clearSelection = React.useCallback(() => {
        setSelectedIds(new Set())
        lastAnchorIdRef.current = null
    }, [])

    const orderedSelectedIds = React.useMemo(
        () =>
            requirement.lines
                .map((line) => line.line_id)
                .filter((id) => effectiveSelectedIds.has(id)),
        [requirement.lines, effectiveSelectedIds],
    )

    const colSpanAll = selectable ? 8 : 7
    const footerLabelColSpan = selectable ? 5 : 4
    const frozenSelectionCount =
        effectiveSelectedIds.size > 0
            ? effectiveSelectedIds.size
            : lastNonZeroSelectedCountRef.current

    return (
        <>
            {details.error && (
                <BusinessFailureState
                    id="sales-inquiry-products-units-retry"
                    title="商品图片与单位资料读取失败"
                    error={details.error}
                    onRetry={() => void details.refetch()}
                />
            )}
            <DetailInlineTable
                frame="none"
                className="min-w-0 border-y border-border/70 [&>[data-slot=table-container]]:max-h-[68dvh] [&>[data-slot=table-container]]:overflow-y-auto"
            >
                <Table
                    className={cn(
                        "table-fixed",
                        selectable ? "min-w-[1000px]" : "min-w-[960px]",
                    )}
                >
                    <TableHeader className="sticky top-0 z-10 bg-table-header">
                        <TableRow>
                            {selectable && (
                                <TableHead
                                    data-align="center"
                                    className="w-10 text-center"
                                >
                                    <NativeCheckbox
                                        id="sales-inquiry-products-select-all"
                                        aria-label="全选当前筛选结果"
                                        checked={allFilteredSelected}
                                        indeterminate={someFilteredSelected}
                                        disabled={filteredLineIds.length === 0}
                                        onCheckedChange={toggleAllFiltered}
                                    />
                                </TableHead>
                            )}
                            <TableHead>商品 / 规格</TableHead>
                            <TableHead
                                data-align="end"
                                className="w-36 text-right"
                            >
                                需求 / 可供
                            </TableHead>
                            <TableHead
                                data-align="end"
                                className="w-40 text-right"
                            >
                                含税供给单价
                            </TableHead>
                            <TableHead
                                data-align="end"
                                className="w-20 text-right"
                            >
                                税率
                            </TableHead>
                            <TableHead
                                data-align="end"
                                className="w-32 text-right"
                            >
                                含税小计
                            </TableHead>
                            <TableHead className="w-28">要求交付日</TableHead>
                            <TableHead className="w-28 text-right">
                                操作
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody>
                        {visibleRows.map((analyzed) => (
                            <ProductRow
                                key={analyzed.line.line_id}
                                analyzed={analyzed}
                                unit={unitLabel(analyzed.line.unit_code)}
                                image={
                                    <InquiryProductImage
                                        idPrefix={`sales-inquiry-product-${toAutomationIdSegment(analyzed.line.line_id)}-image`}
                                        size="sm"
                                        assetId={details.images.get(
                                            analyzed.line.sku_id,
                                        )}
                                        label={analyzed.line.product_name}
                                        pending={
                                            !details.images.has(
                                                analyzed.line.sku_id,
                                            ) && details.isPending
                                        }
                                        lookupFailed={
                                            !details.images.has(
                                                analyzed.line.sku_id,
                                            ) && Boolean(details.error)
                                        }
                                    />
                                }
                                waiting={waiting}
                                hasFeedback={Boolean(feedback)}
                                showDiff={showDiff}
                                selectable={selectable}
                                selected={effectiveSelectedIds.has(
                                    analyzed.line.line_id,
                                )}
                                onShiftPointer={() => {
                                    shiftPressedRef.current = true
                                }}
                                onToggleSelect={(checked) =>
                                    handleRowSelect(
                                        analyzed.line.line_id,
                                        checked,
                                    )
                                }
                                active={activeLineId === analyzed.line.line_id}
                                onDetails={(event) => {
                                    returnFocus.current = event.currentTarget
                                    setActiveLineId(analyzed.line.line_id)
                                }}
                            />
                        ))}
                        {visibleRows.length === 0 && (
                            <TableRow>
                                <TableCell
                                    colSpan={colSpanAll}
                                    className="h-24 text-center text-muted-foreground"
                                >
                                    {requirement.lines.length === 0
                                        ? "暂无商品需求"
                                        : "当前筛选或搜索条件下无匹配商品"}
                                </TableCell>
                            </TableRow>
                        )}
                    </TableBody>
                    {requirement.lines.length > 0 && feedbackSummary && (
                        <TableFooter className="border-t border-border/75 bg-surface-sunken/60 font-normal">
                            <TableRow className="hover:bg-transparent">
                                <TableCell
                                    colSpan={footerLabelColSpan}
                                    className="py-2.5 text-muted-foreground"
                                >
                                    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
                                        <span className="font-medium text-foreground">
                                            {orderedRows.length !==
                                            requirement.lines.length ? (
                                                <>
                                                    当前筛选{" "}
                                                    <span className="num">
                                                        {orderedRows.length}
                                                    </span>{" "}
                                                    / 共{" "}
                                                    <span className="num">
                                                        {
                                                            requirement.lines
                                                                .length
                                                        }
                                                    </span>{" "}
                                                    项商品
                                                </>
                                            ) : (
                                                <>
                                                    共{" "}
                                                    <span className="num">
                                                        {
                                                            requirement.lines
                                                                .length
                                                        }
                                                    </span>{" "}
                                                    项商品
                                                </>
                                            )}
                                        </span>
                                        {feedbackSummary.feeCount > 0 &&
                                            feedbackSummary.feesTotal !=
                                                null && (
                                                <span>
                                                    额外费用{" "}
                                                    <span className="num">
                                                        {
                                                            feedbackSummary.feeCount
                                                        }
                                                    </span>{" "}
                                                    项 ·{" "}
                                                    <MoneyValue
                                                        value={
                                                            feedbackSummary.feesTotal
                                                        }
                                                        display="exact"
                                                        showHint={false}
                                                    />
                                                </span>
                                            )}
                                    </div>
                                </TableCell>
                                <TableCell
                                    data-align="end"
                                    className="num py-2.5 text-right text-foreground"
                                >
                                    {feedbackSummary.goodsTotal != null ? (
                                        <MoneyValue
                                            value={feedbackSummary.goodsTotal}
                                            emphasis="strong"
                                            display="exact"
                                            showHint={false}
                                        />
                                    ) : (
                                        <span className="font-normal text-muted-foreground/60">
                                            —
                                        </span>
                                    )}
                                </TableCell>
                                <TableCell
                                    colSpan={2}
                                    className="py-2.5 text-muted-foreground"
                                >
                                    <span className="text-xs">
                                        商品供给合计
                                    </span>
                                </TableCell>
                            </TableRow>
                        </TableFooter>
                    )}
                </Table>
            </DetailInlineTable>

            {orderedRows.length > 0 && (
                <div
                    data-slot="products-table-pagination"
                    className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-2.5 text-xs text-muted-foreground"
                >
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                        <label
                            htmlFor="sales-inquiry-products-page-size"
                            className="flex items-center gap-2"
                        >
                            <span>每页显示</span>
                            <OptionCombobox
                                id="sales-inquiry-products-page-size"
                                size="sm"
                                value={pageSizeKey}
                                onValueChange={(next) => {
                                    if (
                                        next === "20" ||
                                        next === "50" ||
                                        next === "100" ||
                                        next === "all"
                                    ) {
                                        setPageSizeKey(next)
                                        setPageIndex(0)
                                    }
                                }}
                                options={PAGE_SIZE_OPTIONS}
                                allowClear={false}
                                aria-label="每页显示条数"
                                className="w-20"
                            />
                        </label>
                        <span aria-hidden="true">·</span>
                        <span className="num">共 {orderedRows.length} 项</span>
                        {pageCount <= 1 && (
                            <>
                                <span aria-hidden="true">·</span>
                                <span>已全部显示</span>
                            </>
                        )}
                    </div>
                    {pageCount > 1 && (
                        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                            <span className="num shrink-0">
                                第 {safePageIndex + 1} / {pageCount} 页
                            </span>
                            <div
                                role="group"
                                aria-label="分页导航"
                                className="flex items-center gap-1"
                            >
                                <Button
                                    id="sales-inquiry-products-first-page"
                                    type="button"
                                    variant="outline"
                                    size="icon-sm"
                                    disabled={safePageIndex <= 0}
                                    onClick={() => setPageIndex(0)}
                                    aria-label="第一页"
                                >
                                    <ChevronsLeftIcon aria-hidden="true" />
                                </Button>
                                <Button
                                    id="sales-inquiry-products-prev-page"
                                    type="button"
                                    variant="outline"
                                    size="icon-sm"
                                    disabled={safePageIndex <= 0}
                                    onClick={() =>
                                        setPageIndex((prev) =>
                                            Math.max(0, prev - 1),
                                        )
                                    }
                                    aria-label="上一页"
                                >
                                    <ChevronLeftIcon aria-hidden="true" />
                                </Button>
                                <Button
                                    id="sales-inquiry-products-next-page"
                                    type="button"
                                    variant="outline"
                                    size="icon-sm"
                                    disabled={safePageIndex >= pageCount - 1}
                                    onClick={() =>
                                        setPageIndex((prev) =>
                                            Math.min(pageCount - 1, prev + 1),
                                        )
                                    }
                                    aria-label="下一页"
                                >
                                    <ChevronRightIcon aria-hidden="true" />
                                </Button>
                                <Button
                                    id="sales-inquiry-products-last-page"
                                    type="button"
                                    variant="outline"
                                    size="icon-sm"
                                    disabled={safePageIndex >= pageCount - 1}
                                    onClick={() => setPageIndex(pageCount - 1)}
                                    aria-label="最后一页"
                                >
                                    <ChevronsRightIcon aria-hidden="true" />
                                </Button>
                            </div>
                        </div>
                    )}
                </div>
            )}

            {selectable && (
                <div
                    data-slot="sales-inquiry-products-selection-dock"
                    data-open={effectiveSelectedIds.size > 0 ? "true" : "false"}
                    aria-hidden={effectiveSelectedIds.size === 0 || undefined}
                    className={cn(
                        "pointer-events-none fixed inset-x-0 bottom-5 z-40 flex justify-center px-4",
                        "transition-[opacity,transform,visibility] motion-reduce:transition-none",
                        effectiveSelectedIds.size > 0
                            ? "visible translate-y-0 scale-100 opacity-100 duration-200 ease-out"
                            : "invisible translate-y-2.5 scale-[0.98] opacity-0 duration-150 ease-in",
                    )}
                >
                    <div
                        className={cn(
                            "max-w-full rounded-2xl border border-border/90 bg-popover/95 px-2.5 py-1.5 text-popover-foreground shadow-xl ring-1 ring-foreground/5 backdrop-blur-md dark:ring-foreground/10",
                            "[&_[data-slot=button]]:shadow-none",
                            effectiveSelectedIds.size > 0
                                ? "pointer-events-auto"
                                : "pointer-events-none",
                        )}
                    >
                        <ListSelectionBar
                            idPrefix="sales-inquiry-products-selection"
                            resultCount={filteredLineIds.length}
                            pageRowCount={filteredLineIds.length}
                            selectedCount={effectiveSelectedIds.size}
                            allPageSelected={allFilteredSelected}
                            unit="项"
                            selectPageLabel="全选当前筛选结果"
                            onSelectPage={selectAllFiltered}
                            onClear={clearSelection}
                            primaryAction={{
                                id: "sales-inquiry-products-reinquire-selected",
                                label: `对所选 ${frozenSelectionCount} 项要求重询`,
                                icon: RefreshCwIcon,
                                actionableCount: effectiveSelectedIds.size,
                                showCount: false,
                                onClick: () =>
                                    onRequestReinquiry?.(orderedSelectedIds),
                            }}
                        />
                    </div>
                </div>
            )}

            <QuickPreviewSheet
                idPrefix="sales-inquiry-product-detail"
                open={Boolean(activeLine)}
                onOpenChange={(open) => {
                    if (!open) setActiveLineId(null)
                }}
                finalFocus={returnFocus}
                size="preview"
                title={activeLine?.product_name ?? "配送地址"}
                identity={
                    activeLine ? `SKU 编号：${activeLine.sku_code}` : undefined
                }
                description={
                    activeLine?.specification &&
                    activeLine.specification !== "无规格"
                        ? activeLine.specification
                        : undefined
                }
                summary={
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <p className="text-muted-foreground">
                            {feedback
                                ? `第 ${feedback.round} 轮反馈 · 需求第 ${feedback.requirement_version} 版`
                                : "当前商品需求"}
                        </p>
                        {activeLine && orderedRows.length > 0 && (
                            <div className="flex items-center gap-1">
                                <Button
                                    id="sales-inquiry-product-detail-prev"
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={activeIndex <= 0}
                                    onClick={() => {
                                        const prev =
                                            orderedRows[activeIndex - 1]
                                        if (prev)
                                            setActiveLineId(prev.line.line_id)
                                    }}
                                >
                                    <ChevronLeftIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                    上一项
                                </Button>
                                <span className="num px-1.5 text-xs text-muted-foreground">
                                    {activeIndex >= 0
                                        ? `${activeIndex + 1}/${orderedRows.length}`
                                        : `—/${orderedRows.length}`}
                                </span>
                                <Button
                                    id="sales-inquiry-product-detail-next"
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={
                                        activeIndex < 0 ||
                                        activeIndex >= orderedRows.length - 1
                                    }
                                    onClick={() => {
                                        const next =
                                            orderedRows[activeIndex + 1]
                                        if (next)
                                            setActiveLineId(next.line.line_id)
                                    }}
                                >
                                    下一项
                                    <ChevronRightIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                </Button>
                            </div>
                        )}
                    </div>
                }
                footer={
                    <Button
                        id="sales-inquiry-product-detail-done"
                        variant="outline"
                        onClick={() => setActiveLineId(null)}
                    >
                        关闭
                    </Button>
                }
            >
                {activeLine && (
                    <>
                        {results.get(activeLine.line_id)?.public_note && (
                            <div className="mb-4 rounded-lg border border-border/60 bg-surface-sunken/70 p-3 text-body-compact">
                                <p className="text-xs font-medium text-muted-foreground">
                                    采购说明
                                </p>
                                <p className="mt-1 whitespace-pre-wrap text-foreground wrap-anywhere">
                                    {
                                        results.get(activeLine.line_id)
                                            ?.public_note
                                    }
                                </p>
                            </div>
                        )}
                        <InquiryRequirementDetail
                            line={activeLine}
                            unit={unitLabel(activeLine.unit_code)}
                            procurement
                            compact
                            image={null}
                        />
                    </>
                )}
            </QuickPreviewSheet>
        </>
    )
}

function ProductRow({
    analyzed,
    unit,
    image,
    waiting,
    hasFeedback,
    showDiff,
    selectable,
    selected,
    onShiftPointer,
    onToggleSelect,
    active,
    onDetails,
}: {
    analyzed: AnalyzedInquiryProduct
    unit: string
    image: React.ReactNode
    waiting: boolean
    hasFeedback: boolean
    showDiff: boolean
    selectable: boolean
    selected: boolean
    onShiftPointer: () => void
    onToggleSelect: (checked: boolean) => void
    active: boolean
    onDetails: (event: React.MouseEvent<HTMLButtonElement>) => void
}) {
    const { line, result, margin, diff, shortage, subtotal } = analyzed
    const prefix = `sales-inquiry-product-${toAutomationIdSegment(line.line_id)}`
    const prices = result?.prices.length ? result.prices : [null]
    const attention = deliveryAttention({ ...line, unit_code: unit })
    const specLine = [
        line.specification && line.specification !== "无规格"
            ? line.specification
            : null,
        `SKU ${line.sku_code}`,
    ]
        .filter(Boolean)
        .join(" · ")
    const dueDate = inquiryDateInput(line.delivery_due_at)
    const isInverted = margin?.inverted === true

    const priceDeltaUp =
        showDiff && diff?.priceDelta
            ? compareDecimal(diff.priceDelta, "0", 6) > 0
            : false

    return (
        <>
            {prices.map((price) => {
                const priceMargin =
                    result?.conclusion !== "unavailable"
                        ? computePriceMargin(
                              line.sales_reference_price_gross,
                              price?.unit_price_gross,
                          )
                        : null
                return (
                    <TableRow
                        key={price?.price_id ?? line.line_id}
                        data-state={active || selected ? "selected" : undefined}
                        className={cn(
                            isInverted &&
                                "bg-warning-soft/35 hover:bg-warning-soft/55 data-[state=selected]:bg-row-selected",
                        )}
                    >
                        {selectable && price === prices[0] && (
                            <TableCell
                                rowSpan={prices.length}
                                data-align="center"
                                className="py-3 text-center align-top"
                            >
                                <NativeCheckbox
                                    id={`${prefix}-select`}
                                    aria-label={`选择 ${line.product_name}`}
                                    checked={selected}
                                    onClick={(event) => {
                                        if (event.shiftKey) onShiftPointer()
                                    }}
                                    onCheckedChange={onToggleSelect}
                                />
                            </TableCell>
                        )}
                        {price === prices[0] && (
                            <>
                                <TableCell
                                    rowSpan={prices.length}
                                    className="whitespace-normal py-3 align-top"
                                >
                                    <div className="flex items-start gap-2.5">
                                        {image}
                                        <div className="min-w-0 flex-1">
                                            <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                                                <span className="font-medium text-foreground wrap-anywhere">
                                                    {line.product_name}
                                                </span>
                                                {result ? (
                                                    <StatusBadge
                                                        label={
                                                            INQUIRY_CONCLUSION_LABEL[
                                                                result
                                                                    .conclusion
                                                            ]
                                                        }
                                                        tone={
                                                            result.conclusion ===
                                                            "available"
                                                                ? "success"
                                                                : result.conclusion ===
                                                                    "pending"
                                                                  ? "neutral"
                                                                  : "warning"
                                                        }
                                                    />
                                                ) : (
                                                    <span className="text-xs text-muted-foreground">
                                                        {hasFeedback
                                                            ? "反馈缺失"
                                                            : waiting
                                                              ? "待采购反馈"
                                                              : "暂无报价"}
                                                    </span>
                                                )}
                                                {showDiff &&
                                                    diff?.isNewLine && (
                                                        <StatusBadge
                                                            tone="info"
                                                            label="本轮新增"
                                                        />
                                                    )}
                                                {showDiff &&
                                                    diff?.conclusionChanged && (
                                                        <StatusBadge
                                                            tone="info"
                                                            label={
                                                                diff
                                                                    .conclusionChanged
                                                                    .label
                                                            }
                                                        />
                                                    )}
                                            </div>
                                            <p
                                                className="num mt-0.5 truncate text-xs text-muted-foreground"
                                                title={specLine}
                                            >
                                                {specLine}
                                            </p>
                                            {showDiff &&
                                                diff?.quantityChanged && (
                                                    <p className="num mt-0.5 text-tiny text-info-soft-foreground">
                                                        可供{" "}
                                                        {
                                                            diff.quantityChanged
                                                                .from
                                                        }{" "}
                                                        →{" "}
                                                        {
                                                            diff.quantityChanged
                                                                .to
                                                        }
                                                        {unit ? ` ${unit}` : ""}
                                                    </p>
                                                )}
                                        </div>
                                    </div>
                                </TableCell>
                                <TableCell
                                    rowSpan={prices.length}
                                    data-align="end"
                                    className="py-3 text-right align-top"
                                >
                                    <div className="num">
                                        <QuantityValue
                                            value={line.quantity}
                                            unit=""
                                        />{" "}
                                        <span className="text-muted-foreground">
                                            /
                                        </span>{" "}
                                        {result ? (
                                            <QuantityValue
                                                value={
                                                    result.available_quantity
                                                }
                                                unit={unit}
                                                className="font-medium text-foreground"
                                            />
                                        ) : (
                                            <span className="text-muted-foreground">
                                                —{unit ? ` ${unit}` : ""}
                                            </span>
                                        )}
                                    </div>
                                    {shortage && (
                                        <p className="mt-1 text-xs text-warning-soft-foreground">
                                            缺{" "}
                                            <QuantityValue
                                                value={shortage}
                                                unit={unit}
                                            />
                                        </p>
                                    )}
                                    {attention && (
                                        <Button
                                            id={`${prefix}-delivery-attention`}
                                            variant="link"
                                            size="sm"
                                            className="mt-1 h-auto max-w-full items-start justify-end gap-1 p-0 text-right text-xs whitespace-normal text-warning-soft-foreground"
                                            aria-label={`${line.product_name}：${attention}，查看${line.fulfillment_kind === "physical" ? "配送地址" : "交付要求"}`}
                                            onClick={onDetails}
                                        >
                                            <TriangleAlertIcon
                                                className="mt-0.5 size-3.5 shrink-0"
                                                aria-hidden="true"
                                            />
                                            <span className="min-w-0 wrap-anywhere">
                                                {attention}
                                            </span>
                                        </Button>
                                    )}
                                    {result?.public_note && (
                                        <Button
                                            id={`${prefix}-note`}
                                            variant="link"
                                            size="sm"
                                            className="mt-0.5 h-auto p-0 text-xs"
                                            onClick={onDetails}
                                        >
                                            查看
                                            {result.conclusion === "available"
                                                ? "采购"
                                                : "缺货"}
                                            说明
                                        </Button>
                                    )}
                                </TableCell>
                            </>
                        )}
                        <TableCell
                            data-align="end"
                            className="py-3 text-right align-top"
                        >
                            <div>
                                {price?.unit_price_gross != null ? (
                                    <MoneyValue
                                        value={price.unit_price_gross}
                                        display="exact"
                                        showHint={false}
                                    />
                                ) : (
                                    <span className="text-muted-foreground">
                                        —
                                    </span>
                                )}
                            </div>
                            {line.sales_reference_price_gross != null && (
                                <div className="mt-1 text-xs text-muted-foreground">
                                    销售价{" "}
                                    <MoneyValue
                                        value={line.sales_reference_price_gross}
                                        display="exact"
                                        showHint={false}
                                    />
                                </div>
                            )}
                            {priceMargin && (
                                <div className="mt-1 flex justify-end">
                                    <StatusBadge
                                        tone={
                                            priceMargin.inverted
                                                ? "destructive"
                                                : priceMargin.marginRatePercent !=
                                                        null &&
                                                    compareDecimal(
                                                        priceMargin.marginRatePercent,
                                                        "0",
                                                        2,
                                                    ) === 0
                                                  ? "neutral"
                                                  : "success"
                                        }
                                        label={
                                            priceMargin.inverted
                                                ? priceMargin.marginRatePercent !=
                                                  null
                                                    ? `倒挂 ${priceMargin.marginRatePercent}%`
                                                    : "价格倒挂"
                                                : priceMargin.marginRatePercent !=
                                                    null
                                                  ? `毛利 ${priceMargin.marginRatePercent}%`
                                                  : `毛利 ${formatCurrencyFixed(priceMargin.marginAmount, { maxScale: 4 })}`
                                        }
                                    />
                                </div>
                            )}
                            {showDiff &&
                                price === prices[0] &&
                                diff?.priceDelta && (
                                    <div className="mt-1 flex justify-end">
                                        <span
                                            className={cn(
                                                "num inline-flex items-center gap-0.5 rounded-sm px-1.5 py-0 text-tiny font-medium",
                                                priceDeltaUp
                                                    ? "bg-destructive-soft text-destructive-soft-foreground"
                                                    : "bg-success-soft text-success-soft-foreground",
                                            )}
                                        >
                                            {priceDeltaUp ? (
                                                <TrendingUpIcon
                                                    aria-hidden="true"
                                                    className="size-3"
                                                />
                                            ) : (
                                                <TrendingDownIcon
                                                    aria-hidden="true"
                                                    className="size-3"
                                                />
                                            )}
                                            较上轮{" "}
                                            {priceDeltaUp
                                                ? `+${formatCurrencyFixed(diff.priceDelta, { maxScale: 4 })}`
                                                : formatCurrencyFixed(
                                                      diff.priceDelta,
                                                      { maxScale: 4 },
                                                  )}
                                        </span>
                                    </div>
                                )}
                        </TableCell>
                        <TableCell
                            data-align="end"
                            className="py-3 text-right align-top"
                        >
                            {price?.tax_rate != null ? (
                                <RateValue
                                    value={multiplyFixed(
                                        price.tax_rate,
                                        "100",
                                        {
                                            leftMaxScale: 6,
                                            rightMaxScale: 0,
                                            outputScale: 2,
                                        },
                                    )}
                                    precision={2}
                                />
                            ) : (
                                <span className="text-muted-foreground">—</span>
                            )}
                        </TableCell>
                        {price === prices[0] && (
                            <TableCell
                                rowSpan={prices.length}
                                data-align="end"
                                className="num py-3 text-right align-top"
                            >
                                {subtotal != null ? (
                                    <MoneyValue
                                        value={subtotal}
                                        display="exact"
                                        showHint={false}
                                    />
                                ) : (
                                    <span className="text-muted-foreground/60">
                                        —
                                    </span>
                                )}
                            </TableCell>
                        )}
                        <TableCell className="num py-3 align-top">
                            {dueDate ? (
                                <span>{dueDate}</span>
                            ) : (
                                <span className="text-muted-foreground">
                                    未设置
                                </span>
                            )}
                        </TableCell>
                        {price === prices[0] && (
                            <TableCell
                                rowSpan={prices.length}
                                className="py-3 text-right align-top"
                            >
                                <Button
                                    id={`${prefix}-detail`}
                                    aria-haspopup="dialog"
                                    variant="ghost"
                                    size="sm"
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    onClick={onDetails}
                                >
                                    {line.fulfillment_kind === "physical" ? (
                                        <MapPinIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                            className="size-3.5"
                                        />
                                    ) : (
                                        <TruckIcon
                                            aria-hidden="true"
                                            data-icon="inline-start"
                                            className="size-3.5"
                                        />
                                    )}
                                    {line.fulfillment_kind === "physical"
                                        ? "配送地址"
                                        : "交付要求"}
                                </Button>
                            </TableCell>
                        )}
                    </TableRow>
                )
            })}
        </>
    )
}
