"use client"

import * as React from "react"
import { DownloadIcon } from "lucide-react"
import {
    ListSearchField,
    OptionCombobox,
    detailWorkspaceStyles,
} from "@/components/business"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Label } from "@/components/ui/label"
import { LoadingButton } from "@/components/ui/loading-button"
import { StatusBadge } from "@/components/ui/status-badge"
import { Switch } from "@/components/ui/switch"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
import { cn } from "@/lib/utils"
import { useInquirySkuDetailsQuery } from "../hooks/queries"
import { salesInquiryFeedback } from "../lib/feedback-view"
import { inquiryDate } from "../lib/format"
import {
    analyzeInquiryProducts,
    filterAndSortInquiryProducts,
    findPreviousFeedback,
    type ProductFilterKind,
    type ProductSortKind,
} from "../lib/products-comparison"
import { downloadSalesQuoteWorkbook } from "../lib/sales-quote-export"
import type { SalesInquiry } from "../types"
import { InquiryProductsTable } from "./inquiry-products-table"

const SORT_OPTIONS: readonly { value: ProductSortKind; label: string }[] = [
    { value: "default", label: "默认顺序" },
    { value: "subtotal_desc", label: "含税小计降序" },
    { value: "unit_price_desc", label: "单价降序" },
    { value: "margin_rate_asc", label: "毛利率升序（倒挂优先）" },
    { value: "shortage_desc", label: "缺口降序" },
]

