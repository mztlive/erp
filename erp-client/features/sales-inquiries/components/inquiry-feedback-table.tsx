"use client"

import * as React from "react"
import {
    ArrowDownIcon,
    ArrowUpDownIcon,
    ArrowUpIcon,
    BanIcon,
    CheckCheckIcon,
    ChevronDownIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    EraserIcon,
    RotateCcwIcon,
    SearchIcon,
    Settings2Icon,
    SlidersHorizontalIcon,
    SparklesIcon,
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
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { Input } from "@/components/ui/input"
import {
    Popover,
    PopoverContent,
    PopoverTrigger,
} from "@/components/ui/popover"
import { Label } from "@/components/ui/label"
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
import { compactFixed, compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { useInquirySkuDetailsQuery } from "../hooks/queries"
import { useInternalQuotes } from "../hooks/use-internal-quotes"
import {
    applyAvailableQuantityChange,
    applyFeedbackTerms,
    changeFeedbackConclusion,
    classifyFeedbackLine,
    feedbackCommonTerms,
    feedbackFieldTarget,
    feedbackIssues,
    finalizeAvailableQuantityBlur,
    newFeedbackPrice,
    type FeedbackIssue,
    type FeedbackLineState,
} from "../lib/feedback-editing"
import {
    feedbackLineSubtotal,
    summarizeFeedback,
} from "../lib/feedback-summary"
import {
    findLowestComparableQuote,
    latestSupplierQuotes,
    type InternalQuote,
} from "../lib/internal-quotes"
import {
    type InquiryConclusion,
    type InquiryFeedbackLine,
    type InquiryLine,
    type InquiryPrice,
} from "../types"
import { InquiryFeedbackCommonTerms } from "./inquiry-feedback-common-terms"
import { InquiryFeedbackPasteDialog } from "./inquiry-feedback-paste-dialog"
import {
    InquiryFeedbackRow,
    type FeedbackNavColumn,
} from "./inquiry-feedback-row"
import { InquiryRatioPricing } from "./inquiry-ratio-pricing"

type EditableFeedbackTableProps = {
    readOnly?: false
    inquiryId: string
    taskId: string
    feedbackRound: number
    onChange: (lines: InquiryFeedbackLine[]) => void
    validationRequest: number
    onInternalQuote?: (lineId: string) => void
    disabled: boolean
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
    quoteWorkbookActions?: never
    extraCostsFooter?: never
    onSelectedIdsChange?: never
    feesTotal?: string | null
    feeCount?: number
}

type LineFilter =
    | "all"
    | "unpriced"
    | "pending"
    | "error"
    | "below_quote"
    | "partial_or_unavailable"
    | "no_quote"
    | "complete"

type SortKey = "sku" | "quantity" | "price" | "subtotal"
type SortState = { key: SortKey; direction: "asc" | "desc" } | null

type PageSizeOption = "20" | "50" | "100" | "all"
type TableDensity = "compact" | "comfortable"

const PAGE_SIZE_MAP = {
    "20": 20,
    "50": 50,
    "100": 100,
} as const

const UNAVAILABLE_QUICK_PHRASES: readonly { slug: string; label: string }[] = [
    { slug: "discontinued", label: "停产" },
    { slug: "no-stock", label: "暂无货源" },
    { slug: "lead-time", label: "交期无法满足" },
    { slug: "moq", label: "起订量不满足" },
    { slug: "supplier-stop", label: "供应商停供" },
]

const EMPTY_ISSUES: readonly FeedbackIssue[] = []
const EMPTY_QUOTES: InternalQuote[] = []
const EMPTY_TOUCHED: readonly string[] = []
const MAX_UNDO_HISTORY = 10

const rowComputationCache = new WeakMap<
    InquiryFeedbackLine,
    WeakMap<
        InquiryLine,
        {
            issues: readonly FeedbackIssue[]
            lineState: FeedbackLineState
            subtotal: string | null
        }
    >
>()

function computeRowMeta(
    value: InquiryFeedbackLine,
    line: InquiryLine,
    readOnly: boolean,
): {
    issues: readonly FeedbackIssue[]
    lineState: FeedbackLineState
    subtotal: string | null
} {
    if (readOnly) {
        return {
            issues: EMPTY_ISSUES,
            lineState: "complete",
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
    const issues = feedbackIssues(value, line)
    const computed = {
        issues,
        lineState: classifyFeedbackLine(value, line, issues),
        subtotal: feedbackLineSubtotal(value, line),
    }
    byLine.set(line, computed)
    return computed
}

function compareNullableDecimal(
    left: string | null | undefined,
    right: string | null | undefined,
    direction: "asc" | "desc",
    maxScale: number,
): number {
    const a = left?.trim() ?? ""
    const b = right?.trim() ?? ""
    if (!a && !b) return 0
    if (!a) return 1
    if (!b) return -1
    try {
        const cmp = compareDecimal(a, b, maxScale)
        return direction === "asc" ? cmp : -cmp
    } catch {
        return 0
    }
}

function SortableColumnHeader({
    id,
    label,
    sortKey,
    sortState,
    align = "start",
    onToggle,
}: {
    id: string
    label: string
    sortKey: SortKey
    sortState: SortState
    align?: "start" | "end"
    onToggle: (key: SortKey) => void
}) {
    const active = sortState?.key === sortKey
    const direction = active ? sortState.direction : null
    return (
        <button
            id={id}
            type="button"
            className={cn(
                "inline-flex cursor-pointer items-center gap-1 rounded-sm px-1 py-0.5 text-inherit transition-colors hover:bg-muted/70 hover:text-foreground focus-visible:outline-2 focus-visible:outline-primary",
                align === "end" && "ml-auto justify-end",
                active && "font-semibold text-foreground",
            )}
            onClick={() => onToggle(sortKey)}
        >
            <span>{label}</span>
            {direction === "asc" ? (
                <ArrowUpIcon
                    aria-hidden="true"
                    className="size-3 shrink-0 text-primary"
                />
            ) : direction === "desc" ? (
                <ArrowDownIcon
                    aria-hidden="true"
                    className="size-3 shrink-0 text-primary"
                />
            ) : (
                <ArrowUpDownIcon
                    aria-hidden="true"
                    className="size-3 shrink-0 text-muted-foreground/55"
                />
            )}
        </button>
    )
}

export function InquiryFeedbackTable({
    lines,
    demand,
    onChange,
    validationRequest = 0,
    onInternalQuote,
    disabled = false,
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
    const hasQuoteColumn = editable && Boolean(onInternalQuote)
    const quoteQuery = useInternalQuotes(inquiryId, taskId, hasQuoteColumn)
    const offerings = useSupplierOfferingsForSkusQuery(
        hasQuoteColumn ? demand.map((line) => line.sku_id) : [],
    )
    const activeOfferingIds = React.useMemo(() => {
        if (!offerings.data) return null
        return new Set(
            offerings.data
                .filter((item) => item.status === "ACTIVE")
                .map((item) => item.id),
        )
    }, [offerings.data])

    const quotesByLine = React.useMemo(() => {
        const grouped = new Map<string, InternalQuote[]>()
        for (const quote of latestSupplierQuotes(quoteQuery.data ?? [])) {
            if (
                !activeOfferingIds ||
                activeOfferingIds.has(quote.supplier_offering_id)
            )
                grouped.set(quote.line_id, [
                    ...(grouped.get(quote.line_id) ?? []),
                    quote,
                ])
        }
        return grouped
    }, [quoteQuery.data, activeOfferingIds])

    const lowestQuoteByLine = React.useMemo(() => {
        const map = new Map<
            string,
            { quote: InternalQuote; refPrice: string }
        >()
        if (!hasQuoteColumn) return map
        for (const line of demand) {
            const lineQuotes = quotesByLine.get(line.line_id)
            if (!lineQuotes?.length) continue
            const lowest = findLowestComparableQuote(
                lineQuotes,
                line,
                feedbackRound,
                { activeOfferingIds },
            )
            if (lowest) map.set(line.line_id, lowest)
        }
        return map
    }, [hasQuoteColumn, demand, quotesByLine, feedbackRound, activeOfferingIds])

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
    const [sortState, setSortState] = React.useState<SortState>(null)
    const [page, setPage] = React.useState(0)
    const [pageSizeOption, setPageSizeOption] =
        React.useState<PageSizeOption>("50")
    const [checkedIds, setCheckedIds] = React.useState<ReadonlySet<string>>(
        () => new Set(),
    )
    const [showTax, setShowTax] = React.useState(() => !workbench)
    const [density, setDensity] = React.useState<TableDensity>(() =>
        workbench ? "compact" : "comfortable",
    )
    const [ratioPricingOpen, setRatioPricingOpen] = React.useState(false)
    const [batchUnavailableOpen, setBatchUnavailableOpen] =
        React.useState(false)
    const [batchUnavailableReason, setBatchUnavailableReason] =
        React.useState("")
    const [undoStack, setUndoStack] = React.useState<
        readonly { label: string; lines: InquiryFeedbackLine[] }[]
    >([])
    const [highlightedLine, setHighlightedLine] = React.useState<string>()
    const [location, setLocation] = React.useState<{
        lineId: string
        target?: string
    }>()
    const highlightTimer = React.useRef<ReturnType<typeof setTimeout>>(null)
    const lastCheckedIdRef = React.useRef<string | null>(null)
    const stashedPricesRef = React.useRef<Map<string, InquiryPrice[]>>(
        new Map(),
    )
    const pendingFocusRef = React.useRef<{
        lineId: string
        column: FeedbackNavColumn
    } | null>(null)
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
                    lineState: meta.lineState,
                    subtotal: meta.subtotal,
                },
            ]
        })
    }, [lines, demand, readOnly])

    const filterCounts = React.useMemo(() => {
        let unpriced = 0
        let pending = 0
        let error = 0
        let belowQuote = 0
        let partialOrUnavailable = 0
        let noQuote = 0
        let complete = 0
        for (const row of allRows) {
            if (row.lineState === "unpriced") unpriced += 1
            else if (row.lineState === "pending") pending += 1
            else if (row.lineState === "error") error += 1
            else complete += 1

            if (
                row.value.conclusion === "partially_available" ||
                row.value.conclusion === "unavailable"
            ) {
                partialOrUnavailable += 1
            }
            if ((quotesByLine.get(row.line.line_id)?.length ?? 0) === 0) {
                noQuote += 1
            }
            const lowest = lowestQuoteByLine.get(row.line.line_id)
            const grossPrice = row.value.prices[0]?.unit_price_gross?.trim()
            if (
                lowest &&
                row.value.conclusion !== "unavailable" &&
                grossPrice
            ) {
                try {
                    if (compareDecimal(grossPrice, lowest.refPrice, 4) < 0) {
                        belowQuote += 1
                    }
                } catch {
                    // 忽略录入中非标准数值
                }
            }
        }
        return {
            all: allRows.length,
            unpriced,
            pending,
            error,
            below_quote: belowQuote,
            partial_or_unavailable: partialOrUnavailable,
            no_quote: noQuote,
            complete,
        }
    }, [allRows, quotesByLine, lowestQuoteByLine])

    const normalizedSearch = searchText.trim().toLowerCase()
    const filteredRows = React.useMemo(() => {
        if (readOnly) return allRows
        return allRows.filter((row) => {
            if (filter === "unpriced" && row.lineState !== "unpriced")
                return false
            if (filter === "pending" && row.lineState !== "pending")
                return false
            if (filter === "error" && row.lineState !== "error") return false
            if (filter === "complete" && row.lineState !== "complete")
                return false
            if (
                filter === "partial_or_unavailable" &&
                row.value.conclusion !== "partially_available" &&
                row.value.conclusion !== "unavailable"
            )
                return false
            if (
                filter === "no_quote" &&
                (quotesByLine.get(row.line.line_id)?.length ?? 0) > 0
            )
                return false
            if (filter === "below_quote") {
                const lowest = lowestQuoteByLine.get(row.line.line_id)
                const grossPrice =
                    row.value.prices[0]?.unit_price_gross?.trim() ?? ""
                if (
                    !lowest ||
                    row.value.conclusion === "unavailable" ||
                    !grossPrice
                )
                    return false
                try {
                    if (compareDecimal(grossPrice, lowest.refPrice, 4) >= 0)
                        return false
                } catch {
                    return false
                }
            }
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
    }, [
        allRows,
        filter,
        normalizedSearch,
        quotesByLine,
        lowestQuoteByLine,
        readOnly,
    ])

    const rows = React.useMemo(() => {
        if (readOnly || !sortState) return filteredRows
        const { key, direction } = sortState
        return [...filteredRows].sort((left, right) => {
            if (key === "sku") {
                const cmp = left.line.sku_code.localeCompare(
                    right.line.sku_code,
                    "zh-CN",
                )
                return direction === "asc" ? cmp : -cmp
            }
            if (key === "quantity") {
                return compareNullableDecimal(
                    left.line.quantity,
                    right.line.quantity,
                    direction,
                    6,
                )
            }
            if (key === "price") {
                return compareNullableDecimal(
                    left.value.conclusion === "unavailable"
                        ? null
                        : left.value.prices[0]?.unit_price_gross,
                    right.value.conclusion === "unavailable"
                        ? null
                        : right.value.prices[0]?.unit_price_gross,
                    direction,
                    4,
                )
            }
            return compareNullableDecimal(
                left.subtotal,
                right.subtotal,
                direction,
                2,
            )
        })
    }, [filteredRows, readOnly, sortState])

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
    const currentPageRef = React.useRef(currentPage)
    currentPageRef.current = currentPage
    const totalPagesRef = React.useRef(totalPages)
    totalPagesRef.current = totalPages
    const effectivePageSizeRef = React.useRef(effectivePageSize)
    effectivePageSizeRef.current = effectivePageSize

    const applyBulkMutation = React.useCallback(
        (label: string, nextLines: InquiryFeedbackLine[]) => {
            if (readOnly || disabledRef.current) return
            const snapshot = linesRef.current
            setUndoStack((previous) =>
                [{ label, lines: snapshot }, ...previous].slice(
                    0,
                    MAX_UNDO_HISTORY,
                ),
            )
            onChangeRef.current?.(nextLines)
        },
        [readOnly],
    )

    const handleUndo = React.useCallback(() => {
        if (readOnly || disabledRef.current || undoStack.length === 0) return
        const [latest, ...rest] = undoStack
        setUndoStack(rest)
        onChangeRef.current?.(latest.lines)
        toast.add({
            title: `已撤销「${latest.label}」`,
            type: "info",
        })
    }, [readOnly, undoStack])

    const handleLineChange = React.useCallback(
        (value: InquiryFeedbackLine) => {
            if (readOnly || disabledRef.current) return
            const prev = linesRef.current.find(
                (item) => item.line_id === value.line_id,
            )
            if (
                value.conclusion === "unavailable" &&
                prev &&
                prev.prices.length > 0
            ) {
                stashedPricesRef.current.set(value.line_id, prev.prices)
            }
            onChangeRef.current?.(
                linesRef.current.map((item) =>
                    item.line_id === value.line_id ? value : item,
                ),
            )
        },
        [readOnly],
    )

    const handleConclusionChange = React.useCallback(
        (
            line: InquiryLine,
            value: InquiryFeedbackLine,
            conclusion: InquiryConclusion,
        ) => {
            if (conclusion === "unavailable" && value.prices.length > 0) {
                stashedPricesRef.current.set(line.line_id, value.prices)
            }
            const restorePrices =
                value.prices.length === 0
                    ? stashedPricesRef.current.get(line.line_id)
                    : undefined
            const next = changeFeedbackConclusion(
                value,
                line,
                conclusion,
                defaultTerms,
                restorePrices,
            )
            handleLineChange(next)
            const prefix = `${rowPrefix}-line-${toAutomationIdSegment(line.line_id)}`
            if (conclusion === "partially_available") {
                requestAnimationFrame(() =>
                    document
                        .getElementById(`${prefix}-available-quantity`)
                        ?.focus(),
                )
            } else if (conclusion === "unavailable") {
                requestAnimationFrame(() =>
                    document.getElementById(`${prefix}-public-note`)?.focus(),
                )
            }
        },
        [defaultTerms, handleLineChange, rowPrefix],
    )

    const handleQuantityChange = React.useCallback(
        (line: InquiryLine, value: InquiryFeedbackLine, rawInput: string) => {
            const { next, shouldStashPrices } = applyAvailableQuantityChange(
                value,
                line,
                rawInput,
                {
                    terms: defaultTerms,
                    restorePrices: stashedPricesRef.current.get(line.line_id),
                },
            )
            if (shouldStashPrices && value.prices.length > 0) {
                stashedPricesRef.current.set(line.line_id, value.prices)
            }
            handleLineChange(next)
        },
        [defaultTerms, handleLineChange],
    )

    const handleQuantityBlur = React.useCallback(
        (line: InquiryLine, value: InquiryFeedbackLine) => {
            const finalized = finalizeAvailableQuantityBlur(value, line)
            if (!finalized) return
            if (finalized.shouldStashPrices && value.prices.length > 0) {
                stashedPricesRef.current.set(line.line_id, value.prices)
            }
            handleLineChange(finalized.next)
        },
        [handleLineChange],
    )

    const handleQuickAdoptQuote = React.useCallback(
        (
            line: InquiryLine,
            value: InquiryFeedbackLine,
            quote: InternalQuote,
            refPrice: string,
        ) => {
            if (readOnly || disabledRef.current) return
            const base = value.prices[0] ?? newFeedbackPrice(defaultTerms)
            const nextConclusion =
                value.conclusion === "pending"
                    ? ("available" as const)
                    : value.conclusion
            handleLineChange({
                ...value,
                conclusion: nextConclusion,
                available_quantity:
                    nextConclusion === "available"
                        ? line.quantity
                        : value.available_quantity,
                prices: [
                    {
                        ...base,
                        unit_price_gross: refPrice,
                        tax_rate: quote.terms.input_tax_rate,
                    },
                ],
            })
        },
        [defaultTerms, handleLineChange, readOnly],
    )

    const handleColumnPaste = React.useCallback(
        (
            startLineId: string,
            column: "available-quantity" | "gross-price",
            rawText: string,
        ) => {
            if (readOnly || disabledRef.current) return
            const rawCells = rawText
                .replace(/\r\n/g, "\n")
                .replace(/\r/g, "\n")
                .split("\n")
            while (
                rawCells.length > 0 &&
                rawCells[rawCells.length - 1].trim() === ""
            ) {
                rawCells.pop()
            }
            if (rawCells.length === 0) return

            const currentRows = rowsRef.current
            const startIdx = currentRows.findIndex(
                (item) => item.line.line_id === startLineId,
            )
            if (startIdx < 0) return

            const updates = new Map<string, InquiryFeedbackLine>()
            let applied = 0
            let skipped = 0

            rawCells.forEach((rawCell, offset) => {
                const target = currentRows[startIdx + offset]
                if (!target) {
                    skipped += 1
                    return
                }
                const cleaned = rawCell.trim().replace(/[¥￥,\s]/g, "")
                if (!cleaned) {
                    skipped += 1
                    return
                }
                const { value, line } = target
                if (column === "gross-price") {
                    if (value.conclusion === "unavailable") {
                        skipped += 1
                        return
                    }
                    try {
                        parseDecimal(cleaned, { maxScale: 4 })
                        if (compareDecimal(cleaned, "0", 4) < 0) {
                            skipped += 1
                            return
                        }
                    } catch {
                        skipped += 1
                        return
                    }
                    const nextConclusion =
                        value.conclusion === "pending"
                            ? ("available" as const)
                            : value.conclusion
                    const basePrice =
                        value.prices[0] ?? newFeedbackPrice(defaultTerms)
                    updates.set(line.line_id, {
                        ...value,
                        conclusion: nextConclusion,
                        available_quantity:
                            nextConclusion === "available"
                                ? line.quantity
                                : value.available_quantity,
                        prices: [
                            {
                                ...basePrice,
                                unit_price_gross: compactFixed(cleaned),
                            },
                        ],
                    })
                    applied += 1
                } else {
                    try {
                        parseDecimal(cleaned, {
                            maxScale: line.quantity_scale,
                        })
                    } catch {
                        skipped += 1
                        return
                    }
                    const { next, shouldStashPrices } =
                        applyAvailableQuantityChange(value, line, cleaned, {
                            terms: defaultTerms,
                            restorePrices: stashedPricesRef.current.get(
                                line.line_id,
                            ),
                        })
                    if (shouldStashPrices && value.prices.length > 0) {
                        stashedPricesRef.current.set(line.line_id, value.prices)
                    }
                    updates.set(line.line_id, next)
                    applied += 1
                }
            })

            if (applied > 0) {
                const label =
                    column === "gross-price"
                        ? "列粘贴填充单价"
                        : "列粘贴填充数量"
                applyBulkMutation(
                    label,
                    linesRef.current.map(
                        (item) => updates.get(item.line_id) ?? item,
                    ),
                )
            }
            toast.add({
                title:
                    applied > 0
                        ? `已向下回填 ${applied} 行${column === "gross-price" ? "单价" : "可供数量"}`
                        : "粘贴内容未匹配到有效数值",
                description:
                    skipped > 0
                        ? `已跳过 ${skipped} 行空值、格式不符或不可供项。`
                        : undefined,
                type: applied > 0 ? "success" : "warning",
            })
        },
        [applyBulkMutation, defaultTerms, readOnly],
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
        if (!pendingFocusRef.current) return
        const { lineId, column } = pendingFocusRef.current
        const targetId = `${rowPrefix}-line-${toAutomationIdSegment(lineId)}-${column}`
        const element = document.getElementById(
            targetId,
        ) as HTMLInputElement | null
        if (element) {
            pendingFocusRef.current = null
            element.focus()
            element.scrollIntoView({ block: "nearest" })
        }
    }, [currentPage, visibleRows, rowPrefix])

    React.useLayoutEffect(() => {
        if (!location) return
        const { lineId, target } = location
        const prefix = `${rowPrefix}-line-${toAutomationIdSegment(lineId)}`
        const targetId =
            target === "conclusion"
                ? `${prefix}-conclusion`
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
        const firstError = allRows.find((row) => row.lineState === "error")
        const first = firstError ?? allRows.find((row) => row.issues.length)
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
            const pageNow = currentPageRef.current
            const totalNow = totalPagesRef.current
            const sizeNow = effectivePageSizeRef.current
            const allFiltered = rowsRef.current
            if (direction === 1 && pageNow + 1 < totalNow) {
                const nextRow = allFiltered[(pageNow + 1) * sizeNow]
                if (nextRow) {
                    pendingFocusRef.current = {
                        lineId: nextRow.line.line_id,
                        column,
                    }
                    setPage(pageNow + 1)
                }
            } else if (direction === -1 && pageNow > 0) {
                const prevRow = allFiltered[pageNow * sizeNow - 1]
                if (prevRow) {
                    pendingFocusRef.current = {
                        lineId: prevRow.line.line_id,
                        column,
                    }
                    setPage(pageNow - 1)
                }
            }
        },
        [rowPrefix],
    )

    const handleToggleSort = React.useCallback((key: SortKey) => {
        setSortState((previous) => {
            if (!previous || previous.key !== key) {
                return { key, direction: "asc" }
            }
            if (previous.direction === "asc") {
                return { key, direction: "desc" }
            }
            return null
        })
        setPage(0)
    }, [])

    const checkedRows = allRows.filter(({ value }) =>
        checkedIds.has(value.line_id),
    )
    const checkedLines = checkedRows.map(({ value }) => value)
    const batchRows = checkedLines.length > 0 ? checkedRows : rows
    const blankQuoteFillableRows = batchRows.filter(({ value, line }) => {
        if (value.conclusion === "unavailable") return false
        if (value.prices[0]?.unit_price_gross?.trim()) return false
        return lowestQuoteByLine.has(line.line_id)
    })
    const unpricedRows = rows.filter(
        ({ lineState }) => lineState === "unpriced" || lineState === "pending",
    )

    const fillLowestQuotes = (scopeRows: typeof rows, overwrite: boolean) => {
        if (readOnly || disabled) return
        const demandById = new Map(demand.map((item) => [item.line_id, item]))
        const targetIds = new Set(scopeRows.map(({ line }) => line.line_id))
        let filled = 0
        const nextLines = lines.map((value) => {
            if (!targetIds.has(value.line_id)) return value
            if (value.conclusion === "unavailable") return value
            const currentPrice = value.prices[0]?.unit_price_gross?.trim() ?? ""
            if (!overwrite && currentPrice) return value
            const lowest = lowestQuoteByLine.get(value.line_id)
            const demandLine = demandById.get(value.line_id)
            if (!lowest || !demandLine) return value
            filled += 1
            const nextConclusion =
                value.conclusion === "pending"
                    ? ("available" as const)
                    : value.conclusion
            const basePrice = value.prices[0] ?? newFeedbackPrice(defaultTerms)
            return {
                ...value,
                conclusion: nextConclusion,
                available_quantity:
                    nextConclusion === "available"
                        ? demandLine.quantity
                        : value.available_quantity,
                prices: [
                    {
                        ...basePrice,
                        unit_price_gross: lowest.refPrice,
                        tax_rate: lowest.quote.terms.input_tax_rate,
                    },
                ],
            }
        })
        if (filled > 0) {
            applyBulkMutation(
                overwrite ? "填充最低参考价" : "一键填充空白参考价",
                nextLines,
            )
            toast.add({
                title: `已填入 ${filled} 项最低参考价`,
                description: "同步带入参考税率，可继续微调或保存处理进度。",
                type: "success",
            })
        } else {
            toast.add({
                title: "当前范围内没有可填充的参考报价",
                type: "info",
            })
        }
    }

    const applyBatchConclusion = (conclusion: "available" | "pending") => {
        if (readOnly || disabled || checkedLines.length === 0) return
        const demandById = new Map(demand.map((item) => [item.line_id, item]))
        let changed = 0
        const nextLines = lines.map((value) => {
            if (!checkedIds.has(value.line_id)) return value
            const line = demandById.get(value.line_id)
            if (!line || value.conclusion === conclusion) return value
            changed += 1
            const restorePrices =
                value.prices.length === 0
                    ? stashedPricesRef.current.get(value.line_id)
                    : undefined
            return changeFeedbackConclusion(
                value,
                line,
                conclusion,
                defaultTerms,
                restorePrices,
            )
        })
        if (changed > 0) {
            applyBulkMutation(
                conclusion === "available"
                    ? "批量设为全量可供"
                    : "批量重置为待回复",
                nextLines,
            )
            toast.add({
                title:
                    conclusion === "available"
                        ? `已将 ${changed} 项商品设为全量可供`
                        : `已将 ${changed} 项商品重置为待回复`,
                type: "success",
            })
        }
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
            if (value.prices.length > 0) {
                stashedPricesRef.current.set(value.line_id, value.prices)
            }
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
        applyBulkMutation(
            `批量设为不供应（${checkedLines.length} 项）`,
            nextLines,
        )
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
            applyBulkMutation(`清空 ${cleared} 项单价`, nextLines)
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
    // 编辑态列：复选框 + 商品 + 要求交付 | 结论 + 可供/需求 + (供应商参考?) + 单价 + (税率?) + 小计
    // 只读态列：商品与交付 + 结论 + 可供/需求 + 单价 + 税率 + 小计
    const columnCount = editable
        ? 7 + (hasQuoteColumn ? 1 : 0) + (taxVisible ? 1 : 0)
        : 6
    const footerSummaryColSpan = editable && taxVisible ? 3 : 2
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
    const checkUnpricedRows = () => {
        setCheckedIds(new Set(unpricedRows.map(({ value }) => value.line_id)))
    }

    const allFilterTabs: readonly {
        id: LineFilter
        label: string
        count: number
        visible: boolean
        tone?: "error" | "warning"
    }[] = [
        {
            id: "all",
            label: "全部",
            count: filterCounts.all,
            visible: true,
        },
        {
            id: "unpriced",
            label: "待定价",
            count: filterCounts.unpriced,
            visible: filterCounts.unpriced > 0 || filter === "unpriced",
        },
        {
            id: "pending",
            label: "待回复",
            count: filterCounts.pending,
            visible: filterCounts.pending > 0 || filter === "pending",
            tone: "warning",
        },
        {
            id: "error",
            label: "异常",
            count: filterCounts.error,
            visible: filterCounts.error > 0 || filter === "error",
            tone: "error",
        },
        {
            id: "below_quote",
            label: "低于参考",
            count: filterCounts.below_quote,
            visible:
                hasQuoteColumn &&
                (filterCounts.below_quote > 0 || filter === "below_quote"),
            tone: "warning",
        },
        {
            id: "partial_or_unavailable",
            label: "部分·不供",
            count: filterCounts.partial_or_unavailable,
            visible:
                filterCounts.partial_or_unavailable > 0 ||
                filter === "partial_or_unavailable",
        },
        {
            id: "no_quote",
            label: "无参考价",
            count: filterCounts.no_quote,
            visible:
                hasQuoteColumn &&
                (filterCounts.no_quote > 0 || filter === "no_quote"),
        },
        {
            id: "complete",
            label: "已完成",
            count: filterCounts.complete,
            visible: allRows.length > 0,
        },
    ]
    const visibleFilterTabs = allFilterTabs.filter((tab) => tab.visible)

    const tableMinWidthClass = compact
        ? hasQuoteColumn
            ? taxVisible
                ? "min-w-[64rem] table-fixed [--table-cell-inline:0.5rem]"
                : "min-w-[58rem] table-fixed [--table-cell-inline:0.5rem]"
            : taxVisible
              ? "min-w-[52rem] table-fixed [--table-cell-inline:0.5rem]"
              : "min-w-[46rem] table-fixed [--table-cell-inline:0.5rem]"
        : readOnly
          ? "min-w-[880px] table-fixed [--table-cell-inline:0.75rem]"
          : hasQuoteColumn
            ? taxVisible
                ? "min-w-[1140px] table-fixed [--table-cell-inline:0.75rem]"
                : "min-w-[1040px] table-fixed [--table-cell-inline:0.75rem]"
            : taxVisible
              ? "min-w-[940px] table-fixed [--table-cell-inline:0.75rem]"
              : "min-w-[840px] table-fixed [--table-cell-inline:0.75rem]"

    return (
        <TooltipProvider delay={200}>
            <TableToolbarScope>
                <section
                    className="min-w-0 space-y-2"
                    aria-label="采购商品反馈"
                >
                    {hasQuoteColumn && quoteQuery.isError && (
                        <BusinessFailureState
                            id="procurement-feedback-quotes-retry"
                            title="供应商报价参考读取失败"
                            error={quoteQuery.error}
                            onRetry={() => void quoteQuery.refetch()}
                        />
                    )}
                    {hasQuoteColumn && offerings.isError && (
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
                        <div
                            data-slot={
                                checkedLines.length > 0
                                    ? "inquiry-feedback-batch-bar"
                                    : "inquiry-feedback-toolbar"
                            }
                            className={cn(
                                "flex min-h-11 min-w-0 flex-wrap items-center gap-x-2 gap-y-1.5 rounded-lg px-2 py-1 transition-colors",
                                checkedLines.length > 0
                                    ? "border border-info-border/70 bg-info-soft/50"
                                    : "px-0",
                            )}
                        >
                            {checkedLines.length === 0 ? (
                                <>
                                    <div
                                        role="group"
                                        aria-label="按反馈状态筛选"
                                        className={
                                            detailWorkspaceStyles.subTabs
                                        }
                                    >
                                        {visibleFilterTabs.map((tab) => {
                                            const active = filter === tab.id
                                            const showDot =
                                                tab.count > 0 &&
                                                (tab.tone === "error" ||
                                                    tab.tone === "warning")
                                            return (
                                                <button
                                                    key={tab.id}
                                                    id={`${idPrefix}-filter-${tab.id}`}
                                                    type="button"
                                                    aria-pressed={active}
                                                    data-active={
                                                        active
                                                            ? "true"
                                                            : undefined
                                                    }
                                                    className={
                                                        detailWorkspaceStyles.subTab
                                                    }
                                                    onClick={() => {
                                                        setFilter(tab.id)
                                                        setPage(0)
                                                    }}
                                                >
                                                    {showDot ? (
                                                        <span
                                                            aria-hidden="true"
                                                            className={cn(
                                                                "size-1.5 shrink-0 rounded-full",
                                                                tab.tone ===
                                                                    "error"
                                                                    ? "bg-destructive"
                                                                    : "bg-warning",
                                                            )}
                                                        />
                                                    ) : null}
                                                    <span>{tab.label}</span>
                                                    <span
                                                        className={cn(
                                                            "num text-xs",
                                                            active
                                                                ? tab.tone ===
                                                                  "error"
                                                                    ? "text-destructive"
                                                                    : tab.tone ===
                                                                        "warning"
                                                                      ? "text-warning-soft-foreground"
                                                                      : "text-primary"
                                                                : tab.tone ===
                                                                    "error"
                                                                  ? "text-destructive"
                                                                  : tab.tone ===
                                                                      "warning"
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
                                                setSearchText(
                                                    event.target.value,
                                                )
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
                                        {undoStack.length > 0 && (
                                            <Button
                                                id={`${idPrefix}-batch-undo`}
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                className={
                                                    detailWorkspaceStyles.quietButton
                                                }
                                                disabled={disabled}
                                                title={`撤销：${undoStack[0].label}`}
                                                onClick={handleUndo}
                                            >
                                                <RotateCcwIcon aria-hidden="true" />
                                                撤销
                                            </Button>
                                        )}
                                        {hasQuoteColumn &&
                                            blankQuoteFillableRows.length >
                                                0 && (
                                                <Button
                                                    id={`${idPrefix}-quick-fill-quotes`}
                                                    type="button"
                                                    variant="ghost"
                                                    size="sm"
                                                    className={
                                                        detailWorkspaceStyles.subtleButton
                                                    }
                                                    disabled={disabled}
                                                    title="一键将当前未填单价的商品填入最低可比供应商参考价"
                                                    onClick={() =>
                                                        fillLowestQuotes(
                                                            blankQuoteFillableRows,
                                                            false,
                                                        )
                                                    }
                                                >
                                                    <SparklesIcon aria-hidden="true" />
                                                    一键填参考价（
                                                    <span className="num">
                                                        {
                                                            blankQuoteFillableRows.length
                                                        }
                                                    </span>
                                                    ）
                                                </Button>
                                            )}
                                        {hasQuoteColumn && (
                                            <Button
                                                id="procurement-inquiry-ratio-open"
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                className={
                                                    detailWorkspaceStyles.subtleButton
                                                }
                                                disabled={disabled}
                                                title="按最低可比报价、指定供应商、当前单价或固定价批量定价"
                                                onClick={() =>
                                                    setRatioPricingOpen(true)
                                                }
                                            >
                                                <SlidersHorizontalIcon
                                                    aria-hidden="true"
                                                    data-icon="inline-start"
                                                />
                                                批量定价
                                            </Button>
                                        )}
                                        <InquiryFeedbackPasteDialog
                                            demand={demand}
                                            lines={lines}
                                            disabled={disabled}
                                            defaultTerms={defaultTerms}
                                            onChange={(nextLines) =>
                                                applyBulkMutation(
                                                    "Excel 粘贴回填",
                                                    nextLines,
                                                )
                                            }
                                        />
                                        <InquiryFeedbackCommonTerms
                                            lines={lines}
                                            disabled={disabled}
                                            onChange={(patch) =>
                                                applyBulkMutation(
                                                    "统一设置税率",
                                                    applyFeedbackTerms(
                                                        lines,
                                                        demand,
                                                        patch,
                                                    ),
                                                )
                                            }
                                        />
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
                                </>
                            ) : (
                                <>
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
                                            全选全部{" "}
                                            <span className="num">
                                                {rows.length}
                                            </span>{" "}
                                            项
                                        </Button>
                                    ) : null}
                                    {unpricedRows.length > 0 ? (
                                        <Button
                                            id={`${idPrefix}-batch-select-unpriced`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            disabled={disabled}
                                            onClick={checkUnpricedRows}
                                        >
                                            仅选未定价（
                                            <span className="num">
                                                {unpricedRows.length}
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
                                        <DropdownMenu>
                                            <DropdownMenuTrigger
                                                render={
                                                    <Button
                                                        id={`${idPrefix}-batch-conclusion-trigger`}
                                                        type="button"
                                                        variant="ghost"
                                                        size="sm"
                                                        disabled={disabled}
                                                        className="gap-1"
                                                    />
                                                }
                                            >
                                                <CheckCheckIcon aria-hidden="true" />
                                                <span>设结论</span>
                                                <ChevronDownIcon
                                                    aria-hidden="true"
                                                    className="size-3.5 text-muted-foreground"
                                                />
                                            </DropdownMenuTrigger>
                                            <DropdownMenuContent
                                                align="end"
                                                className="w-48 p-1"
                                            >
                                                <DropdownMenuItem
                                                    id={`${idPrefix}-batch-set-available`}
                                                    onClick={() =>
                                                        applyBatchConclusion(
                                                            "available",
                                                        )
                                                    }
                                                >
                                                    <CheckCheckIcon aria-hidden="true" />
                                                    设为全量可供
                                                </DropdownMenuItem>
                                                <DropdownMenuItem
                                                    id={`${idPrefix}-batch-unavailable-trigger`}
                                                    onClick={() =>
                                                        setBatchUnavailableOpen(
                                                            true,
                                                        )
                                                    }
                                                >
                                                    <BanIcon aria-hidden="true" />
                                                    设为不供应…
                                                </DropdownMenuItem>
                                                <DropdownMenuSeparator />
                                                <DropdownMenuItem
                                                    id={`${idPrefix}-batch-set-pending`}
                                                    onClick={() =>
                                                        applyBatchConclusion(
                                                            "pending",
                                                        )
                                                    }
                                                >
                                                    重置为待回复
                                                </DropdownMenuItem>
                                            </DropdownMenuContent>
                                        </DropdownMenu>

                                        {hasQuoteColumn && (
                                            <Button
                                                id={`${idPrefix}-batch-fill-quotes`}
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={disabled}
                                                title="将所选商品填入各自最低可比供应商参考价"
                                                onClick={() =>
                                                    fillLowestQuotes(
                                                        checkedRows,
                                                        true,
                                                    )
                                                }
                                            >
                                                <SparklesIcon aria-hidden="true" />
                                                填最低参考价
                                            </Button>
                                        )}

                                        {hasQuoteColumn && (
                                            <Button
                                                id="procurement-inquiry-ratio-batch-open"
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={disabled}
                                                onClick={() =>
                                                    setRatioPricingOpen(true)
                                                }
                                            >
                                                <SlidersHorizontalIcon
                                                    aria-hidden="true"
                                                    data-icon="inline-start"
                                                />
                                                批量定价
                                            </Button>
                                        )}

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
                                                applyBulkMutation(
                                                    "批量设置税率",
                                                    lines.map(
                                                        (line) =>
                                                            updated.get(
                                                                line.line_id,
                                                            ) ?? line,
                                                    ),
                                                )
                                            }}
                                        />

                                        <Button
                                            id={`${idPrefix}-batch-clear-price`}
                                            type="button"
                                            variant="ghost"
                                            size="sm"
                                            disabled={disabled}
                                            onClick={clearCheckedPrices}
                                        >
                                            <EraserIcon aria-hidden="true" />
                                            清空单价
                                        </Button>

                                        {undoStack.length > 0 && (
                                            <Button
                                                id={`${idPrefix}-batch-undo`}
                                                type="button"
                                                variant="ghost"
                                                size="sm"
                                                disabled={disabled}
                                                title={`撤销：${undoStack[0].label}`}
                                                onClick={handleUndo}
                                            >
                                                <RotateCcwIcon aria-hidden="true" />
                                                撤销
                                            </Button>
                                        )}
                                    </div>
                                </>
                            )}
                        </div>
                    )}

                    {hasQuoteColumn && (
                        <InquiryRatioPricing
                            hideTrigger
                            open={ratioPricingOpen}
                            onOpenChange={setRatioPricingOpen}
                            inquiryId={inquiryId}
                            taskId={taskId}
                            round={feedbackRound}
                            demand={demand}
                            lines={lines}
                            disabled={disabled}
                            selectedIds={checkedIds}
                            onApplyWithLabel={(nextLines, label) =>
                                applyBulkMutation(label, nextLines)
                            }
                        />
                    )}

                    {editable && (
                        <Dialog
                            open={batchUnavailableOpen}
                            onOpenChange={setBatchUnavailableOpen}
                        >
                            <DialogContent
                                id={`${idPrefix}-batch-unavailable-dialog`}
                                size="sm"
                                closeButtonId={`${idPrefix}-batch-unavailable-close`}
                            >
                                <DialogHeader>
                                    <DialogTitle>
                                        批量设为不供应（{checkedLines.length}{" "}
                                        项）
                                    </DialogTitle>
                                    <DialogDescription>
                                        统一填写不可供原因（销售可见），同时暂存已选行的供给单价。
                                    </DialogDescription>
                                </DialogHeader>
                                <DialogBody className="space-y-3">
                                    <div className="flex flex-wrap gap-1.5">
                                        {UNAVAILABLE_QUICK_PHRASES.map(
                                            (phrase) => (
                                                <Button
                                                    key={phrase.slug}
                                                    id={`${idPrefix}-batch-unavailable-phrase-${phrase.slug}`}
                                                    type="button"
                                                    size="xs"
                                                    variant="outline"
                                                    onClick={() =>
                                                        setBatchUnavailableReason(
                                                            phrase.label,
                                                        )
                                                    }
                                                >
                                                    {phrase.label}
                                                </Button>
                                            ),
                                        )}
                                    </div>
                                    <Textarea
                                        id={`${idPrefix}-batch-unavailable-reason`}
                                        rows={2}
                                        placeholder="请输入不可供原因，如：停产、暂无货源"
                                        value={batchUnavailableReason}
                                        onChange={(event) =>
                                            setBatchUnavailableReason(
                                                event.target.value,
                                            )
                                        }
                                    />
                                </DialogBody>
                                <DialogFooter>
                                    <Button
                                        id={`${idPrefix}-batch-unavailable-cancel`}
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        onClick={() =>
                                            setBatchUnavailableOpen(false)
                                        }
                                    >
                                        取消
                                    </Button>
                                    <Button
                                        id={`${idPrefix}-batch-unavailable-confirm`}
                                        type="button"
                                        size="sm"
                                        disabled={
                                            disabled ||
                                            !batchUnavailableReason.trim()
                                        }
                                        onClick={applyBatchUnavailable}
                                    >
                                        确认设为不供应
                                    </Button>
                                </DialogFooter>
                            </DialogContent>
                        </Dialog>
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
                                className={tableMinWidthClass}
                            >
                                <colgroup>
                                    {editable && <col className="w-9" />}
                                    <col />
                                    {editable && (
                                        <col
                                            className={
                                                compact ? "w-36" : "w-40"
                                            }
                                        />
                                    )}
                                    <col
                                        className={
                                            readOnly
                                                ? "w-28"
                                                : compact
                                                  ? "w-24"
                                                  : "w-28"
                                        }
                                    />
                                    <col
                                        className={
                                            readOnly
                                                ? "w-32"
                                                : compact
                                                  ? "w-36"
                                                  : "w-40"
                                        }
                                    />
                                    {hasQuoteColumn && (
                                        <col
                                            className={
                                                compact ? "w-44" : "w-48"
                                            }
                                        />
                                    )}
                                    <col
                                        className={
                                            readOnly
                                                ? "w-36"
                                                : compact
                                                  ? "w-32"
                                                  : "w-36"
                                        }
                                    />
                                    {taxVisible && (
                                        <col
                                            className={
                                                compact ? "w-20" : "w-24"
                                            }
                                        />
                                    )}
                                    <col
                                        className={readOnly ? "w-36" : "w-28"}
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
                                            {editable ? (
                                                <SortableColumnHeader
                                                    id={`${idPrefix}-sort-sku`}
                                                    label="商品与规格"
                                                    sortKey="sku"
                                                    sortState={sortState}
                                                    onToggle={handleToggleSort}
                                                />
                                            ) : (
                                                "商品与交付"
                                            )}
                                        </TableHead>
                                        {editable && (
                                            <TableHead>要求交付</TableHead>
                                        )}
                                        <TableHead className="border-l border-border/50">
                                            供给结论
                                        </TableHead>
                                        <TableHead
                                            data-align="end"
                                            className="text-right"
                                        >
                                            {editable ? (
                                                <SortableColumnHeader
                                                    id={`${idPrefix}-sort-quantity`}
                                                    label="可供 / 需求"
                                                    sortKey="quantity"
                                                    sortState={sortState}
                                                    align="end"
                                                    onToggle={handleToggleSort}
                                                />
                                            ) : (
                                                "可供 / 需求"
                                            )}
                                        </TableHead>
                                        {hasQuoteColumn && (
                                            <TableHead
                                                data-align="end"
                                                className="text-right"
                                            >
                                                供应商参考
                                            </TableHead>
                                        )}
                                        <TableHead
                                            data-align="end"
                                            className="text-right"
                                        >
                                            {editable ? (
                                                <SortableColumnHeader
                                                    id={`${idPrefix}-sort-price`}
                                                    label="含税供给单价"
                                                    sortKey="price"
                                                    sortState={sortState}
                                                    align="end"
                                                    onToggle={handleToggleSort}
                                                />
                                            ) : (
                                                "含税供给单价"
                                            )}
                                        </TableHead>
                                        {taxVisible && (
                                            <TableHead
                                                data-align="end"
                                                className="text-right"
                                            >
                                                税率
                                            </TableHead>
                                        )}
                                        <TableHead
                                            data-align="end"
                                            className="text-right"
                                        >
                                            {editable ? (
                                                <SortableColumnHeader
                                                    id={`${idPrefix}-sort-subtotal`}
                                                    label="含税小计"
                                                    sortKey="subtotal"
                                                    sortState={sortState}
                                                    align="end"
                                                    onToggle={handleToggleSort}
                                                />
                                            ) : (
                                                "含税小计"
                                            )}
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
                                        ({
                                            value,
                                            line,
                                            issues,
                                            lineState,
                                            subtotal,
                                        }) => (
                                            <InquiryFeedbackRow
                                                key={line.line_id}
                                                rowPrefix={rowPrefix}
                                                readOnly={readOnly}
                                                compact={compact}
                                                taxVisible={taxVisible}
                                                hasQuoteColumn={hasQuoteColumn}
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
                                                lineState={lineState}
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
                                                activeOfferingIds={
                                                    activeOfferingIds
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
                                                onConclusionChange={
                                                    handleConclusionChange
                                                }
                                                onQuantityChange={
                                                    handleQuantityChange
                                                }
                                                onQuantityBlur={
                                                    handleQuantityBlur
                                                }
                                                onQuickAdoptQuote={
                                                    handleQuickAdoptQuote
                                                }
                                                onColumnPaste={
                                                    handleColumnPaste
                                                }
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
                                                colSpan={
                                                    columnCount -
                                                    footerSummaryColSpan
                                                }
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
                                                colSpan={footerSummaryColSpan}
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

                        {extraCostsFooter && (
                            <div
                                className={cn(
                                    "border-b border-border/70 py-2.5",
                                    compact ? "mt-1 px-2" : "px-3",
                                )}
                            >
                                {extraCostsFooter}
                            </div>
                        )}

                        {editable && allRows.length > 0 && (
                            <nav
                                aria-label="采购商品反馈分页"
                                className="flex flex-wrap items-center justify-between gap-2 pt-2.5 text-xs"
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
                    </div>
                </section>
            </TableToolbarScope>
        </TooltipProvider>
    )
}
