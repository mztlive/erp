"use client"

import * as React from "react"
import {
    ChevronLeftIcon,
    ChevronRightIcon,
    ChevronsLeftIcon,
    ChevronsRightIcon,
    TruckIcon,
} from "lucide-react"
import {
    BusinessFailureState,
    DetailInlineTable,
    ListSearchField,
    MoneyValue,
    OptionCombobox,
    QuantityValue,
    QuickPreviewSheet,
    TableRowActions,
    TableToolbarScope,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import { useInquirySkuDetailsQuery } from "../hooks/queries"
import { deliveryProgress } from "../lib/delivery-progress"
import { inquiryDateInput } from "../lib/format"
import type { InquiryLine, InquiryRequirement } from "../types"
import { InquiryProductImage } from "./inquiry-product-image"
import { InquiryRequirementDetail } from "./inquiry-requirement-detail"

type RequirementFilterKind = "all" | "delivery_attention"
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

/** 与草稿商品表保持同一列顺序、缩略图融合与配送抽屉入口，只读展示已提交需求。 */
export function InquiryRequirementTable({
    requirement,
    procurement = false,
    idPrefix,
}: {
    requirement: InquiryRequirement
    procurement?: boolean
    idPrefix: string
}) {
    const [activeLineId, setActiveLineId] = React.useState<string | null>(null)
    const [filter, setFilter] = React.useState<RequirementFilterKind>("all")
    const [search, setSearch] = React.useState("")
    const [pageSizeKey, setPageSizeKey] = React.useState<PageSizeOption>("20")
    const [pageIndex, setPageIndex] = React.useState(0)
    const returnFocus = React.useRef<HTMLButtonElement | null>(null)

    const skuDetails = useInquirySkuDetailsQuery(
        requirement.lines.map((line) => line.sku_id),
    )

    const attentionLineIds = React.useMemo(() => {
        const ids = new Set<string>()
        for (const line of requirement.lines) {
            const progress = deliveryProgress(line)
            if (!progress.complete || progress.overAllocated) {
                ids.add(line.line_id)
            }
        }
        return ids
    }, [requirement.lines])

    const effectiveFilter: RequirementFilterKind =
        filter === "delivery_attention" && attentionLineIds.size === 0
            ? "all"
            : filter

    const filteredLines = React.useMemo(() => {
        const needle = search.trim().toLowerCase()
        return requirement.lines.filter((line) => {
            if (
                effectiveFilter === "delivery_attention" &&
                !attentionLineIds.has(line.line_id)
            ) {
                return false
            }
            if (!needle) return true
            return (
                line.product_name.toLowerCase().includes(needle) ||
                line.sku_code.toLowerCase().includes(needle) ||
                line.specification.toLowerCase().includes(needle)
            )
        })
    }, [requirement.lines, effectiveFilter, attentionLineIds, search])

    const pageLimit =
        pageSizeKey === "all" ? null : PAGE_SIZE_NUMERIC_MAP[pageSizeKey]
    const pageCount =
        pageLimit == null
            ? 1
            : Math.max(1, Math.ceil(filteredLines.length / pageLimit))
    const safePageIndex = Math.min(pageIndex, Math.max(0, pageCount - 1))
    const visibleLines = React.useMemo(() => {
        if (pageLimit == null) return filteredLines
        const start = safePageIndex * pageLimit
        return filteredLines.slice(start, start + pageLimit)
    }, [filteredLines, pageLimit, safePageIndex])

    const activeIndex = React.useMemo(
        () =>
            activeLineId
                ? filteredLines.findIndex(
                      (line) => line.line_id === activeLineId,
                  )
                : -1,
        [activeLineId, filteredLines],
    )
    const activeLine = requirement.lines.find(
        (line) => line.line_id === activeLineId,
    )

    const unitLabel = (code: string) =>
        skuDetails.units.get(code) ?? (skuDetails.isPending ? "加载中" : "")
    const productImage = (line: InquiryLine, detail = false) => (
        <InquiryProductImage
            key={line.sku_id}
            idPrefix={`${idPrefix}-${detail ? "detail" : toAutomationIdSegment(line.line_id)}-image`}
            size="sm"
            assetId={skuDetails.images.get(line.sku_id)}
            label={line.product_name}
            pending={
                !skuDetails.images.has(line.sku_id) && skuDetails.isPending
            }
            lookupFailed={
                !skuDetails.images.has(line.sku_id) && Boolean(skuDetails.error)
            }
            detail={detail}
        />
    )

    return (
        <TableToolbarScope>
            <section className="min-w-0 space-y-3" aria-label="商品需求">
                {skuDetails.error && (
                    <BusinessFailureState
                        id={`${idPrefix}-sku-details-retry`}
                        title="商品图片与单位资料读取失败"
                        error={skuDetails.error}
                        onRetry={() => void skuDetails.refetch()}
                    />
                )}
                {requirement.lines.length > 0 && (
                    <div className="flex flex-wrap items-center justify-between gap-3">
                        <div
                            role="group"
                            aria-label="按配送状态筛选需求"
                            className={detailWorkspaceStyles.subTabs}
                        >
                            <button
                                id={`${idPrefix}-filter-all`}
                                type="button"
                                aria-pressed={effectiveFilter === "all"}
                                data-active={
                                    effectiveFilter === "all"
                                        ? "true"
                                        : undefined
                                }
                                onClick={() => {
                                    setFilter("all")
                                    setPageIndex(0)
                                }}
                                className={cn(
                                    detailWorkspaceStyles.subTab,
                                    "text-xs",
                                )}
                            >
                                <span>全部</span>
                                <span className="num text-muted-foreground">
                                    {requirement.lines.length}
                                </span>
                            </button>
                            {attentionLineIds.size > 0 && (
                                <button
                                    id={`${idPrefix}-filter-delivery-attention`}
                                    type="button"
                                    aria-pressed={
                                        effectiveFilter === "delivery_attention"
                                    }
                                    data-active={
                                        effectiveFilter === "delivery_attention"
                                            ? "true"
                                            : undefined
                                    }
                                    onClick={() => {
                                        setFilter("delivery_attention")
                                        setPageIndex(0)
                                    }}
                                    className={cn(
                                        detailWorkspaceStyles.subTab,
                                        "text-xs",
                                        effectiveFilter !==
                                            "delivery_attention" &&
                                            "text-warning-soft-foreground",
                                    )}
                                >
                                    <span
                                        aria-hidden="true"
                                        className="size-1.5 shrink-0 rounded-full bg-warning"
                                    />
                                    <span>配送待核对</span>
                                    <span className="num text-muted-foreground">
                                        {attentionLineIds.size}
                                    </span>
                                </button>
                            )}
                        </div>
                        <div className="w-60 max-w-full">
                            <ListSearchField
                                id={`${idPrefix}-search`}
                                value={search}
                                onChange={(value) => {
                                    setSearch(value)
                                    setPageIndex(0)
                                }}
                                placeholder="搜索商品 / SKU / 规格"
                                aria-label="搜索商品、SKU 或规格"
                            />
                        </div>
                    </div>
                )}
                <DetailInlineTable
                    frame="none"
                    className="min-w-0 border-y border-border/70 [&>[data-slot=table-container]]:max-h-[68dvh] [&>[data-slot=table-container]]:overflow-y-auto"
                >
                    <Table
                        className={
                            procurement
                                ? "min-w-[760px] table-fixed"
                                : "min-w-[880px] table-fixed"
                        }
                    >
                        <TableHeader className="sticky top-0 z-10 bg-table-header">
                            <TableRow>
                                <TableHead>商品 / 规格</TableHead>
                                <TableHead data-align="end" className="w-32">
                                    需求数量
                                </TableHead>
                                {!procurement && (
                                    <TableHead
                                        data-align="end"
                                        className="w-32 text-right"
                                    >
                                        销售价
                                    </TableHead>
                                )}
                                <TableHead className="w-28">
                                    要求交付日
                                </TableHead>
                                <TableHead className="w-48">
                                    配送 / 交付
                                </TableHead>
                                <TableHead className="sticky top-0 right-0 z-20 w-28 text-right">
                                    操作
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {visibleLines.length === 0 ? (
                                <TableRow>
                                    <TableCell
                                        colSpan={procurement ? 5 : 6}
                                        className="h-28 text-center text-muted-foreground"
                                    >
                                        {requirement.lines.length === 0
                                            ? "暂无商品需求"
                                            : "当前筛选或搜索条件下无匹配商品"}
                                    </TableCell>
                                </TableRow>
                            ) : (
                                visibleLines.map((line) => {
                                    const prefix = `${idPrefix}-line-${toAutomationIdSegment(line.line_id)}`
                                    const unit = unitLabel(line.unit_code)
                                    const progress = deliveryProgress({
                                        ...line,
                                        unit_code: unit,
                                    })
                                    const active = line.line_id === activeLineId
                                    const specLine = [
                                        line.specification &&
                                        line.specification !== "无规格"
                                            ? line.specification
                                            : null,
                                        `SKU ${line.sku_code}`,
                                    ]
                                        .filter(Boolean)
                                        .join(" · ")
                                    const dueDate = inquiryDateInput(
                                        line.delivery_due_at,
                                    )
                                    return (
                                        <TableRow
                                            key={line.line_id}
                                            data-state={
                                                active ? "selected" : undefined
                                            }
                                        >
                                            <TableCell className="whitespace-normal py-3 align-top">
                                                <div className="flex items-start gap-2.5">
                                                    {productImage(line)}
                                                    <div className="min-w-0 flex-1">
                                                        <p className="font-medium text-foreground wrap-anywhere">
                                                            {line.product_name}
                                                        </p>
                                                        <p
                                                            className="num mt-0.5 truncate text-xs text-muted-foreground"
                                                            title={specLine}
                                                        >
                                                            {specLine}
                                                        </p>
                                                    </div>
                                                </div>
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num py-3 text-right align-top"
                                            >
                                                <QuantityValue
                                                    value={line.quantity}
                                                    unit={unit}
                                                />
                                            </TableCell>
                                            {!procurement && (
                                                <TableCell
                                                    data-align="end"
                                                    className="num py-3 text-right align-top"
                                                >
                                                    {line.sales_reference_price_gross ? (
                                                        <MoneyValue
                                                            value={
                                                                line.sales_reference_price_gross
                                                            }
                                                            display="exact"
                                                            showHint={false}
                                                        />
                                                    ) : (
                                                        <span className="text-muted-foreground">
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
                                            <TableCell className="whitespace-normal py-3 align-top">
                                                <button
                                                    id={`${prefix}-delivery-preview`}
                                                    type="button"
                                                    onClick={(event) => {
                                                        returnFocus.current =
                                                            event.currentTarget
                                                        setActiveLineId(
                                                            line.line_id,
                                                        )
                                                    }}
                                                    className={cn(
                                                        "group/delivery -mx-1.5 -my-1 flex w-[calc(100%+0.75rem)] flex-col items-start gap-1 rounded-md px-1.5 py-1 text-left transition-colors",
                                                        "hover:bg-muted/70 focus-visible:outline-2 focus-visible:outline-ring",
                                                    )}
                                                >
                                                    <span className="flex w-full items-center justify-between gap-1">
                                                        <StatusBadge
                                                            className="h-auto min-h-5 max-w-full justify-start text-left whitespace-normal wrap-anywhere"
                                                            tone={
                                                                progress.complete &&
                                                                !progress.overAllocated
                                                                    ? "neutral"
                                                                    : "warning"
                                                            }
                                                            label={
                                                                progress.label
                                                            }
                                                        />
                                                        <ChevronRightIcon
                                                            aria-hidden="true"
                                                            className="size-3.5 shrink-0 text-muted-foreground/45 transition-colors group-hover/delivery:text-primary"
                                                        />
                                                    </span>
                                                    {line.delivery_terms && (
                                                        <span className="line-clamp-2 text-xs text-muted-foreground wrap-anywhere">
                                                            {
                                                                line.delivery_terms
                                                            }
                                                        </span>
                                                    )}
                                                </button>
                                            </TableCell>
                                            <TableCell className="sticky right-0 z-1 bg-card py-3 align-top group-hover/row:bg-row-hover group-data-[state=selected]/row:bg-row-selected">
                                                <TableRowActions
                                                    moreId={`${prefix}-more`}
                                                    moreLabel={`${line.product_name}更多操作`}
                                                    moreIconOnly
                                                    actions={[
                                                        {
                                                            id: `${prefix}-delivery`,
                                                            label:
                                                                line.fulfillment_kind ===
                                                                "physical"
                                                                    ? "配送地址"
                                                                    : "交付",
                                                            icon: TruckIcon,
                                                            onClick: (
                                                                event,
                                                            ) => {
                                                                returnFocus.current =
                                                                    event.currentTarget as HTMLButtonElement
                                                                setActiveLineId(
                                                                    line.line_id,
                                                                )
                                                            },
                                                        },
                                                    ]}
                                                />
                                            </TableCell>
                                        </TableRow>
                                    )
                                })
                            )}
                        </TableBody>
                    </Table>
                </DetailInlineTable>
                {filteredLines.length > 0 && (
                    <div
                        data-slot="requirement-table-pagination"
                        className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 py-2 text-xs text-muted-foreground"
                    >
                        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                            <label
                                htmlFor={`${idPrefix}-page-size`}
                                className="flex items-center gap-2"
                            >
                                <span>每页显示</span>
                                <OptionCombobox
                                    id={`${idPrefix}-page-size`}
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
                            <span className="num">
                                共 {filteredLines.length} 项
                            </span>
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
                                        id={`${idPrefix}-first-page`}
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
                                        id={`${idPrefix}-prev-page`}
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
                                        id={`${idPrefix}-next-page`}
                                        type="button"
                                        variant="outline"
                                        size="icon-sm"
                                        disabled={
                                            safePageIndex >= pageCount - 1
                                        }
                                        onClick={() =>
                                            setPageIndex((prev) =>
                                                Math.min(
                                                    pageCount - 1,
                                                    prev + 1,
                                                ),
                                            )
                                        }
                                        aria-label="下一页"
                                    >
                                        <ChevronRightIcon aria-hidden="true" />
                                    </Button>
                                    <Button
                                        id={`${idPrefix}-last-page`}
                                        type="button"
                                        variant="outline"
                                        size="icon-sm"
                                        disabled={
                                            safePageIndex >= pageCount - 1
                                        }
                                        onClick={() =>
                                            setPageIndex(pageCount - 1)
                                        }
                                        aria-label="最后一页"
                                    >
                                        <ChevronsRightIcon aria-hidden="true" />
                                    </Button>
                                </div>
                            </div>
                        )}
                    </div>
                )}
            </section>
            <QuickPreviewSheet
                idPrefix={`${idPrefix}-delivery`}
                size="detail"
                open={Boolean(activeLine)}
                onOpenChange={(open) => {
                    if (!open) setActiveLineId(null)
                }}
                finalFocus={returnFocus}
                title={activeLine?.product_name ?? "配送与交付"}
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
                    activeLine && filteredLines.length > 0 ? (
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <span className="num text-xs text-muted-foreground">
                                {activeIndex >= 0
                                    ? `第 ${activeIndex + 1} / ${filteredLines.length} 项`
                                    : `共 ${filteredLines.length} 项`}
                            </span>
                            <div className="flex items-center gap-1">
                                <Button
                                    id={`${idPrefix}-delivery-prev`}
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={activeIndex <= 0}
                                    onClick={() => {
                                        const prev =
                                            filteredLines[activeIndex - 1]
                                        if (prev) setActiveLineId(prev.line_id)
                                    }}
                                >
                                    <ChevronLeftIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                    上一项
                                </Button>
                                <Button
                                    id={`${idPrefix}-delivery-next`}
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={
                                        activeIndex < 0 ||
                                        activeIndex >= filteredLines.length - 1
                                    }
                                    onClick={() => {
                                        const next =
                                            filteredLines[activeIndex + 1]
                                        if (next) setActiveLineId(next.line_id)
                                    }}
                                >
                                    下一项
                                    <ChevronRightIcon
                                        aria-hidden="true"
                                        className="size-3.5"
                                    />
                                </Button>
                            </div>
                        </div>
                    ) : undefined
                }
                footer={
                    <Button
                        id={`${idPrefix}-delivery-done`}
                        type="button"
                        variant="outline"
                        onClick={() => setActiveLineId(null)}
                    >
                        关闭
                    </Button>
                }
            >
                <div
                    key={activeLine?.line_id}
                    className="min-h-0 flex-1 overflow-y-auto px-sheet-inline py-5"
                >
                    {activeLine && (
                        <InquiryRequirementDetail
                            line={activeLine}
                            unit={unitLabel(activeLine.unit_code)}
                            procurement={procurement}
                            image={productImage(activeLine, true)}
                        />
                    )}
                </div>
            </QuickPreviewSheet>
        </TableToolbarScope>
    )
}