export function SalesInquiryProducts({
    inquiry,
    chosenRound,
    onRoundChange,
    demand,
    revision,
    canReinquire = false,
    onRequestReinquiry,
}: {
    inquiry: SalesInquiry
    chosenRound: number | null
    onRoundChange: (round: number | null) => void
    demand: React.ReactNode
    revision?: React.ReactNode
    canReinquire?: boolean
    onRequestReinquiry?: (lineIds: string[]) => void
}) {
    const [filter, setFilter] = React.useState<ProductFilterKind>("all")
    const [search, setSearch] = React.useState("")
    const [sort, setSort] = React.useState<ProductSortKind>("default")
    const [showDiff, setShowDiff] = React.useState(false)
    const [exporting, setExporting] = React.useState(false)

    const editing = ["draft", "awaiting_sales_supplement"].includes(
        inquiry.status,
    )
    const waiting = ["awaiting_procurement", "procurement_processing"].includes(
        inquiry.status,
    )
    const feedback = salesInquiryFeedback(inquiry, chosenRound)
    const currentFeedback = salesInquiryFeedback(inquiry, null)
    const previousFeedback = feedback
        ? findPreviousFeedback(inquiry.feedbacks, feedback.round)
        : undefined
    const hasPreviousRound = Boolean(feedback && previousFeedback)

    const rounds = [...inquiry.feedbacks].sort(
        (left, right) => right.round - left.round,
    )
    const requirement = feedback
        ? inquiry.requirements.find(
              (item) => item.version === feedback.requirement_version,
          )?.data
        : inquiry.draft

    const skuDetails = useInquirySkuDetailsQuery(
        requirement?.lines.map((line) => line.sku_id) ?? [],
    )

    const analyzedRows = React.useMemo(
        () =>
            requirement
                ? analyzeInquiryProducts(
                      requirement.lines,
                      feedback,
                      previousFeedback,
                  )
                : [],
        [requirement, feedback, previousFeedback],
    )

    const counts = React.useMemo(() => {
        let available = 0
        let partial = 0
        let unavailable = 0
        let inverted = 0
        let deliveryAttention = 0
        let changed = 0
        for (const item of analyzedRows) {
            if (item.result?.conclusion === "available") available++
            else if (item.result?.conclusion === "partially_available")
                partial++
            else if (item.result?.conclusion === "unavailable") unavailable++
            if (item.margin?.inverted) inverted++
            if (item.hasDeliveryAttention) deliveryAttention++
            if (item.diff?.changed) changed++
        }
        return {
            total: analyzedRows.length,
            available,
            partial,
            unavailable,
            inverted,
            deliveryAttention,
            changed,
        }
    }, [analyzedRows])

    const effectiveFilter: ProductFilterKind = React.useMemo(() => {
        if (
            !feedback &&
            (filter === "available" ||
                filter === "partially_available" ||
                filter === "unavailable")
        ) {
            return "all"
        }
        if (filter === "inverted" && counts.inverted === 0) return "all"
        if (filter === "delivery_attention" && counts.deliveryAttention === 0)
            return "all"
        if (
            filter === "changed" &&
            (!hasPreviousRound || (counts.changed === 0 && !showDiff))
        ) {
            return "all"
        }
        return filter
    }, [counts, feedback, filter, hasPreviousRound, showDiff])

    const filteredRows = React.useMemo(
        () =>
            filterAndSortInquiryProducts(analyzedRows, {
                filter: effectiveFilter,
                search,
                sort,
            }),
        [analyzedRows, effectiveFilter, search, sort],
    )

    const historical =
        feedback &&
        (feedback.round !== inquiry.feedback_round ||
            waiting ||
            feedback.requirement_version !== inquiry.requirement_version)
    const accepted =
        feedback &&
        inquiry.acceptances.some(
            (item) => item.feedback_round === feedback.round,
        )
    const isLatestRound =
        Boolean(feedback) &&
        !waiting &&
        feedback?.round === inquiry.feedback_round
    const selectable = Boolean(canReinquire && isLatestRound && requirement)

    if (revision) return revision
    if (editing) return <div className="min-w-0">{demand}</div>

    const currentRoundLabel = `当前需求${waiting ? "（等待反馈）" : ""}`
    const formatRoundLabel = (item: (typeof rounds)[number]) =>
        `第 ${item.round} 轮 · 需求第 ${item.requirement_version} 版${item === currentFeedback ? "（最新）" : ""}`

    const filterCapsules: {
        id: ProductFilterKind
        label: string
        count: number
        dotClass?: string
        tone?: "warning" | "destructive" | "info"
    }[] = [{ id: "all", label: "全部", count: counts.total }]
    if (feedback) {
        filterCapsules.push(
            {
                id: "available",
                label: "可供",
                count: counts.available,
                dotClass: "bg-success",
            },
            {
                id: "partially_available",
                label: "部分可供",
                count: counts.partial,
                dotClass: "bg-warning",
            },
            {
                id: "unavailable",
                label: "不供应",
                count: counts.unavailable,
                dotClass: "bg-muted-foreground/55",
            },
        )
    }
    if (counts.inverted > 0) {
        filterCapsules.push({
            id: "inverted",
            label: "价格倒挂",
            count: counts.inverted,
            dotClass: "bg-destructive",
            tone: "destructive",
        })
    }
    if (counts.deliveryAttention > 0) {
        filterCapsules.push({
            id: "delivery_attention",
            label: "配送待核对",
            count: counts.deliveryAttention,
            dotClass: "bg-warning",
            tone: "warning",
        })
    }
    if (hasPreviousRound && (counts.changed > 0 || showDiff)) {
        filterCapsules.push({
            id: "changed",
            label: "本轮变动",
            count: counts.changed,
            dotClass: "bg-info",
            tone: "info",
        })
    }

    const handleExport = async () => {
        if (!feedback || !requirement || exporting) return
        setExporting(true)
        try {
            await downloadSalesQuoteWorkbook({
                inquiry,
                requirement,
                feedback,
                units: skuDetails.units,
            })
        } catch (failure) {
            toast.add({
                title: "导出报价明细失败",
                description: getErrorMessage(failure),
                type: "error",
            })
        } finally {
            setExporting(false)
        }
    }

    return (
        <div className="min-w-0 space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-body-compact">
                    <h2 className="text-section-title font-semibold tracking-tight text-foreground">
                        {feedback ? (
                            <span className="num">
                                第 {feedback.round} 轮反馈
                            </span>
                        ) : (
                            "商品需求"
                        )}
                    </h2>
                    <span className="num text-xs text-muted-foreground">
                        {feedback
                            ? `对应需求第 ${feedback.requirement_version} 版 · ${inquiryDate(feedback.published_at)}`
                            : `需求第 ${inquiry.requirement_version} 版`}
                    </span>
                    {historical && (
                        <StatusBadge label="历史反馈" tone="neutral" />
                    )}
                    {accepted && <StatusBadge label="已接受" tone="success" />}
                    {counts.deliveryAttention > 0 && (
                        <StatusBadge
                            tone="warning"
                            label={`配送待核对 ${counts.deliveryAttention} 项`}
                        />
                    )}
                </div>

                <div className="flex flex-wrap items-center gap-3">
                    {hasPreviousRound && (
                        <div className="flex items-center gap-2">
                            <Switch
                                id="sales-inquiry-products-compare-prev"
                                size="sm"
                                checked={showDiff}
                                onCheckedChange={setShowDiff}
                            />
                            <Label
                                htmlFor="sales-inquiry-products-compare-prev"
                                className="cursor-pointer text-xs text-muted-foreground"
                            >
                                对比上一轮变化
                            </Label>
                        </div>
                    )}
                    {(rounds.length > 1 ||
                        (!currentFeedback && rounds.length > 0)) && (
                        <div className="flex items-center gap-2">
                            <Label
                                htmlFor="sales-inquiry-products-round"
                                className="shrink-0 text-xs text-muted-foreground"
                            >
                                轮次
                            </Label>
                            <OptionCombobox
                                id="sales-inquiry-products-round"
                                size="sm"
                                aria-label="轮次"
                                allowClear={false}
                                value={
                                    feedback
                                        ? String(feedback.round)
                                        : "current"
                                }
                                options={[
                                    ...(!currentFeedback
                                        ? [
                                              {
                                                  value: "current",
                                                  label: currentRoundLabel,
                                              },
                                          ]
                                        : []),
                                    ...rounds.map((item) => ({
                                        value: String(item.round),
                                        label: formatRoundLabel(item),
                                    })),
                                ]}
                                getOptionId={(value) =>
                                    `sales-inquiry-products-round-${value}`
                                }
                                onValueChange={(value) => {
                                    if (!value) return
                                    const next = rounds.find(
                                        (item) => String(item.round) === value,
                                    )
                                    onRoundChange(next?.round ?? null)
                                }}
                            />
                        </div>
                    )}
                    {feedback &&
                        requirement &&
                        requirement.lines.length > 0 && (
                            <LoadingButton
                                id="sales-inquiry-products-export"
                                type="button"
                                variant="outline"
                                size="sm"
                                loading={exporting}
                                onClick={() => void handleExport()}
                            >
                                <DownloadIcon
                                    aria-hidden="true"
                                    data-icon="inline-start"
                                />
                                导出报价明细
                            </LoadingButton>
                        )}
                </div>
            </div>

            {requirement && requirement.lines.length > 0 && (
                <div className="flex flex-wrap items-center justify-between gap-3">
                    <div
                        role="group"
                        aria-label="按报价与核对状态筛选"
                        className={detailWorkspaceStyles.subTabs}
                    >
                        {filterCapsules.map((capsule) => {
                            const active = effectiveFilter === capsule.id
                            return (
                                <button
                                    key={capsule.id}
                                    id={`sales-inquiry-products-filter-${capsule.id}`}
                                    type="button"
                                    aria-pressed={active}
                                    data-active={active ? "true" : undefined}
                                    onClick={() => setFilter(capsule.id)}
                                    className={cn(
                                        detailWorkspaceStyles.subTab,
                                        "text-xs",
                                        !active &&
                                            capsule.tone === "destructive" &&
                                            "text-destructive-soft-foreground",
                                        !active &&
                                            capsule.tone === "warning" &&
                                            "text-warning-soft-foreground",
                                        !active &&
                                            capsule.tone === "info" &&
                                            "text-info-soft-foreground",
                                    )}
                                >
                                    {capsule.dotClass && (
                                        <span
                                            aria-hidden="true"
                                            className={cn(
                                                "size-1.5 shrink-0 rounded-full",
                                                capsule.dotClass,
                                            )}
                                        />
                                    )}
                                    <span>{capsule.label}</span>
                                    <span className="num text-muted-foreground">
                                        {capsule.count}
                                    </span>
                                </button>
                            )
                        })}
                    </div>
                    <div className="flex flex-wrap items-center gap-2">
                        <div className="w-60 max-w-full">
                            <ListSearchField
                                id="sales-inquiry-products-search"
                                value={search}
                                onChange={setSearch}
                                placeholder="搜索商品 / SKU / 规格"
                                aria-label="搜索商品、SKU 或规格"
                            />
                        </div>
                        <OptionCombobox
                            id="sales-inquiry-products-sort"
                            size="sm"
                            aria-label="排序方式"
                            allowClear={false}
                            value={sort}
                            options={SORT_OPTIONS}
                            onValueChange={(value) => {
                                if (
                                    value === "default" ||
                                    value === "subtotal_desc" ||
                                    value === "unit_price_desc" ||
                                    value === "margin_rate_asc" ||
                                    value === "shortage_desc"
                                ) {
                                    setSort(value)
                                }
                            }}
                            className="w-48 max-w-full"
                        />
                    </div>
                </div>
            )}

            {waiting && !feedback && (
                <Alert variant="info">
                    <AlertDescription>
                        {rounds.length
                            ? "当前需求正在重新询价，等待采购发布新反馈。上一轮报价可通过右上角“轮次”切换查阅。"
                            : "需求已提交，等待采购处理并发布报价反馈。"}
                    </AlertDescription>
                </Alert>
            )}

            {historical && (
                <p className="text-xs text-muted-foreground">
                    正在查看第{" "}
                    <span className="num">{feedback.requirement_version}</span>{" "}
                    版需求及反馈；最新需求为第{" "}
                    <span className="num">{inquiry.requirement_version}</span>{" "}
                    版。
                    {requirement?.note
                        ? `本版需求说明：${requirement.note}`
                        : ""}
                </p>
            )}

            {requirement ? (
                <InquiryProductsTable
                    key={feedback ? `round-${feedback.round}` : "current"}
                    requirement={requirement}
                    feedback={feedback}
                    previousFeedback={previousFeedback}
                    waiting={waiting}
                    rows={filteredRows}
                    showDiff={showDiff && hasPreviousRound}
                    selectable={selectable}
                    onRequestReinquiry={onRequestReinquiry}
                />
            ) : (
                <Alert variant="warning">
                    <AlertDescription>
                        该轮报价对应的历史需求明细加载失败，请刷新页面重试。
                    </AlertDescription>
                </Alert>
            )}
        </div>
    )
}
