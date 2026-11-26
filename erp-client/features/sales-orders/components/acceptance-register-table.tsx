"use client"

import { Fragment, useEffect, useMemo, useState, type ReactNode } from "react"
import { flushSync } from "react-dom"
import { ChevronLeftIcon, ChevronRightIcon, SearchIcon } from "lucide-react"

import { DeliveryPackingDetails } from "@/features/fulfillment-operations/components/delivery-packing-details"
import { OptionCombobox, ReasonTextareaField } from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { RequiredMark } from "@/components/ui/required-mark"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import type { AcceptanceSelectionApi } from "@/features/sales-orders/hooks/use-acceptance-selection"
import {
    ACCEPTANCE_REASON_MAX_BYTES,
    batchDecisionsForFact,
    buildDeliveryFilterOptions,
    compareQty,
    defaultBatchDraft,
    exceptionQuantityLabel,
    formatOccurredAt,
    isPositiveQty,
    isSinglePiece,
    matchesFactSearch,
    passQuantity,
    qtyWithUnit,
    visibleFulfillmentLabel,
    type AcceptanceBatchIssue,
} from "@/features/sales-orders/lib/acceptance-model"
import {
    BATCH_DECISION_LABEL,
    FACT_ONLY_NOTICE,
    SKIP_DECISION,
    type AcceptanceBatchDecision,
    type AcceptanceEligibleFact,
} from "@/features/sales-orders/lib/acceptance-types"

const PAGE_SIZE = 20
const SEARCH_THRESHOLD = 6

type StatusFilter = "all" | "included" | "exception" | "skipped" | "issues"

export type TableLocateRequest = {
    nonce: number
    factId: string
    field?: "qty" | "exc" | "reason" | "line"
}

const QTY_INPUT_CLASS =
    "num min-w-0 border-0 bg-surface-sunken px-2 text-right shadow-none hover:bg-card focus-visible:bg-card"

