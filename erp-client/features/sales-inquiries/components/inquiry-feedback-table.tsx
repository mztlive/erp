"use client"

import * as React from "react"
import {
    BanIcon,
    CheckCheckIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    EraserIcon,
    SearchIcon,
    Settings2Icon,
    XIcon,
} from "lucide-react"
import {
    BusinessFailureState,
    DetailInlineTable,
    MoneyValue,
    OptionCombobox,
    TableToolbarScope,
    detailWorkspaceStyles,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
    Popover,
    PopoverContent,
    PopoverDescription,
    PopoverHeader,
    PopoverTitle,
    PopoverTrigger,
} from "@/components/ui/popover"
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { Textarea } from "@/components/ui/textarea"
import { toast } from "@/components/ui/toast"
import { TooltipProvider } from "@/components/ui/tooltip"
import { useSupplierOfferingsForSkusQuery } from "@/features/supplier-offerings/hooks/queries"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import { useInquirySkuDetailsQuery } from "../hooks/queries"
import { useInternalQuotes } from "../hooks/use-internal-quotes"
import {
    applyFeedbackTerms,
    changeFeedbackConclusion,
    feedbackCommonTerms,
    feedbackFieldTarget,
    feedbackIssues,
    type FeedbackIssue,
} from "../lib/feedback-editing"
import {
    feedbackLineSubtotal,
    summarizeFeedback,
} from "../lib/feedback-summary"
import {
    latestSupplierQuotes,
    type InternalQuote,
} from "../lib/internal-quotes"
import { type InquiryFeedbackLine, type InquiryLine } from "../types"
import { InquiryFeedbackCommonTerms } from "./inquiry-feedback-common-terms"
import { InquiryFeedbackPasteDialog } from "./inquiry-feedback-paste-dialog"
import {
    InquiryFeedbackRow,
    type FeedbackNavColumn,
} from "./inquiry-feedback-row"

type EditableFeedbackTableProps = {
    readOnly?: false
    inquiryId: string
    taskId: string
    feedbackRound: number
    onChange: (lines: InquiryFeedbackLine[]) => void
    validationRequest: number
    onInternalQuote?: (lineId: string) => void
    disabled: boolean
    toolbarActions?: React.ReactNode
    batchPricingAction?: React.ReactNode
    quoteWorkbookActions?: React.ReactNode
    extraCostsFooter?: React.ReactNode
    onSelectedIdsChange?: (ids: ReadonlySet<string>) => void
    feesTotal?: never
    feeCount?: never
}
type ReadonlyFeedbackTableProps = {
    readOnly: true
    inquiryId?: never
    taskId?: never
    feedbackRound?: never
    onChange?: never
    validationRequest?: never
    onInternalQuote?: never
    disabled?: never
    toolbarActions?: never
    batchPricingAction?: never
    quoteWorkbookActions?: never
    extraCostsFooter?: never
    onSelectedIdsChange?: never
    feesTotal?: string | null
    feeCount?: number
}

type LineFilter =
    | "all"
    | "pending"
    | "anomaly"
    | "partially_available"
    | "unavailable"
    | "no_quote"
    | "complete"

type PageSizeOption = "20" | "50" | "100" | "all"
type TableDensity = "compact" | "comfortable"

const PAGE_SIZE_MAP = {
    "20": 20,
    "50": 50,
    "100": 100,
} as const

const UNAVAILABLE_QUICK_PHRASES = [
    "停产",
    "暂无货源",
    "交期无法满足",
    "起订量不满足",
    "供应商停供",
] as const

const EMPTY_ISSUES: readonly FeedbackIssue[] = []
const EMPTY_QUOTES: InternalQuote[] = []
const EMPTY_TOUCHED: readonly string[] = []

const rowComputationCache = new WeakMap<
    InquiryFeedbackLine,
    WeakMap<
        InquiryLine,
        { issues: readonly FeedbackIssue[]; subtotal: string | null }
    >
>()

function computeRowMeta(
    value: InquiryFeedbackLine,
    line: InquiryLine,
    readOnly: boolean,
): { issues: readonly FeedbackIssue[]; subtotal: string | null } {
    if (readOnly) {
        return {
            issues: EMPTY_ISSUES,
            subtotal: feedbackLineSubtotal(value, line),
        }
    }
    let byLine = rowComputationCache.get(value)
    if (!byLine) {
        byLine = new WeakMap()
        rowComputationCache.set(value, byLine)
    }
    const cached = byLine.get(line)
    if (cached) return cached
    const computed = {
        issues: feedbackIssues(value, line),
        subtotal: feedbackLineSubtotal(value, line),
    }
    byLine.set(line, computed)
    return computed
}