/** 中大单（4~100+ 批）紧凑验收表格：支持按交付单筛选、搜索、原地变形批量条、异常行内展开与跨页定位。 */
export function AcceptanceRegisterTable({
    facts,
    selection,
    canPost,
    issuesByFact,
    pulsedFactId,
    locateRequest,
    onLocateDone,
    idPrefix = "sales-orders-acceptance",
    listId = "acceptance-register-list",
    fillHeight = false,
    unboundedHeight = false,
    footerExtra,
}: {
    facts: readonly AcceptanceEligibleFact[]
    selection: AcceptanceSelectionApi
    canPost: boolean
    issuesByFact: ReadonlyMap<string, AcceptanceBatchIssue[]>
    pulsedFactId: string | null
    locateRequest: TableLocateRequest | null
    onLocateDone: (factId: string) => void
    idPrefix?: string
    listId?: string
    /** 大单双栏弹窗模式时表格容器填满父容器高度并独立滚动。 */
    fillHeight?: boolean
    /** 工作台内联任务页由外层主画布滚动，不额外套内部限高滚动框。 */
    unboundedHeight?: boolean
    /** 可选表尾补充口径（例如任务页的整单数量汇总）。 */
    footerExtra?: ReactNode
}) {
    const [checked, setChecked] = useState<Set<string>>(() => new Set())
    const [statusFilter, setStatusFilter] = useState<StatusFilter>("all")
    const [deliveryFilter, setDeliveryFilter] = useState<string>("")
    const [search, setSearch] = useState("")
    const [page, setPage] = useState(0)

    const deliveryOptions = useMemo(
        () => buildDeliveryFilterOptions(facts),
        [facts],
    )
    const showSearchRow =
        facts.length > SEARCH_THRESHOLD || deliveryOptions.length >= 2

    const counts = useMemo(() => {
        let included = 0
        let exception = 0
        for (const fact of facts) {
            const draft = selection.selected.get(fact.fulfillmentLineId)
            if (draft) {
                included += 1
                if (draft.result !== "PASS") exception += 1
            }
        }
        return {
            all: facts.length,
            included,
            exception,
            skipped: facts.length - included,
            issues: issuesByFact.size,
        }
    }, [facts, issuesByFact, selection.selected])

    const matching = useMemo(
        () =>
            facts.filter((fact) => {
                const id = fact.fulfillmentLineId
                const draft = selection.selected.get(id)
                if (statusFilter === "included" && !draft) return false
                if (
                    statusFilter === "exception" &&
                    (!draft || draft.result === "PASS")
                ) {
                    return false
                }
                if (statusFilter === "skipped" && draft) return false
                if (statusFilter === "issues" && !issuesByFact.has(id)) {
                    return false
                }
                if (
                    deliveryFilter &&
                    fact.fulfillmentNo.trim() !== deliveryFilter
                ) {
                    return false
                }
                return matchesFactSearch(fact, search)
            }),
        [
            deliveryFilter,
            facts,
            issuesByFact,
            search,
            selection.selected,
            statusFilter,
        ],
    )

    const isFiltered =
        statusFilter !== "all" ||
        Boolean(deliveryFilter) ||
        Boolean(search.trim())
    const pageCount = Math.max(1, Math.ceil(matching.length / PAGE_SIZE))
    const currentPage = Math.min(page, pageCount - 1)
    const pageRows = useMemo(
        () =>
            matching.slice(
                currentPage * PAGE_SIZE,
                (currentPage + 1) * PAGE_SIZE,
            ),
        [currentPage, matching],
    )

    // 跨页精准定位到校验失败或指定批次的输入控件。
    useEffect(() => {
        if (!locateRequest) return
        const { factId, field } = locateRequest
        let targetIndex = matching.findIndex(
            (fact) => fact.fulfillmentLineId === factId,
        )
        if (targetIndex < 0) {
            const fullIndex = facts.findIndex(
                (fact) => fact.fulfillmentLineId === factId,
            )
            if (fullIndex < 0) return
            flushSync(() => {
                setStatusFilter("all")
                setDeliveryFilter("")
                setSearch("")
                setPage(Math.floor(fullIndex / PAGE_SIZE))
            })
            targetIndex = fullIndex
        } else {
            const targetPage = Math.floor(targetIndex / PAGE_SIZE)
            if (targetPage !== currentPage) {
                flushSync(() => setPage(targetPage))
            }
        }

        const segment = toAutomationIdSegment(factId)
        const targetId =
            field === "qty"
                ? `${idPrefix}-batch-${segment}-qty`
                : field === "exc"
                  ? `${idPrefix}-batch-${segment}-exception-qty`
                  : field === "reason"
                    ? `${idPrefix}-batch-${segment}-reason`
                    : `${idPrefix}-batch-${segment}`
        const element =
            document.getElementById(targetId) ??
            document.getElementById(`${idPrefix}-batch-${segment}`)
        element?.scrollIntoView({ block: "center", behavior: "smooth" })
        if (element instanceof HTMLElement) {
            element.focus({ preventScroll: true })
        }
        onLocateDone(factId)
        // eslint-disable-next-line react-hooks/exhaustive-deps -- 仅响应新的定位请求 nonce
    }, [locateRequest?.nonce])

    const checkedFacts = useMemo(
        () => facts.filter((fact) => checked.has(fact.fulfillmentLineId)),
        [checked, facts],
    )
    const checkedCount = checkedFacts.length
    const visibleCheckedCount = pageRows.filter((fact) =>
        checked.has(fact.fulfillmentLineId),
    ).length

    const toggleChecked = (
        rows: readonly AcceptanceEligibleFact[],
        next: boolean,
    ) => {
        setChecked((prev) => {
            const updated = new Set(prev)
            for (const row of rows) {
                if (next) updated.add(row.fulfillmentLineId)
                else updated.delete(row.fulfillmentLineId)
            }
            return updated
        })
    }

    const setRowsAsPass = (rows: readonly AcceptanceEligibleFact[]) => {
        const next = new Map(selection.selected)
        for (const fact of rows) {
            next.set(fact.fulfillmentLineId, defaultBatchDraft(fact))
        }
        selection.replace(next)
    }

    const fillRowsQuantity = (rows: readonly AcceptanceEligibleFact[]) => {
        const next = new Map(selection.selected)
        for (const fact of rows) {
            const existing = next.get(fact.fulfillmentLineId)
            next.set(fact.fulfillmentLineId, {
                ...(existing ?? defaultBatchDraft(fact)),
                fact,
                qty: fact.eligibleQuantity,
            })
        }
        selection.replace(next)
    }

    const skipRows = (rows: readonly AcceptanceEligibleFact[]) => {
        const next = new Map(selection.selected)
        for (const fact of rows) {
            next.delete(fact.fulfillmentLineId)
        }
        selection.replace(next)
    }

    const includeOnlyMatching = () => {
        const next = new Map<string, ReturnType<typeof defaultBatchDraft>>()
        for (const fact of matching) {
            const existing = selection.selected.get(fact.fulfillmentLineId)
            next.set(
                fact.fulfillmentLineId,
                existing ?? defaultBatchDraft(fact),
            )
        }
        selection.replace(next)
    }

    const handleQuantityChange = (
        fact: AcceptanceEligibleFact,
        value: string,
    ) => {
        const id = fact.fulfillmentLineId
        if (!value.trim()) {
            selection.skipFact(id)
            return
        }
        const existing = selection.selected.get(id)
        if (existing) {
            selection.updateDraft(id, { qty: value })
        } else {
            const next = new Map(selection.selected)
            next.set(id, { ...defaultBatchDraft(fact), qty: value })
            selection.replace(next)
        }
    }

    return (
        <div
            id={listId}
            className={cn(
                "flex min-w-0 flex-col gap-2.5",
                fillHeight && "min-h-0 flex-1",
            )}
        >
            {/* 顶部工具栏：默认态与批量操作态单行原地切换，避免跳动 */}
            <div
                className={cn(
                    "flex shrink-0 flex-col gap-2 rounded-lg border px-2.5 py-2 transition-colors",
                    checkedCount > 0
                        ? "border-info-border/70 bg-info-soft/50"
                        : "border-border/60 bg-surface-sunken/50",
                )}
            >
                {checkedCount > 0 ? (
                    <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                            <span className="num text-xs font-medium text-info-soft-foreground">
                                已勾选 {checkedCount} 批
                            </span>
                            {checkedCount < matching.length ? (
                                <Button
                                    id={`${idPrefix}-bulk-select-matching`}
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    onClick={() =>
                                        toggleChecked(matching, true)
                                    }
                                >
                                    全选当前筛选 ({matching.length})
                                </Button>
                            ) : null}
                            <Button
                                id={`${idPrefix}-bulk-uncheck`}
                                type="button"
                                variant="ghost"
                                size="xs"
                                onClick={() => setChecked(new Set())}
                            >
                                取消勾选
                            </Button>
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                            <Button
                                id={`${idPrefix}-bulk-pass`}
                                type="button"
                                variant="secondary"
                                size="xs"
                                disabled={!canPost}
                                onClick={() => setRowsAsPass(checkedFacts)}
                            >
                                设为全部通过
                            </Button>
                            <Button
                                id={`${idPrefix}-bulk-fill`}
                                type="button"
                                variant="outline"
                                size="xs"
                                disabled={!canPost}
                                onClick={() => fillRowsQuantity(checkedFacts)}
                            >
                                填满余量
                            </Button>
                            <Button
                                id={`${idPrefix}-bulk-skip`}
                                type="button"
                                variant="ghost"
                                size="xs"
                                disabled={!canPost}
                                onClick={() => skipRows(checkedFacts)}
                            >
                                暂不登记
                            </Button>
                        </div>
                    </div>
                ) : (
                    <>
                        <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex flex-wrap items-center gap-1">
                                {(
                                    [
                                        ["all", "全部", counts.all],
                                        [
                                            "included",
                                            "本次纳入",
                                            counts.included,
                                        ],
                                        [
                                            "exception",
                                            "有异常",
                                            counts.exception,
                                        ],
                                        ["skipped", "暂不登记", counts.skipped],
                                        ["issues", "待完善", counts.issues],
                                    ] as const
                                ).map(([key, label, count]) =>
                                    key === "all" ||
                                    statusFilter === key ||
                                    count > 0 ? (
                                        <Button
                                            key={key}
                                            id={`${idPrefix}-filter-${key}`}
                                            type="button"
                                            size="xs"
                                            variant={
                                                statusFilter === key
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            aria-pressed={statusFilter === key}
                                            className={cn(
                                                key === "issues" &&
                                                    count > 0 &&
                                                    statusFilter !== key &&
                                                    "text-destructive hover:text-destructive",
                                                key === "exception" &&
                                                    count > 0 &&
                                                    statusFilter !== key &&
                                                    "text-warning-soft-foreground",
                                            )}
                                            onClick={() => {
                                                setStatusFilter(key)
                                                setPage(0)
                                            }}
                                        >
                                            {label}{" "}
                                            <span className="num">{count}</span>
                                        </Button>
                                    ) : null,
                                )}
                            </div>
                            <div className="flex flex-wrap items-center gap-1">
                                {isFiltered && matching.length > 0 ? (
                                    <Button
                                        id={`${idPrefix}-only-matching`}
                                        type="button"
                                        variant="secondary"
                                        size="xs"
                                        disabled={!canPost}
                                        onClick={includeOnlyMatching}
                                    >
                                        仅纳入筛选 ({matching.length})
                                    </Button>
                                ) : null}
                                <Button
                                    id={`${idPrefix}-pass-all`}
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={!canPost}
                                    onClick={() => setRowsAsPass(facts)}
                                >
                                    全量通过
                                </Button>
                                <Button
                                    id={`${idPrefix}-clear-all`}
                                    type="button"
                                    variant="ghost"
                                    size="xs"
                                    disabled={
                                        !canPost ||
                                        selection.selected.size === 0
                                    }
                                    onClick={selection.reset}
                                >
                                    清空
                                </Button>
                            </div>
                        </div>

                        {showSearchRow ? (
                            <div className="flex flex-wrap items-center gap-2">
                                <div className="relative min-w-44 flex-1">
                                    <SearchIcon
                                        aria-hidden="true"
                                        className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                                    />
                                    <Input
                                        id={`${idPrefix}-search`}
                                        size="sm"
                                        aria-label="搜索商品、交付单号或快递单号"
                                        placeholder="搜索商品、交付单号或快递单号"
                                        className="bg-card pl-8"
                                        value={search}
                                        onChange={(event) => {
                                            setSearch(event.target.value)
                                            setPage(0)
                                        }}
                                    />
                                </div>
                                {deliveryOptions.length >= 2 ? (
                                    <div className="w-full sm:w-64">
                                        <OptionCombobox
                                            id={`${idPrefix}-delivery-filter`}
                                            size="sm"
                                            aria-label="按交付单筛选"
                                            placeholder={`全部交付单（${deliveryOptions.length}）`}
                                            allowClear
                                            value={deliveryFilter || null}
                                            options={deliveryOptions.map(
                                                (option) => ({
                                                    value: option.value,
                                                    label: option.label,
                                                }),
                                            )}
                                            inputClassName="bg-card"
                                            onValueChange={(next) => {
                                                setDeliveryFilter(next ?? "")
                                                setPage(0)
                                            }}
                                        />
                                    </div>
                                ) : null}
                            </div>
                        ) : null}
                    </>
                )}
            </div>

            {/* 紧凑表格主体 */}
            <div
                className={cn(
                    "min-w-0 overflow-hidden rounded-lg border border-border/80 bg-card",
                    fillHeight && "flex min-h-0 flex-1 flex-col",
                )}
            >
                <div
                    className={cn(
                        "min-w-0 overflow-auto",
                        fillHeight
                            ? "min-h-0 flex-1"
                            : unboundedHeight
                              ? undefined
                              : "max-h-[min(26rem,48dvh)]",
                    )}
                >
                    <Table className="table-fixed" aria-label="待验交付批次">
                        <colgroup>
                            <col className="w-9" />
                            <col />
                            <col className="w-40" />
                            <col className="w-32" />
                        </colgroup>
                        <TableHeader className="sticky top-0 z-10 bg-surface-sunken [&_tr]:border-b [&_tr]:border-border/80">
                            <TableRow className="hover:bg-transparent">
                                <TableHead className="px-2">
                                    <NativeCheckbox
                                        id={`${idPrefix}-check-page`}
                                        aria-label="勾选当前页批次"
                                        checked={
                                            pageRows.length > 0 &&
                                            visibleCheckedCount ===
                                                pageRows.length
                                        }
                                        indeterminate={
                                            visibleCheckedCount > 0 &&
                                            visibleCheckedCount <
                                                pageRows.length
                                        }
                                        disabled={
                                            !canPost || pageRows.length === 0
                                        }
                                        onCheckedChange={(value) =>
                                            toggleChecked(pageRows, value)
                                        }
                                    />
                                </TableHead>
                                <TableHead className="px-2">
                                    商品 / 交付批次
                                </TableHead>
                                <TableHead className="px-2">本次数量</TableHead>
                                <TableHead className="px-2">验收结果</TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {pageRows.length === 0 ? (
                                <TableRow>
                                    <TableCell
                                        colSpan={4}
                                        className="py-8 text-center text-xs text-muted-foreground"
                                    >
                                        没有符合当前筛选条件的待验批次
                                    </TableCell>
                                </TableRow>
                            ) : null}

                            {pageRows.map((fact) => {
                                const factId = fact.fulfillmentLineId
                                const segment = toAutomationIdSegment(factId)
                                const prefix = `${idPrefix}-batch-${segment}`
                                const draft = selection.selected.get(factId)
                                const decision: AcceptanceBatchDecision =
                                    draft?.result ?? SKIP_DECISION
                                const exception =
                                    draft && draft.result !== "PASS"
                                        ? draft
                                        : undefined
                                const singlePiece = isSinglePiece(
                                    fact.eligibleQuantity,
                                )
                                const fullException = Boolean(
                                    exception &&
                                    ![...selection.selected.values()].some(
                                        (entry) =>
                                            entry.fact.salesOrderLineId ===
                                                fact.salesOrderLineId &&
                                            isPositiveQty(passQuantity(entry)),
                                    ),
                                )
                                const rowIssues = issuesByFact.get(factId)
                                const hasSubRow = Boolean(
                                    exception || rowIssues?.length,
                                )
                                const isSevere =
                                    exception?.result === "REJECT" ||
                                    exception?.result === "SERVICE_FAIL"
                                const isPulsed = pulsedFactId === factId
                                const trackingEntries = (
                                    fact.trackingEntries ?? []
                                ).filter(
                                    (entry) =>
                                        entry.salesOrderLineId ===
                                        fact.salesOrderLineId,
                                )
                                const hasIssueField = (
                                    field: "qty" | "exc" | "reason",
                                ) =>
                                    Boolean(
                                        rowIssues?.some(
                                            (issue) => issue.field === field,
                                        ),
                                    )
                                const showFillBtn =
                                    !singlePiece &&
                                    (!draft ||
                                        compareQty(
                                            draft.qty,
                                            fact.eligibleQuantity,
                                        ) !== 0)

                                return (
                                    <Fragment key={factId}>
                                        <TableRow
                                            id={prefix}
                                            tabIndex={-1}
                                            data-state={
                                                checked.has(factId)
                                                    ? "selected"
                                                    : undefined
                                            }
                                            className={cn(
                                                hasSubRow && "border-b-0",
                                                !draft && "opacity-60",
                                                isPulsed &&
                                                    "bg-info-soft/60 ring-1 ring-primary/50 ring-inset",
                                            )}
                                        >
                                            <TableCell className="px-2 align-top pt-2.5">
                                                <NativeCheckbox
                                                    id={`${prefix}-check`}
                                                    aria-label={`勾选 ${fact.itemSnapshot}`}
                                                    checked={checked.has(
                                                        factId,
                                                    )}
                                                    disabled={!canPost}
                                                    onCheckedChange={(value) =>
                                                        toggleChecked(
                                                            [fact],
                                                            value,
                                                        )
                                                    }
                                                />
                                            </TableCell>
                                            <TableCell className="px-2 py-2 whitespace-normal wrap-anywhere">
                                                <div className="flex flex-wrap items-center gap-1.5">
                                                    <span className="num rounded bg-muted px-1 py-0.5 text-tiny text-muted-foreground">
                                                        #{fact.lineNo}
                                                    </span>
                                                    <span className="text-body-compact font-medium text-foreground">
                                                        {fact.itemSnapshot}
                                                    </span>
                                                </div>
                                                <p className="mt-0.5 text-xs text-muted-foreground">
                                                    <span className="num font-mono">
                                                        {visibleFulfillmentLabel(
                                                            fact,
                                                        )}
                                                    </span>
                                                    {" · "}
                                                    <span>
                                                        {formatOccurredAt(
                                                            fact.occurredAt,
                                                        )}
                                                    </span>
                                                    {trackingEntries.map(
                                                        (entry) => (
                                                            <span
                                                                key={`${entry.salesOrderLineId}:${entry.carrier ?? ""}:${entry.trackingNo}`}
                                                            >
                                                                {" · "}
                                                                {entry.carrier
                                                                    ? `${entry.carrier} `
                                                                    : ""}
                                                                <span className="num font-mono">
                                                                    {
                                                                        entry.trackingNo
                                                                    }
                                                                </span>
                                                            </span>
                                                        ),
                                                    )}
                                                </p>
                                                {fact.deliveryId ? (
                                                    <DeliveryPackingDetails
                                                        deliveryId={
                                                            fact.deliveryId
                                                        }
                                                        fulfillmentLineId={
                                                            factId
                                                        }
                                                        idPrefix={`acceptance-${segment}`}
                                                    />
                                                ) : null}
                                            </TableCell>
                                            <TableCell className="px-2 py-2 align-top">
                                                {singlePiece ? (
                                                    <div className="flex items-center justify-between gap-1 pt-1">
                                                        <span className="num text-xs font-medium text-foreground">
                                                            {draft
                                                                ? qtyWithUnit(
                                                                      draft.qty,
                                                                      fact.unitName,
                                                                  )
                                                                : `0 / ${qtyWithUnit(fact.eligibleQuantity, fact.unitName)}`}
                                                        </span>
                                                        {!draft ? (
                                                            <Button
                                                                id={`${prefix}-fill`}
                                                                type="button"
                                                                variant="ghost"
                                                                size="xs"
                                                                disabled={
                                                                    !canPost
                                                                }
                                                                onClick={() =>
                                                                    setRowsAsPass(
                                                                        [fact],
                                                                    )
                                                                }
                                                            >
                                                                纳入
                                                            </Button>
                                                        ) : null}
                                                    </div>
                                                ) : (
                                                    <div className="flex flex-wrap items-center gap-1">
                                                        <Input
                                                            id={`${prefix}-qty`}
                                                            size="sm"
                                                            aria-label={`${fact.itemSnapshot} 本次验收数量`}
                                                            aria-invalid={
                                                                hasIssueField(
                                                                    "qty",
                                                                ) || undefined
                                                            }
                                                            inputMode="decimal"
                                                            className={cn(
                                                                QTY_INPUT_CLASS,
                                                                "w-16",
                                                            )}
                                                            value={
                                                                draft?.qty ?? ""
                                                            }
                                                            placeholder="0"
                                                            disabled={!canPost}
                                                            onChange={(event) =>
                                                                handleQuantityChange(
                                                                    fact,
                                                                    event.target
                                                                        .value,
                                                                )
                                                            }
                                                            onBlur={(event) => {
                                                                const raw =
                                                                    event.target
                                                                        .value
                                                                if (!raw.trim())
                                                                    return
                                                                try {
                                                                    if (
                                                                        compareDecimal(
                                                                            raw,
                                                                            "0",
                                                                            6,
                                                                        ) === 0
                                                                    ) {
                                                                        selection.skipFact(
                                                                            factId,
                                                                        )
                                                                    }
                                                                } catch {
                                                                    // 保留非法输入供修改
                                                                }
                                                            }}
                                                        />
                                                        <span className="num text-tiny text-muted-foreground">
                                                            /{" "}
                                                            {qtyWithUnit(
                                                                fact.eligibleQuantity,
                                                                fact.unitName,
                                                            )}
                                                        </span>
                                                        {showFillBtn ? (
                                                            <Button
                                                                id={`${prefix}-fill`}
                                                                type="button"
                                                                variant="ghost"
                                                                size="xs"
                                                                disabled={
                                                                    !canPost
                                                                }
                                                                onClick={() =>
                                                                    fillRowsQuantity(
                                                                        [fact],
                                                                    )
                                                                }
                                                            >
                                                                填满
                                                            </Button>
                                                        ) : null}
                                                    </div>
                                                )}
                                            </TableCell>
                                            <TableCell className="px-2 py-2 align-top">
                                                <OptionCombobox
                                                    id={`${prefix}-result`}
                                                    size="sm"
                                                    allowClear={false}
                                                    disabled={!canPost}
                                                    aria-label={`${fact.itemSnapshot} 验收结果`}
                                                    value={decision}
                                                    options={batchDecisionsForFact(
                                                        fact,
                                                    ).map((opt) => ({
                                                        value: opt,
                                                        label: BATCH_DECISION_LABEL[
                                                            opt
                                                        ],
                                                    }))}
                                                    inputClassName={cn(
                                                        "w-full min-w-0 border-0 shadow-none",
                                                        decision === "PASS" &&
                                                            "bg-surface-sunken hover:bg-card",
                                                        decision === "SHORT" &&
                                                            "bg-warning-soft text-warning-soft-foreground",
                                                        (decision ===
                                                            "REJECT" ||
                                                            decision ===
                                                                "SERVICE_FAIL") &&
                                                            "bg-destructive-soft text-destructive-soft-foreground",
                                                        decision ===
                                                            SKIP_DECISION &&
                                                            "bg-surface-sunken text-muted-foreground",
                                                    )}
                                                    onValueChange={(value) => {
                                                        const next =
                                                            value as AcceptanceBatchDecision | null
                                                        if (
                                                            next ===
                                                            SKIP_DECISION
                                                        ) {
                                                            selection.skipFact(
                                                                factId,
                                                            )
                                                        } else if (next) {
                                                            selection.selectResult(
                                                                fact,
                                                                next,
                                                            )
                                                        }
                                                    }}
                                                />
                                            </TableCell>
                                        </TableRow>

                                        {hasSubRow ? (
                                            <TableRow
                                                className={cn(
                                                    isSevere
                                                        ? "bg-destructive-soft/35"
                                                        : "bg-warning-soft/35",
                                                )}
                                            >
                                                <TableCell
                                                    colSpan={4}
                                                    className={cn(
                                                        "border-l-2 px-3 py-2.5 whitespace-normal",
                                                        isSevere
                                                            ? "border-l-destructive"
                                                            : "border-l-warning",
                                                    )}
                                                >
                                                    {exception &&
                                                    !(
                                                        singlePiece &&
                                                        fullException
                                                    ) ? (
                                                        <div className="space-y-1.5">
                                                            <div
                                                                className={cn(
                                                                    "grid min-w-0 gap-2.5",
                                                                    !singlePiece &&
                                                                        "sm:grid-cols-[7rem_minmax(0,1fr)]",
                                                                )}
                                                            >
                                                                {!singlePiece ? (
                                                                    <Field className="min-w-0 gap-1">
                                                                        <FieldLabel
                                                                            htmlFor={`${prefix}-exception-qty`}
                                                                        >
                                                                            {exceptionQuantityLabel(
                                                                                exception.result,
                                                                            )}
                                                                            <RequiredMark />
                                                                        </FieldLabel>
                                                                        <Input
                                                                            id={`${prefix}-exception-qty`}
                                                                            size="sm"
                                                                            inputMode="decimal"
                                                                            className={
                                                                                QTY_INPUT_CLASS
                                                                            }
                                                                            disabled={
                                                                                !canPost
                                                                            }
                                                                            aria-invalid={
                                                                                hasIssueField(
                                                                                    "exc",
                                                                                ) ||
                                                                                undefined
                                                                            }
                                                                            value={
                                                                                exception.exceptionQty
                                                                            }
                                                                            onChange={(
                                                                                event,
                                                                            ) =>
                                                                                selection.updateDraft(
                                                                                    factId,
                                                                                    {
                                                                                        exceptionQty:
                                                                                            event
                                                                                                .target
                                                                                                .value,
                                                                                    },
                                                                                )
                                                                            }
                                                                        />
                                                                    </Field>
                                                                ) : null}
                                                                <ReasonTextareaField
                                                                    id={`${prefix}-reason`}
                                                                    mode="utf8-bytes"
                                                                    max={
                                                                        ACCEPTANCE_REASON_MAX_BYTES
                                                                    }
                                                                    label="客户反馈"
                                                                    rows={1}
                                                                    required
                                                                    disabled={
                                                                        !canPost
                                                                    }
                                                                    invalid={hasIssueField(
                                                                        "reason",
                                                                    )}
                                                                    value={
                                                                        exception.reason
                                                                    }
                                                                    placeholder="说明短少、拒收或服务不通过情况"
                                                                    onChange={(
                                                                        reason,
                                                                    ) =>
                                                                        selection.updateDraft(
                                                                            factId,
                                                                            {
                                                                                reason,
                                                                            },
                                                                        )
                                                                    }
                                                                />
                                                            </div>
                                                            {!fullException ? (
                                                                <p className="text-tiny text-warning-soft-foreground">
                                                                    {
                                                                        FACT_ONLY_NOTICE
                                                                    }
                                                                </p>
                                                            ) : null}
                                                        </div>
                                                    ) : null}

                                                    {fullException ? (
                                                        <div
                                                            role="alert"
                                                            className={cn(
                                                                "flex flex-wrap items-center justify-between gap-2 text-xs text-warning-soft-foreground",
                                                                !singlePiece &&
                                                                    "mt-2 border-t border-warning-border/60 pt-2",
                                                            )}
                                                        >
                                                            <p className="min-w-0 flex-1">
                                                                {singlePiece
                                                                    ? "单件商品全额异常暂不能登记验收，请暂不登记本批后另建退货或拒收处理单。"
                                                                    : "本明细当前通过数量为 0，请调小异常数量或暂不登记本批后另建异常处理单。"}
                                                            </p>
                                                            <Button
                                                                id={`${prefix}-skip`}
                                                                type="button"
                                                                variant="outline"
                                                                size="xs"
                                                                disabled={
                                                                    !canPost
                                                                }
                                                                onClick={() =>
                                                                    selection.skipFact(
                                                                        factId,
                                                                    )
                                                                }
                                                            >
                                                                暂不登记本批
                                                            </Button>
                                                        </div>
                                                    ) : null}

                                                    {rowIssues?.some(
                                                        (issue) =>
                                                            !(
                                                                fullException &&
                                                                issue.field ===
                                                                    "line"
                                                            ),
                                                    ) ? (
                                                        <ul
                                                            role="alert"
                                                            className="mt-1.5 space-y-0.5 text-xs text-destructive"
                                                        >
                                                            {rowIssues
                                                                .filter(
                                                                    (issue) =>
                                                                        !(
                                                                            fullException &&
                                                                            issue.field ===
                                                                                "line"
                                                                        ),
                                                                )
                                                                .map(
                                                                    (issue) => (
                                                                        <li
                                                                            key={
                                                                                issue.id
                                                                            }
                                                                        >
                                                                            {
                                                                                issue.message
                                                                            }
                                                                        </li>
                                                                    ),
                                                                )}
                                                        </ul>
                                                    ) : null}
                                                </TableCell>
                                            </TableRow>
                                        ) : null}
                                    </Fragment>
                                )
                            })}
                        </TableBody>
                    </Table>
                </div>

                {/* 表尾：整单汇总口径 + 分页控制 */}
                <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-t border-border/80 bg-surface-sunken/60 px-3 py-2 text-xs text-muted-foreground">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                        <span>
                            整单纳入{" "}
                            <span className="num font-medium text-foreground">
                                {counts.included} / {counts.all}
                            </span>{" "}
                            批
                        </span>
                        {counts.exception > 0 ? (
                            <span className="text-warning-soft-foreground">
                                · 异常{" "}
                                <span className="num font-medium">
                                    {counts.exception}
                                </span>
                            </span>
                        ) : null}
                        {isFiltered ? (
                            <span>
                                （当前筛选{" "}
                                <span className="num">{matching.length}</span>{" "}
                                批）
                            </span>
                        ) : null}
                        {footerExtra}
                    </div>
                    {pageCount > 1 ? (
                        <div className="flex items-center gap-1">
                            <Button
                                id={`${idPrefix}-page-prev`}
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="上一页"
                                disabled={currentPage === 0}
                                onClick={() =>
                                    setPage(Math.max(0, currentPage - 1))
                                }
                            >
                                <ChevronLeftIcon aria-hidden="true" />
                            </Button>
                            <span className="num px-1 text-foreground">
                                {currentPage + 1} / {pageCount}
                            </span>
                            <Button
                                id={`${idPrefix}-page-next`}
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="下一页"
                                disabled={currentPage + 1 >= pageCount}
                                onClick={() =>
                                    setPage(
                                        Math.min(
                                            pageCount - 1,
                                            currentPage + 1,
                                        ),
                                    )
                                }
                            >
                                <ChevronRightIcon aria-hidden="true" />
                            </Button>
                        </div>
                    ) : null}
                </div>
            </div>
        </div>
    )
}