export function InquiryFeedbackTable({
    lines,
    demand,
    onChange,
    validationRequest = 0,
    onInternalQuote,
    disabled = false,
    toolbarActions,
    batchPricingAction,
    quoteWorkbookActions,
    extraCostsFooter,
    onSelectedIdsChange,
    feesTotal = null,
    feeCount = 0,
    inquiryId = "",
    taskId = "",
    feedbackRound = 0,
    readOnly = false,
    idPrefix = "procurement-feedback",
    workbench = false,
    lineLocation,
}: {
    lines: InquiryFeedbackLine[]
    demand: InquiryLine[]
    idPrefix?: string
    workbench?: boolean
    lineLocation?: { lineId: string }
} & (EditableFeedbackTableProps | ReadonlyFeedbackTableProps)) {
    const rowPrefix = readOnly ? idPrefix : "procurement-inquiry"
    const editable = !readOnly
    const quoteQuery = useInternalQuotes(
        inquiryId,
        taskId,
        editable && Boolean(onInternalQuote),
    )
    const offerings = useSupplierOfferingsForSkusQuery(
        editable && onInternalQuote ? demand.map((line) => line.sku_id) : [],
    )
    const quotesByLine = React.useMemo(() => {
        const active = new Set(
            offerings.data
                ?.filter((item) => item.status === "ACTIVE")
                .map((item) => item.id),
        )
        const grouped = new Map<string, InternalQuote[]>()
        for (const quote of latestSupplierQuotes(quoteQuery.data ?? [])) {
            if (active.has(quote.supplier_offering_id))
                grouped.set(quote.line_id, [
                    ...(grouped.get(quote.line_id) ?? []),
                    quote,
                ])
        }
        return grouped
    }, [quoteQuery.data, offerings.data])

    const common = feedbackCommonTerms(lines)
    const defaultTerms = React.useMemo(
        () => ({
            tax_rate:
                common.tax_rate === "" ? null : (common.tax_rate ?? undefined),
        }),
        [common.tax_rate],
    )
    const sku = useInquirySkuDetailsQuery(demand.map((line) => line.sku_id))
    const [filter, setFilter] = React.useState<LineFilter>("all")
    const [searchText, setSearchText] = React.useState("")
    const [page, setPage] = React.useState(0)
    const [pageSizeOption, setPageSizeOption] =
        React.useState<PageSizeOption>("20")
    const [checkedIds, setCheckedIds] = React.useState<ReadonlySet<string>>(
        () => new Set(),
    )
    const [showTax, setShowTax] = React.useState(() => !workbench)
    const [density, setDensity] = React.useState<TableDensity>(() =>
        workbench ? "compact" : "comfortable",
    )
    const [batchUnavailableOpen, setBatchUnavailableOpen] =
        React.useState(false)
    const [batchUnavailableReason, setBatchUnavailableReason] =
        React.useState("")
    const [highlightedLine, setHighlightedLine] = React.useState<string>()
    const [location, setLocation] = React.useState<{
        lineId: string
        target?: string
    }>()
    const highlightTimer = React.useRef<ReturnType<typeof setTimeout>>(null)
    const lastCheckedIdRef = React.useRef<string | null>(null)
    const [touchedFields, setTouchedFields] = React.useState<
        Record<string, readonly string[]>
    >({})

    const markTouched = React.useCallback((lineId: string, field: string) => {
        setTouchedFields((current) => {
            const existing = current[lineId] ?? []
            if (existing.includes(field)) return current
            return { ...current, [lineId]: [...existing, field] }
        })
    }, [])

    const clearLineTouched = React.useCallback((lineId: string) => {
        setTouchedFields((current) => {
            if (!(lineId in current)) return current
            const next = { ...current }
            delete next[lineId]
            return next
        })
    }, [])

    React.useEffect(() => {
        onSelectedIdsChange?.(checkedIds)
    }, [checkedIds, onSelectedIdsChange])

    const summary = React.useMemo(
        () => summarizeFeedback(lines, demand, []),
        [lines, demand],
    )

    const allRows = React.useMemo(() => {
        const demandById = new Map(demand.map((line) => [line.line_id, line]))
        return lines.flatMap((value) => {
            const line = demandById.get(value.line_id)
            if (!line) return []
            const meta = computeRowMeta(value, line, readOnly)
            return [
                {
                    value,
                    line,
                    issues: meta.issues,
                    subtotal: meta.subtotal,
                },
            ]
        })
    }, [lines, demand, readOnly])

    const filterCounts = React.useMemo(() => {
        let pending = 0
        let anomaly = 0
        let partial = 0
        let unavailable = 0
        let noQuote = 0
        let complete = 0
        for (const row of allRows) {
            if (row.value.conclusion === "pending") pending += 1
            else if (row.issues.length > 0) anomaly += 1
            if (row.value.conclusion === "partially_available") partial += 1
            if (row.value.conclusion === "unavailable") unavailable += 1
            if ((quotesByLine.get(row.line.line_id)?.length ?? 0) === 0)
                noQuote += 1
            if (row.issues.length === 0) complete += 1
        }
        return {
            all: allRows.length,
            pending,
            anomaly,
            partially_available: partial,
            unavailable,
            no_quote: noQuote,
            complete,
        }
    }, [allRows, quotesByLine])

    const normalizedSearch = searchText.trim().toLowerCase()
    const rows = React.useMemo(() => {
        if (readOnly) return allRows
        return allRows.filter((row) => {
            if (filter === "pending" && row.value.conclusion !== "pending")
                return false
            if (
                filter === "anomaly" &&
                (row.value.conclusion === "pending" || row.issues.length === 0)
            )
                return false
            if (
                filter === "partially_available" &&
                row.value.conclusion !== "partially_available"
            )
                return false
            if (
                filter === "unavailable" &&
                row.value.conclusion !== "unavailable"
            )
                return false
            if (
                filter === "no_quote" &&
                (quotesByLine.get(row.line.line_id)?.length ?? 0) > 0
            )
                return false
            if (filter === "complete" && row.issues.length > 0) return false
            if (normalizedSearch) {
                const haystack = [
                    row.line.product_name,
                    row.line.sku_code,
                    row.line.specification,
                ]
                    .join(" ")
                    .toLowerCase()
                if (!haystack.includes(normalizedSearch)) return false
            }
            return true
        })
    }, [allRows, filter, normalizedSearch, quotesByLine, readOnly])

    const effectivePageSize =
        readOnly || pageSizeOption === "all"
            ? Math.max(1, rows.length)
            : PAGE_SIZE_MAP[pageSizeOption]
    const totalPages =
        readOnly || pageSizeOption === "all"
            ? 1
            : Math.max(1, Math.ceil(rows.length / effectivePageSize))
    const currentPage = Math.min(page, totalPages - 1)
    const visibleRows =
        readOnly || pageSizeOption === "all"
            ? rows
            : rows.slice(
                  currentPage * effectivePageSize,
                  (currentPage + 1) * effectivePageSize,
              )

    const linesRef = React.useRef(lines)
    linesRef.current = lines
    const onChangeRef = React.useRef(onChange)
    onChangeRef.current = onChange
    const disabledRef = React.useRef(disabled)
    disabledRef.current = disabled
    const rowsRef = React.useRef(rows)
    rowsRef.current = rows
    const visibleRowsRef = React.useRef(visibleRows)
    visibleRowsRef.current = visibleRows

    const handleLineChange = React.useCallback(
        (value: InquiryFeedbackLine) => {
            if (readOnly || disabledRef.current) return
            onChangeRef.current?.(
                linesRef.current.map((item) =>
                    item.line_id === value.line_id ? value : item,
                ),
            )
        },
        [readOnly],
    )

    const locateLine = React.useCallback(
        (lineId: string, target?: string) => {
            if (editable) {
                setFilter("all")
                setSearchText("")
                if (target === "tax-rate") setShowTax(true)
                const targetIndex = allRows.findIndex(
                    (row) => row.line.line_id === lineId,
                )
                if (targetIndex >= 0 && pageSizeOption !== "all") {
                    setPage(
                        Math.floor(targetIndex / PAGE_SIZE_MAP[pageSizeOption]),
                    )
                }
            }
            setLocation({ lineId, target })
        },
        [allRows, editable, pageSizeOption],
    )

    React.useLayoutEffect(() => {
        if (!location) return
        const { lineId, target } = location
        const prefix = `${rowPrefix}-line-${toAutomationIdSegment(lineId)}`
        const targetId =
            target === "conclusion"
                ? `${prefix}-conclusion-available`
                : `${prefix}-${target}`
        const frame = requestAnimationFrame(() => {
            const row = document.getElementById(prefix)
            const element = target
                ? (document.getElementById(targetId) ??
                  document.getElementById(`${prefix}-${target}`))
                : row
            if (editable && row) {
                if (highlightTimer.current) clearTimeout(highlightTimer.current)
                setHighlightedLine(lineId)
                highlightTimer.current = setTimeout(
                    () => setHighlightedLine(undefined),
                    2200,
                )
            }
            const scrollTarget = editable ? (row ?? element) : element
            scrollTarget?.scrollIntoView({
                block: "center",
                inline: "nearest",
                behavior:
                    editable &&
                    !window.matchMedia("(prefers-reduced-motion: reduce)")
                        .matches
                        ? "smooth"
                        : "auto",
            })
            const focusTarget = element ?? row
            focusTarget?.focus({ preventScroll: true })
        })
        return () => cancelAnimationFrame(frame)
    }, [location, rowPrefix, editable])

    const focusIssue = React.useCallback(
        (value: InquiryFeedbackLine, field: string) =>
            locateLine(value.line_id, feedbackFieldTarget(value, field)),
        [locateLine],
    )

    React.useEffect(
        () => () => {
            if (highlightTimer.current) clearTimeout(highlightTimer.current)
        },
        [],
    )

    React.useEffect(() => {
        if (lineLocation) locateLine(lineLocation.lineId)
    }, [lineLocation, locateLine])

    React.useEffect(() => {
        if (readOnly || !validationRequest) return
        const first = allRows.find((row) => row.issues.length)
        if (!first) return
        const hiddenByFilter = !rows.some(
            (row) => row.line.line_id === first.line.line_id,
        )
        if (hiddenByFilter) {
            setFilter("all")
            setSearchText("")
        }
        focusIssue(first.value, first.issues[0].field)
        // 仅发布校验或外部定位触发聚焦；输入时不抢焦点。
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [validationRequest, readOnly])

    const handleToggleCheck = React.useCallback(
        (lineId: string, checked: boolean, shiftKey: boolean) => {
            setCheckedIds((previous) => {
                const next = new Set(previous)
                if (shiftKey && lastCheckedIdRef.current) {
                    const currentRows = rowsRef.current
                    const anchorIdx = currentRows.findIndex(
                        (item) =>
                            item.line.line_id === lastCheckedIdRef.current,
                    )
                    const targetIdx = currentRows.findIndex(
                        (item) => item.line.line_id === lineId,
                    )
                    if (anchorIdx >= 0 && targetIdx >= 0) {
                        const start = Math.min(anchorIdx, targetIdx)
                        const end = Math.max(anchorIdx, targetIdx)
                        for (let i = start; i <= end; i += 1) {
                            const id = currentRows[i].line.line_id
                            if (checked) next.add(id)
                            else next.delete(id)
                        }
                        return next
                    }
                }
                if (checked) next.add(lineId)
                else next.delete(lineId)
                return next
            })
            lastCheckedIdRef.current = lineId
        },
        [],
    )

    const handleVerticalNavigate = React.useCallback(
        (lineId: string, column: FeedbackNavColumn, direction: 1 | -1) => {
            const currentVisible = visibleRowsRef.current
            const currentIdx = currentVisible.findIndex(
                (item) => item.line.line_id === lineId,
            )
            if (currentIdx < 0) return
            let cursor = currentIdx + direction
            while (cursor >= 0 && cursor < currentVisible.length) {
                const targetLineId = currentVisible[cursor].line.line_id
                const targetId = `${rowPrefix}-line-${toAutomationIdSegment(targetLineId)}-${column}`
                const element = document.getElementById(
                    targetId,
                ) as HTMLInputElement | null
                if (element && !element.disabled) {
                    element.focus()
                    element.scrollIntoView({ block: "nearest" })
                    return
                }
                cursor += direction
            }
        },
        [rowPrefix],
    )

    const checkedRows = allRows.filter(({ value }) =>
        checkedIds.has(value.line_id),
    )
    const checkedLines = checkedRows.map(({ value }) => value)
    const batchRows = checkedLines.length > 0 ? checkedRows : rows
    const visiblePendingCount = batchRows.filter(
        ({ value }) => value.conclusion === "pending",
    ).length

    const markPendingAvailable = () => {
        if (readOnly || disabled) return
        const targetLines = new Map(
            batchRows.map(({ value, line }) => [value.line_id, line]),
        )
        let changed = 0
        const nextLines = lines.map((value) => {
            const line = targetLines.get(value.line_id)
            if (value.conclusion !== "pending" || !line) return value
            changed++
            return changeFeedbackConclusion(
                value,
                line,
                "available",
                defaultTerms,
            )
        })
        if (changed > 0) onChange?.(nextLines)
        toast.add({
            title:
                changed > 0
                    ? `已将 ${changed} 件待确认商品设为可供应`
                    : "当前范围内没有待确认商品。",
            description:
                changed > 0 ? "可供数量等于需求，请填写供给单价。" : undefined,
            type: changed > 0 ? "success" : "info",
        })
    }

    const applyBatchUnavailable = () => {
        if (readOnly || disabled || checkedLines.length === 0) return
        const trimmed = batchUnavailableReason.trim()
        if (!trimmed) {
            toast.add({ title: "请填写统一的不供应原因", type: "warning" })
            return
        }
        const demandById = new Map(demand.map((item) => [item.line_id, item]))
        const nextLines = lines.map((value) => {
            if (!checkedIds.has(value.line_id)) return value
            const demandLine = demandById.get(value.line_id)
            if (!demandLine) return value
            return {
                ...changeFeedbackConclusion(
                    value,
                    demandLine,
                    "unavailable",
                    defaultTerms,
                ),
                public_note: trimmed,
            }
        })
        onChange?.(nextLines)
        setBatchUnavailableOpen(false)
        setBatchUnavailableReason("")
        toast.add({
            title: `已将 ${checkedLines.length} 项商品设为不供应`,
            type: "success",
        })
    }

    const clearCheckedPrices = () => {
        if (readOnly || disabled || checkedLines.length === 0) return
        let cleared = 0
        const nextLines = lines.map((value) => {
            if (!checkedIds.has(value.line_id)) return value
            if (value.conclusion === "unavailable" || !value.prices.length)
                return value
            const hasAnyPrice = value.prices.some(
                (p) => p.unit_price_gross !== null && p.unit_price_gross !== "",
            )
            if (!hasAnyPrice) return value
            cleared += 1
            return {
                ...value,
                prices: value.prices.map((price) => ({
                    ...price,
                    unit_price_gross: null,
                })),
            }
        })
        if (cleared > 0) {
            onChange?.(nextLines)
        }
        toast.add({
            title:
                cleared > 0
                    ? `已清空 ${cleared} 项商品的供给单价`
                    : "已选商品暂无可清空的单价",
            type: cleared > 0 ? "success" : "info",
        })
    }

    const compact = readOnly ? workbench : density === "compact"
    const taxVisible = readOnly ? true : showTax
    // 编辑态列：复选框 + 商品 + 结论 + 可供/需求 + 单价 + (税率?) + 要求交付 + 小计
    // 只读态列：商品与交付 + 结论 + 可供/需求 + 单价 + 税率 + 小计
    const columnCount = editable ? (taxVisible ? 8 : 7) : 6
    const pageCheckedCount = visibleRows.filter(({ value }) =>
        checkedIds.has(value.line_id),
    ).length
    const allPageChecked =
        visibleRows.length > 0 && pageCheckedCount === visibleRows.length
    const allFilteredChecked =
        rows.length > 0 &&
        rows.every(({ value }) => checkedIds.has(value.line_id))
    const checkPageRows = (checked: boolean) => {
        setCheckedIds((previous) => {
            const next = new Set(previous)
            for (const { value } of visibleRows) {
                if (checked) next.add(value.line_id)
                else next.delete(value.line_id)
            }
            return next
        })
    }
    const checkAllFilteredRows = () => {
        setCheckedIds((previous) => {
            const next = new Set(previous)
            for (const { value } of rows) {
                next.add(value.line_id)
            }
            return next
        })
    }

    const filterTabs: readonly {
        id: LineFilter
        label: string
        count: number
    }[] = [
        { id: "all", label: "全部", count: filterCounts.all },
        { id: "pending", label: "待回复", count: filterCounts.pending },
        { id: "anomaly", label: "异常", count: filterCounts.anomaly },
        {
            id: "partially_available",
            label: "部分可供",
            count: filterCounts.partially_available,
        },
        {
            id: "unavailable",
            label: "不供应",
            count: filterCounts.unavailable,
        },
        {
            id: "no_quote",
            label: "无供应商报价",
            count: filterCounts.no_quote,
        },
        { id: "complete", label: "已完成", count: filterCounts.complete },
    ]

    return (
        <TooltipProvider delay={200}>
            <TableToolbarScope>
                <section
                    className="min-w-0 space-y-2.5"
                    aria-label="采购商品反馈"
                >
                    {onInternalQuote && quoteQuery.isError && (
                        <BusinessFailureState
                            id="procurement-feedback-quotes-retry"
                            title="供应商报价参考读取失败"
                            error={quoteQuery.error}
                            onRetry={() => void quoteQuery.refetch()}
                        />
                    )}
                    {onInternalQuote && offerings.isError && (
                        <BusinessFailureState
                            id="procurement-feedback-offerings-retry"
                            title="供给资料读取失败，暂不能比较报价"
                            error={offerings.error}
                            onRetry={() => void offerings.refetch()}
                        />
                    )}
                    {sku.error && (
                        <BusinessFailureState
                            id={`${idPrefix}-sku-retry`}
                            title="商品图片与单位资料读取失败"
                            error={sku.error}
                            onRetry={() => void sku.refetch()}
                        />
                    )}

                    {editable && (
                        <div className="space-y-2">
                            <div
                                data-slot="inquiry-feedback-toolbar"
                                className="flex min-h-10 min-w-0 flex-wrap items-center gap-x-2 gap-y-1.5"
                            >
                                <div
                                    role="group"
                                    aria-label="按反馈状态筛选"
                                    className={detailWorkspaceStyles.subTabs}
                                >
                                    {filterTabs.map((tab) => {
                                        const active = filter === tab.id
                                        const highlightWarning =
                                            (tab.id === "pending" ||
                                                tab.id === "anomaly") &&
                                            tab.count > 0
                                        return (
                                            <button
                                                key={tab.id}
                                                id={`${idPrefix}-filter-${tab.id}`}
                                                type="button"
                                                aria-pressed={active}
                                                data-active={
                                                    active ? "true" : undefined
                                                }
                                                className={
                                                    detailWorkspaceStyles.subTab
                                                }
                                                onClick={() => {
                                                    setFilter(tab.id)
                                                    setPage(0)
                                                }}
                                            >
                                                {highlightWarning ? (
                                                    <span
                                                        aria-hidden="true"
                                                        className="size-1.5 shrink-0 rounded-full bg-warning"
                                                    />
                                                ) : null}
                                                <span>{tab.label}</span>
                                                <span
                                                    className={cn(
                                                        "num text-xs",
                                                        active
                                                            ? highlightWarning
                                                                ? "text-warning-soft-foreground"
                                                                : "text-primary"
                                                            : highlightWarning
                                                              ? "text-warning-soft-foreground"
                                                              : "text-muted-foreground/75",
                                                    )}
                                                >
                                                    {tab.count}
                                                </span>
                                            </button>
                                        )
                                    })}
                                </div>

                                <div className="relative min-w-32 max-w-52 flex-1">
                                    <SearchIcon
                                        aria-hidden="true"
                                        className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
                                    />
                                    <Input
                                        id={`${idPrefix}-search`}
                                        size="sm"
                                        type="search"
                                        value={searchText}
                                        aria-label="筛选商品名称、规格或 SKU"
                                        placeholder="筛商品 / SKU"
                                        className="min-w-0 border-transparent bg-surface-sunken pr-7 pl-7 shadow-none hover:bg-card focus-visible:bg-card [&::-webkit-search-cancel-button]:hidden"
                                        onChange={(event) => {
                                            setSearchText(event.target.value)
                                            setPage(0)
                                        }}
                                        onKeyDown={(event) => {
                                            if (event.key === "Enter")
                                                event.preventDefault()
                                        }}
                                    />
                                    {searchText && (
                                        <Button
                                            id={`${idPrefix}-search-clear`}
                                            type="button"
                                            variant="ghost"
                                            size="icon-xs"
                                            aria-label="清空商品筛选"
                                            className="absolute top-1/2 right-0.5 -translate-y-1/2"
                                            onClick={() => {
                                                setSearchText("")
                                                setPage(0)
                                            }}
                                        >
                                            <XIcon aria-hidden="true" />
                                        </Button>
                                    )}
                                </div>

                                <div className="ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1">
                                    {checkedLines.length === 0 &&
                                        visiblePendingCount > 0 && (
                                            <Button
                                                id={`${idPrefix}-batch-available`}
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                className={
                                                    detailWorkspaceStyles.subtleButton
                                                }
                                                disabled={disabled}
                                                title="一键将当前列表中全部待回复商品设为可供应"
                                                onClick={markPendingAvailable}
                                            >
                                                <CheckCheckIcon aria-hidden="true" />
                                                待回复设为可供（
                                                <span className="num">
                                                    {visiblePendingCount}
                                                </span>
                                                ）
                                            </Button>
                                        )}
                                    {checkedLines.length === 0 && (
                                        <InquiryFeedbackCommonTerms
                                            lines={lines}
                                            disabled={disabled}
                                            onChange={(patch) =>
                                                onChange?.(
                                                    applyFeedbackTerms(
                                                        lines,
                                                        demand,
                                                        patch,
                                                    ),
                                                )
                                            }
                                        />
                                    )}
                                    <InquiryFeedbackPasteDialog
                                        demand={demand}
                                        lines={lines}
                                        disabled={disabled}
                                        defaultTerms={defaultTerms}
                                        onChange={(nextLines) =>
                                            onChange?.(nextLines)
                                        }
                                    />
                                    {toolbarActions}
                                    {quoteWorkbookActions}
                                    <Popover>
                                        <PopoverTrigger
                                            render={
                                                <Button
                                                    id={`${idPrefix}-columns`}
                                                    type="button"
                                                    variant="ghost"
                                                    size="sm"
                                                />
                                            }
                                        >
                                            <Settings2Icon aria-hidden="true" />
                                            列与密度
                                        </PopoverTrigger>
                                        <PopoverContent
                                            align="end"
                                            className="w-52 space-y-3"
                                        >
                                            <div className="space-y-1.5">
                                                <p className="text-xs font-medium text-muted-foreground">
                                                    显示列
                                                </p>
                                                <Label
                                                    htmlFor={`${idPrefix}-column-tax`}
                                                    className="flex cursor-pointer items-center gap-2 text-body-compact font-normal"
                                                >
                                                    <NativeCheckbox
                                                        id={`${idPrefix}-column-tax`}
                                                        checked={showTax}
                                                        onCheckedChange={
                                                            setShowTax
                                                        }
                                                    />
                                                    显示税率列
                                                </Label>
                                            </div>
                                            <div className="space-y-1.5 border-t border-border/60 pt-2.5">
                                                <p className="text-xs font-medium text-muted-foreground">
                                                    表格密度
                                                </p>
                                                <div
                                                    role="group"
                                                    aria-label="表格密度"
                                                    className="grid grid-cols-2 gap-1 rounded-md bg-muted/60 p-0.5"
                                                >
                                                    {(
                                                        [
                                                            {
                                                                id: "compact",
                                                                label: "紧凑",
                                                            },
                                                            {
                                                                id: "comfortable",
                                                                label: "舒适",
                                                            },
                                                        ] as const
                                                    ).map((option) => (
                                                        <button
                                                            key={option.id}
                                                            id={`${idPrefix}-density-${option.id}`}
                                                            type="button"
                                                            aria-pressed={
                                                                density ===
                                                                option.id
                                                            }
                                                            className={cn(
                                                                "h-7 cursor-pointer rounded-sm text-xs transition-colors",
                                                                density ===
                                                                    option.id
                                                                    ? "bg-card font-medium text-foreground shadow-2xs"
                                                                    : "text-muted-foreground hover:text-foreground",
                                                            )}
                                                            onClick={() =>
                                                                setDensity(
                                                                    option.id,
                                                                )
                                                            }
                                                        >
                                                            {option.label}
                                                        </button>
                                                    ))}
                                                </div>
                                            </div>
                                        </PopoverContent>
                                    </Popover>
                                </div>
                            </div>

                            {checkedLines.length > 0 && (
                                <div
                                    data-slot="inquiry-feedback-batch-bar"
                                    className="flex min-h-10 min-w-0 flex-wrap items-center gap-x-2 gap-y-1.5 rounded-md border border-info-border/70 bg-info-soft/50 px-2.5 py-1.5"
                                >
                                    <span className="shrink-0 text-xs font-medium text-info-soft-foreground">
                                        已选{" "}
                                        <span className="num">
                                            {checkedLines.length}
                                        </span>{" "}
                                        项
                                    </span>
                                    {!allFilteredChecked && rows.length > 0 ? (
                                        <Button
                                            id={`${idPrefix}-batch-select-visible`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            disabled={disabled}
                                            onClick={checkAllFilteredRows}
                                        >
                                            全选当前结果（
                                            <span className="num">
                                                {rows.length}
                                            </span>
                                            ）
                                        </Button>
                                    ) : null}
                                    <Button
                                        id={`${idPrefix}-batch-clear`}
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        onClick={() => setCheckedIds(new Set())}
                                    >
                                        清空
                                    </Button>

                                    <div className="ml-auto flex flex-wrap items-center gap-1">
                                        {visiblePendingCount > 0 && (
                                            <Button
                                                id={`${idPrefix}-batch-available`}
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={disabled}
                                                onClick={markPendingAvailable}
                                            >
                                                <CheckCheckIcon aria-hidden="true" />
                                                待回复设为可供（
                                                <span className="num">
                                                    {visiblePendingCount}
                                                </span>
                                                ）
                                            </Button>
                                        )}

                                        <Popover
                                            open={batchUnavailableOpen}
                                            onOpenChange={
                                                setBatchUnavailableOpen
                                            }
                                        >
                                            <PopoverTrigger
                                                render={
                                                    <Button
                                                        id={`${idPrefix}-batch-unavailable-trigger`}
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        disabled={disabled}
                                                    />
                                                }
                                            >
                                                <BanIcon aria-hidden="true" />
                                                批量设为不供应
                                            </PopoverTrigger>
                                            <PopoverContent
                                                align="end"
                                                className="w-80 space-y-3 p-3.5"
                                            >
                                                <PopoverHeader>
                                                    <PopoverTitle className="text-body-compact font-semibold">
                                                        批量设为不供应（
                                                        {
                                                            checkedLines.length
                                                        }{" "}
                                                        项）
                                                    </PopoverTitle>
                                                    <PopoverDescription>
                                                        统一填写不可供原因（销售可见），同时清空已选行的供给单价。
                                                    </PopoverDescription>
                                                </PopoverHeader>
                                                <div className="flex flex-wrap gap-1.5">
                                                    {UNAVAILABLE_QUICK_PHRASES.map(
                                                        (phrase) => (
                                                            <Button
                                                                key={phrase}
                                                                type="button"
                                                                size="xs"
                                                                variant="outline"
                                                                onClick={() =>
                                                                    setBatchUnavailableReason(
                                                                        phrase,
                                                                    )
                                                                }
                                                            >
                                                                {phrase}
                                                            </Button>
                                                        ),
                                                    )}
                                                </div>
                                                <Textarea
                                                    id={`${idPrefix}-batch-unavailable-reason`}
                                                    rows={2}
                                                    placeholder="请输入不可供原因，如：停产、暂无货源"
                                                    value={
                                                        batchUnavailableReason
                                                    }
                                                    onChange={(event) =>
                                                        setBatchUnavailableReason(
                                                            event.target.value,
                                                        )
                                                    }
                                                />
                                                <div className="flex justify-end gap-2">
                                                    <Button
                                                        type="button"
                                                        size="xs"
                                                        variant="outline"
                                                        onClick={() =>
                                                            setBatchUnavailableOpen(
                                                                false,
                                                            )
                                                        }
                                                    >
                                                        取消
                                                    </Button>
                                                    <Button
                                                        id={`${idPrefix}-batch-unavailable-confirm`}
                                                        type="button"
                                                        size="xs"
                                                        disabled={
                                                            disabled ||
                                                            !batchUnavailableReason.trim()
                                                        }
                                                        onClick={
                                                            applyBatchUnavailable
                                                        }
                                                    >
                                                        确认设为不供应
                                                    </Button>
                                                </div>
                                            </PopoverContent>
                                        </Popover>

                                        <InquiryFeedbackCommonTerms
                                            lines={checkedLines}
                                            selection
                                            disabled={disabled}
                                            onChange={(patch) => {
                                                const updated = new Map(
                                                    applyFeedbackTerms(
                                                        checkedLines,
                                                        demand,
                                                        patch,
                                                    ).map((line) => [
                                                        line.line_id,
                                                        line,
                                                    ]),
                                                )
                                                onChange?.(
                                                    lines.map(
                                                        (line) =>
                                                            updated.get(
                                                                line.line_id,
                                                            ) ?? line,
                                                    ),
                                                )
                                            }}
                                        />

                                        {batchPricingAction}

                                        <Button
                                            id={`${idPrefix}-batch-clear-price`}
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            disabled={disabled}
                                            onClick={clearCheckedPrices}
                                        >
                                            <EraserIcon aria-hidden="true" />
                                            批量清空单价
                                        </Button>
                                    </div>
                                </div>
                            )}
                        </div>
                    )}

                    <div className="min-w-0">
                        <DetailInlineTable
                            frame="none"
                            className={cn(
                                "min-w-0",
                                !workbench && "border-y border-border/70",
                            )}
                        >
                            <Table
                                data-density={
                                    compact ? "compact" : "comfortable"
                                }
                                className={
                                    compact
                                        ? cn(
                                              "min-w-[35rem] table-fixed [--table-cell-inline:0.5rem]",
                                              editable &&
                                                  taxVisible &&
                                                  "min-w-[42rem]",
                                          )
                                        : readOnly
                                          ? "min-w-[880px] table-fixed [--table-cell-inline:0.75rem]"
                                          : "min-w-[980px] table-fixed [--table-cell-inline:0.75rem]"
                                }
                            >
                                <colgroup>
                                    {editable && <col className="w-9" />}
                                    <col />
                                    <col
                                        className={
                                            compact
                                                ? "w-[20%]"
                                                : readOnly
                                                  ? "w-28"
                                                  : "w-44"
                                        }
                                    />
                                    <col
                                        className={
                                            compact
                                                ? "w-[13%]"
                                                : readOnly
                                                  ? "w-32"
                                                  : "w-36"
                                        }
                                    />
                                    <col
                                        className={
                                            compact
                                                ? "w-[18%]"
                                                : readOnly
                                                  ? "w-36"
                                                  : "w-56"
                                        }
                                    />
                                    {taxVisible && (
                                        <col
                                            className={
                                                compact ? "w-[10%]" : "w-24"
                                            }
                                        />
                                    )}
                                    {editable && <col className="w-[13%]" />}
                                    <col
                                        className={
                                            editable
                                                ? "w-[14%]"
                                                : compact
                                                  ? "w-[16%]"
                                                  : "w-36"
                                        }
                                    />
                                </colgroup>
                                <TableHeader
                                    className={cn(
                                        "sticky top-0 z-10",
                                        compact &&
                                            "bg-transparent [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0",
                                    )}
                                >
                                    <TableRow>
                                        {editable && (
                                            <TableHead data-align="center">
                                                <NativeCheckbox
                                                    id={`${idPrefix}-select-visible`}
                                                    aria-label="勾选当前页商品用于批量操作"
                                                    checked={allPageChecked}
                                                    indeterminate={
                                                        pageCheckedCount > 0 &&
                                                        !allPageChecked
                                                    }
                                                    disabled={
                                                        disabled ||
                                                        visibleRows.length === 0
                                                    }
                                                    onCheckedChange={
                                                        checkPageRows
                                                    }
                                                />
                                            </TableHead>
                                        )}
                                        <TableHead>
                                            {editable
                                                ? "商品与规格"
                                                : "商品与交付"}
                                        </TableHead>
                                        <TableHead
                                            className={cn(
                                                !compact &&
                                                    "border-l border-border/50",
                                            )}
                                        >
                                            供给结论
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="text-right"
                                        >
                                            可供 / 需求
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="text-right"
                                        >
                                            含税供给单价
                                        </TableHead>
                                        {taxVisible && (
                                            <TableHead
                                                data-align="end"
                                                className="text-right"
                                            >
                                                税率
                                            </TableHead>
                                        )}
                                        {editable && (
                                            <TableHead>要求交付</TableHead>
                                        )}
                                        <TableHead
                                            data-align="end"
                                            className="text-right"
                                        >
                                            含税小计
                                        </TableHead>
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {rows.length === 0 && (
                                        <TableRow>
                                            <TableCell
                                                colSpan={columnCount}
                                                className="py-12 text-center text-muted-foreground"
                                            >
                                                {allRows.length === 0 ? (
                                                    "暂无商品需求"
                                                ) : (
                                                    <div className="space-y-2">
                                                        <p>
                                                            当前筛选下没有匹配的商品
                                                        </p>
                                                        <Button
                                                            id="procurement-feedback-reset-filter"
                                                            type="button"
                                                            size="xs"
                                                            variant="ghost"
                                                            className={
                                                                detailWorkspaceStyles.inlineLinkButton
                                                            }
                                                            onClick={() => {
                                                                setFilter("all")
                                                                setSearchText(
                                                                    "",
                                                                )
                                                            }}
                                                        >
                                                            查看全部{" "}
                                                            {allRows.length} 项
                                                        </Button>
                                                    </div>
                                                )}
                                            </TableCell>
                                        </TableRow>
                                    )}
                                    {visibleRows.map(
                                        ({ value, line, issues, subtotal }) => (
                                            <InquiryFeedbackRow
                                                key={line.line_id}
                                                rowPrefix={rowPrefix}
                                                readOnly={readOnly}
                                                compact={compact}
                                                taxVisible={taxVisible}
                                                columnCount={columnCount}
                                                feedbackRound={feedbackRound}
                                                disabled={disabled}
                                                checked={checkedIds.has(
                                                    line.line_id,
                                                )}
                                                highlighted={
                                                    highlightedLine ===
                                                    line.line_id
                                                }
                                                validationRequest={
                                                    validationRequest
                                                }
                                                value={value}
                                                line={line}
                                                issues={issues}
                                                subtotal={subtotal}
                                                unit={
                                                    sku.units.get(
                                                        line.unit_code,
                                                    ) ??
                                                    (sku.isPending
                                                        ? "加载中"
                                                        : "")
                                                }
                                                assetId={sku.images.get(
                                                    line.sku_id,
                                                )}
                                                skuPending={sku.isPending}
                                                skuFailed={Boolean(sku.error)}
                                                lineQuotes={
                                                    quotesByLine.get(
                                                        line.line_id,
                                                    ) ?? EMPTY_QUOTES
                                                }
                                                quotesPending={
                                                    quoteQuery.isPending ||
                                                    offerings.isPending
                                                }
                                                quotesFailed={
                                                    quoteQuery.isError ||
                                                    offerings.isError
                                                }
                                                touched={
                                                    touchedFields[
                                                        line.line_id
                                                    ] ?? EMPTY_TOUCHED
                                                }
                                                defaultTerms={defaultTerms}
                                                onLineChange={handleLineChange}
                                                onMarkTouched={markTouched}
                                                onClearLineTouched={
                                                    clearLineTouched
                                                }
                                                onToggleCheck={
                                                    handleToggleCheck
                                                }
                                                onFocusIssue={focusIssue}
                                                onOpenInternalQuote={
                                                    onInternalQuote
                                                }
                                                onVerticalNavigate={
                                                    handleVerticalNavigate
                                                }
                                            />
                                        ),
                                    )}
                                </TableBody>
                                {allRows.length > 0 && (
                                    <TableFooter
                                        className={cn(
                                            "font-normal",
                                            compact
                                                ? "border-0 bg-transparent [&_td]:bg-surface-sunken [&_td:first-child]:rounded-l-md [&_td:last-child]:rounded-r-md [&_tr]:border-b-0"
                                                : "border-t border-border/75 bg-surface-sunken/50",
                                        )}
                                    >
                                        <TableRow className="hover:bg-transparent">
                                            <TableCell
                                                colSpan={columnCount - 2}
                                                className="py-2.5 text-muted-foreground"
                                            >
                                                <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
                                                    <span className="font-medium text-foreground">
                                                        {compact
                                                            ? "整单合计 · 共 "
                                                            : "共 "}
                                                        <span className="num">
                                                            {summary.totalCount}
                                                        </span>{" "}
                                                        项商品
                                                    </span>
                                                    {rows.length <
                                                        allRows.length && (
                                                        <span className="num text-muted-foreground">
                                                            （当前显示{" "}
                                                            {rows.length}{" "}
                                                            项，合计按整单）
                                                        </span>
                                                    )}
                                                    <span>
                                                        可供应{" "}
                                                        <span className="num text-foreground">
                                                            {
                                                                summary.availableCount
                                                            }
                                                        </span>
                                                    </span>
                                                    {summary.partialCount >
                                                        0 && (
                                                        <span>
                                                            部分可供应{" "}
                                                            <span className="num text-warning-soft-foreground">
                                                                {
                                                                    summary.partialCount
                                                                }
                                                            </span>
                                                        </span>
                                                    )}
                                                    {summary.unavailableCount >
                                                        0 && (
                                                        <span>
                                                            不供应{" "}
                                                            <span className="num">
                                                                {
                                                                    summary.unavailableCount
                                                                }
                                                            </span>
                                                        </span>
                                                    )}
                                                    {summary.pendingCount >
                                                        0 && (
                                                        <span>
                                                            待确认{" "}
                                                            <span className="num text-warning-soft-foreground">
                                                                {
                                                                    summary.pendingCount
                                                                }
                                                            </span>
                                                        </span>
                                                    )}
                                                    {readOnly &&
                                                        feeCount > 0 && (
                                                            <span className="border-l border-border/75 pl-3">
                                                                额外成本{" "}
                                                                <span className="num">
                                                                    {feeCount}
                                                                </span>{" "}
                                                                项
                                                                {feesTotal !==
                                                                null ? (
                                                                    <>
                                                                        {" · "}
                                                                        <MoneyValue
                                                                            value={
                                                                                feesTotal
                                                                            }
                                                                            display="exact"
                                                                            showHint={
                                                                                false
                                                                            }
                                                                        />
                                                                    </>
                                                                ) : null}
                                                            </span>
                                                        )}
                                                </div>
                                            </TableCell>
                                            <TableCell
                                                colSpan={2}
                                                data-align="end"
                                                className="py-2.5 text-right"
                                            >
                                                <div className="flex items-baseline justify-end gap-3 whitespace-nowrap">
                                                    <span className="text-xs text-muted-foreground">
                                                        商品供给合计
                                                    </span>
                                                    <span className="num font-semibold text-foreground">
                                                        {summary.goodsTotal !==
                                                        null ? (
                                                            <MoneyValue
                                                                value={
                                                                    summary.goodsTotal
                                                                }
                                                                display="exact"
                                                                showHint={false}
                                                            />
                                                        ) : (
                                                            <span className="font-normal text-muted-foreground/60">
                                                                —
                                                            </span>
                                                        )}
                                                    </span>
                                                </div>
                                            </TableCell>
                                        </TableRow>
                                    </TableFooter>
                                )}
                            </Table>
                        </DetailInlineTable>

                        {editable && allRows.length > 0 && (
                            <nav
                                aria-label="采购商品反馈分页"
                                className="flex flex-wrap items-center justify-between gap-2 pt-2 text-xs"
                            >
                                <div className="flex items-center gap-2 text-muted-foreground">
                                    <span>每页</span>
                                    <OptionCombobox
                                        id={`${idPrefix}-page-size`}
                                        size="sm"
                                        allowClear={false}
                                        aria-label="每页显示条数"
                                        inputClassName="w-24"
                                        value={pageSizeOption}
                                        options={[
                                            { value: "20", label: "20 条" },
                                            { value: "50", label: "50 条" },
                                            { value: "100", label: "100 条" },
                                            { value: "all", label: "全部" },
                                        ]}
                                        onValueChange={(next) => {
                                            if (!next) return
                                            setPageSizeOption(
                                                next as PageSizeOption,
                                            )
                                            setPage(0)
                                        }}
                                    />
                                </div>

                                <div className="flex items-center gap-2">
                                    <span
                                        className="num mr-1 text-muted-foreground"
                                        aria-live="polite"
                                    >
                                        共 {rows.length} 项 · 第{" "}
                                        {currentPage + 1} / {totalPages} 页
                                    </span>
                                    <Button
                                        id={`${idPrefix}-page-prev`}
                                        type="button"
                                        size="icon-xs"
                                        variant="outline"
                                        aria-label="上一页"
                                        disabled={currentPage === 0}
                                        onClick={() =>
                                            setPage((value) =>
                                                Math.max(0, value - 1),
                                            )
                                        }
                                    >
                                        <ChevronLeftIcon aria-hidden="true" />
                                    </Button>
                                    <Button
                                        id={`${idPrefix}-page-next`}
                                        type="button"
                                        size="icon-xs"
                                        variant="outline"
                                        aria-label="下一页"
                                        disabled={currentPage + 1 >= totalPages}
                                        onClick={() =>
                                            setPage((value) =>
                                                Math.min(
                                                    totalPages - 1,
                                                    value + 1,
                                                ),
                                            )
                                        }
                                    >
                                        <ChevronRightIcon aria-hidden="true" />
                                    </Button>
                                </div>
                            </nav>
                        )}

                        {extraCostsFooter}
                    </div>
                </section>
            </TableToolbarScope>
        </TooltipProvider>
    )
}
