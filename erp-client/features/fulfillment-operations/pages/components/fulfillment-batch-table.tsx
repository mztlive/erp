"use client"

import { useImperativeHandle, useState, type Ref } from "react"
import {
    ChevronLeftIcon,
    ChevronRightIcon,
    SearchIcon,
    TriangleAlertIcon,
    Undo2Icon,
} from "lucide-react"
import { OptionCombobox, type ValidationIssue } from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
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
import { QUALITY_RESULT_OPTIONS } from "@/lib/business-options"
import { compareDecimal } from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import { lineItemTitle } from "../../lib/readable-label"
import { withDerivedQualified } from "../../lib/validation"
import type {
    FulfillmentDraft,
    FulfillmentOperation,
    FulfillmentSourceLine,
    ReceiptDraftLine,
} from "../../types"
import { isPendingEntryIssue } from "./fulfillment-task-overview"
import {
    positiveQuantity,
    type fulfillmentBatchQuantities,
} from "./fulfillment-task-quantities"

const FILTER_THRESHOLD = 8
const PAGE_SIZE = 20
const QUALITY_LABELS: Readonly<Record<string, string>> = {
    PASSED: "合格",
    PARTIAL: "部分合格",
    REJECTED: "不合格",
    合格: "合格",
    部分合格: "部分合格",
    不合格: "不合格",
    待检: "待检",
}
const inlineInputClassName =
    "num min-w-0 border-input/85 bg-surface-control px-2 text-right shadow-none hover:border-primary/55 focus-visible:border-primary"

function isQuantityAtLimit(quantity: string, limit?: string): boolean {
    if (!limit) return false
    try {
        return compareDecimal(quantity, limit, 6) >= 0
    } catch {
        return false
    }
}

type BatchRow = {
    id: string
    targetId: string
    name: string
    sku: string
    unit: string
    quantity: string
    limit?: string
    receipt?: ReceiptDraftLine
    lineIndex?: number
    address?: string
    addressKey?: string
    pendingAddress?: boolean
    allocation?: { destination: string; line: string; limit: string }
    editableKind: "dispatch" | "receipt" | "electronic" | "service" | "readonly"
}

function batchRows(
    operation: FulfillmentOperation,
    draft: FulfillmentDraft,
): BatchRow[] {
    function item(source: FulfillmentSourceLine | undefined, index: number) {
        return {
            name: lineItemTitle(source?.itemName, index),
            sku: source?.skuCode ?? "",
            unit: source?.unitName ?? "",
        }
    }

    if (draft.type === "RECEIPT") {
        return draft.lines.map((line, index) => {
            const source = operation.lines.find(
                (entry) =>
                    entry.purchaseRevisionLineId ===
                    line.purchaseRevisionLineId,
            )
            const id = `fulfillment-operations-receipt-form-received-quantity-${toAutomationIdSegment(line.purchaseRevisionLineId)}`
            return {
                ...item(source, index),
                id,
                targetId: id,
                quantity: line.receivedQuantity,
                limit: source?.remainingQuantity,
                receipt: line,
                lineIndex: index,
                editableKind: "receipt",
            }
        })
    }

    if (draft.type === "WAREHOUSE_SHIP" || draft.type === "SUPPLIER_DIRECT") {
        return []
    }

    const kind = draft.type === "ELECTRONIC" ? "electronic" : "service"
    return draft.lines.map((line, index) => {
        const source = operation.lines.find(
            (entry) => entry.salesOrderLineId === line.salesOrderLineId,
        )
        const id = `fulfillment-operations-${kind}-form-quantity-${toAutomationIdSegment(line.salesOrderLineId)}`
        return {
            ...item(source, index),
            id,
            targetId: id,
            quantity: line.quantity,
            limit: source?.remainingQuantity,
            lineIndex: index,
            editableKind: kind,
        }
    })
}

function receiptFieldIds(line: ReceiptDraftLine) {
    const key = toAutomationIdSegment(line.purchaseRevisionLineId)
    return {
        qualified: `fulfillment-operations-receipt-form-qualified-quantity-${key}`,
        rejected: `fulfillment-operations-receipt-form-rejected-quantity-${key}`,
        result: `fulfillment-operations-receipt-form-quality-result-${key}`,
    }
}

function rowTargets(row: BatchRow) {
    return row.receipt
        ? [row.targetId, ...Object.values(receiptFieldIds(row.receipt))]
        : [row.targetId]
}

export type FulfillmentBatchTableHandle = {
    reveal: (targetId?: string) => string | undefined
}

export function FulfillmentBatchTable({
    id,
    operation,
    draft,
    quantities,
    disabled,
    issues,
    canUndo = false,
    onUndo,
    onChange,
    ref,
}: {
    id: string
    operation: FulfillmentOperation
    draft: FulfillmentDraft
    quantities?: ReturnType<typeof fulfillmentBatchQuantities>
    disabled: boolean
    issues: readonly ValidationIssue[]
    canUndo?: boolean
    onUndo?: () => void
    onChange: (draft: FulfillmentDraft) => void
    ref: Ref<FulfillmentBatchTableHandle>
}) {
    const [checked, setChecked] = useState<Set<string>>(() => new Set())
    const [query, setQuery] = useState("")
    const [onlyIssues, setOnlyIssues] = useState(false)
    const [page, setPage] = useState(0)
    const rows = batchRows(operation, draft)
    const search = query.trim().toLocaleLowerCase()
    const allMessagesByTarget = new Map<string, string[]>()
    const alertMessagesByTarget = new Map<string, string[]>()
    for (const issue of issues) {
        if (!issue.targetId) continue
        const allList = allMessagesByTarget.get(issue.targetId) ?? []
        allList.push(issue.message)
        allMessagesByTarget.set(issue.targetId, allList)
        if (!isPendingEntryIssue(issue)) {
            const alertList = alertMessagesByTarget.get(issue.targetId) ?? []
            alertList.push(issue.message)
            alertMessagesByTarget.set(issue.targetId, alertList)
        }
    }
    const allProblems = (row: BatchRow) =>
        rowTargets(row).flatMap(
            (target) => allMessagesByTarget.get(target) ?? [],
        )
    const alertProblems = (row: BatchRow) =>
        rowTargets(row).flatMap(
            (target) => alertMessagesByTarget.get(target) ?? [],
        )

    const rowHasAnyIssue = (row: BatchRow) => allProblems(row).length > 0
    const rowHasAlertIssue = (row: BatchRow) => alertProblems(row).length > 0
    const issueRowCount = rows.filter(rowHasAlertIssue).length
    const showCheckboxes = rows.length > 1
    const showFilterTabs =
        rows.length > FILTER_THRESHOLD ||
        onlyIssues ||
        Boolean(search) ||
        (rows.length > 1 && issueRowCount > 0 && issueRowCount < rows.length)
    const showSearch = rows.length > FILTER_THRESHOLD || Boolean(search)
    const showFilters = showFilterTabs || showSearch

    const filtered = showFilters
        ? rows.filter(
              (row) =>
                  (!onlyIssues || rowHasAlertIssue(row)) &&
                  `${row.name} ${row.sku} ${row.address ?? ""}`
                      .toLocaleLowerCase()
                      .includes(search),
          )
        : rows
    const pageCount = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE))
    const currentPage = Math.min(page, pageCount - 1)
    const visible = filtered.slice(
        currentPage * PAGE_SIZE,
        (currentPage + 1) * PAGE_SIZE,
    )
    const receipt = draft.type === "RECEIPT"
    const quantityLabel = receipt
        ? "本次到货"
        : draft.type === "SERVICE"
          ? "本次完成"
          : draft.type === "ELECTRONIC"
            ? "本次交付"
            : "本次发货"
    const remainingHeaderLabel = receipt
        ? "待收余量"
        : draft.type === "SERVICE"
          ? "待完成余量"
          : draft.type === "ELECTRONIC"
            ? "待交付余量"
            : "待履约余量"

    useImperativeHandle(ref, () => ({
        reveal(targetId) {
            const index = targetId
                ? rows.findIndex((row) => rowTargets(row).includes(targetId))
                : Math.max(0, rows.findIndex(rowHasAnyIssue))
            const row = rows[index]
            if (!row) return undefined
            setQuery("")
            setOnlyIssues(false)
            setPage(Math.floor(index / PAGE_SIZE))
            return !targetId || targetId === row.targetId ? row.id : targetId
        },
    }))

    function setCheckedRows(targetRows: readonly BatchRow[], next: boolean) {
        setChecked((current) => {
            const changed = new Set(current)
            for (const row of targetRows) {
                if (next) changed.add(row.id)
                else changed.delete(row.id)
            }
            return changed
        })
    }

    function applyQuantities(
        values: Array<{ row: BatchRow; quantity: string }>,
    ) {
        if (!values.length) return
        if (draft.type === "RECEIPT") {
            const byIndex = new Map<number, string>()
            for (const { row, quantity } of values) {
                if (row.lineIndex !== undefined)
                    byIndex.set(row.lineIndex, quantity)
            }
            const lines = draft.lines.map((line, index) => {
                const quantity = byIndex.get(index)
                if (quantity === undefined) return line
                return withDerivedQualified({
                    ...line,
                    receivedQuantity: quantity,
                })
            })
            onChange({ ...draft, lines })
            return
        }
        if (draft.type === "ELECTRONIC" || draft.type === "SERVICE") {
            const byIndex = new Map<number, string>()
            for (const { row, quantity } of values) {
                if (row.lineIndex !== undefined)
                    byIndex.set(row.lineIndex, quantity)
            }
            const lines = draft.lines.map((line, index) => {
                const quantity = byIndex.get(index)
                if (quantity === undefined) return line
                return { ...line, quantity }
            })
            onChange({ ...draft, lines })
        }
    }

    function updateReceiptLine(
        lineIndex: number,
        patch: Partial<ReceiptDraftLine>,
        deriveQualified = false,
    ) {
        if (draft.type !== "RECEIPT") return
        const lines = draft.lines.map((line, index) => {
            if (index !== lineIndex) return line
            const next = { ...line, ...patch }
            return deriveQualified ? withDerivedQualified(next) : next
        })
        onChange({ ...draft, lines })
    }

    const fillableRows = (targetRows: readonly BatchRow[]) =>
        targetRows.flatMap((row) =>
            row.editableKind !== "readonly" &&
            row.limit &&
            positiveQuantity(row.limit) &&
            !isQuantityAtLimit(row.quantity, row.limit)
                ? [{ row, quantity: row.limit }]
                : [],
        )

    const clearableRows = (targetRows: readonly BatchRow[]) =>
        targetRows.flatMap((row) =>
            row.editableKind !== "readonly" ? [{ row, quantity: "0" }] : [],
        )

    const fillableAll = fillableRows(rows)
    const checkedRows = showCheckboxes
        ? rows.filter((row) => checked.has(row.id))
        : []
    const checkedCount = checkedRows.length
    const visibleCheckedCount = showCheckboxes
        ? visible.filter((row) => checked.has(row.id)).length
        : 0
    const isFiltered = filtered.length < rows.length
    const showPagination = filtered.length > PAGE_SIZE && pageCount > 1
    const showFooter = rows.length > 1 || isFiltered || showPagination
    const colSpan = (showCheckboxes ? 1 : 0) + 2 + (receipt ? 1 : 0)

    if (!rows.length) return null

    return (
        <section
            id={id}
            tabIndex={-1}
            className="space-y-2 outline-none"
            aria-label="本次履约明细"
        >
            <div
                className={cn(
                    "flex min-h-10 min-w-0 flex-wrap items-center justify-between gap-2 rounded-md border px-2 py-1 transition-colors",
                    checkedCount > 0
                        ? "border-info-border/70 bg-info-soft/50"
                        : "border-transparent px-0",
                )}
            >
                {checkedCount > 0 ? (
                    <>
                        <div className="flex flex-wrap items-center gap-2">
                            <span className="num text-xs font-medium text-info-soft-foreground">
                                已勾选 {checkedCount} 行
                            </span>
                            {checkedCount < filtered.length ? (
                                <Button
                                    id={`${id}-check-all`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    onClick={() =>
                                        setCheckedRows(filtered, true)
                                    }
                                >
                                    全选 ({filtered.length})
                                </Button>
                            ) : null}
                            <Button
                                id={`${id}-uncheck`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                onClick={() => setChecked(new Set())}
                            >
                                取消勾选
                            </Button>
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                            {receipt ? (
                                <Button
                                    id={`${id}-pass-checked`}
                                    type="button"
                                    size="xs"
                                    variant="secondary"
                                    disabled={disabled}
                                    onClick={() => {
                                        const selectedIndices = new Set(
                                            checkedRows
                                                .map((row) => row.lineIndex)
                                                .filter(
                                                    (index): index is number =>
                                                        index !== undefined,
                                                ),
                                        )
                                        if (
                                            draft.type !== "RECEIPT" ||
                                            !selectedIndices.size
                                        ) {
                                            return
                                        }
                                        const lines = draft.lines.map(
                                            (line, index) =>
                                                selectedIndices.has(index)
                                                    ? {
                                                          ...line,
                                                          qualityResult: "合格",
                                                          qualifiedQuantity:
                                                              line.receivedQuantity,
                                                          rejectedQuantity: "0",
                                                      }
                                                    : line,
                                        )
                                        onChange({ ...draft, lines })
                                    }}
                                >
                                    批量设为合格
                                </Button>
                            ) : null}
                            <Button
                                id={`${id}-fill-checked`}
                                type="button"
                                size="xs"
                                variant="secondary"
                                disabled={
                                    disabled ||
                                    !fillableRows(checkedRows).length
                                }
                                onClick={() =>
                                    applyQuantities(fillableRows(checkedRows))
                                }
                            >
                                勾选项填余量
                            </Button>
                            <Button
                                id={`${id}-clear-checked`}
                                type="button"
                                size="xs"
                                variant="ghost"
                                disabled={
                                    disabled ||
                                    !clearableRows(checkedRows).length
                                }
                                onClick={() =>
                                    applyQuantities(clearableRows(checkedRows))
                                }
                            >
                                清空勾选项数量
                            </Button>
                        </div>
                    </>
                ) : (
                    <>
                        <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                            <h3 className="text-body-compact font-semibold">
                                履约明细
                                {rows.length > 1 && !showFilterTabs ? (
                                    <span className="num ml-1.5 text-xs font-normal text-muted-foreground">
                                        {rows.length} 行
                                    </span>
                                ) : null}
                            </h3>
                            {showFilterTabs ? (
                                <>
                                    <Button
                                        id={`${id}-filter-all`}
                                        type="button"
                                        variant={
                                            !onlyIssues ? "secondary" : "ghost"
                                        }
                                        aria-pressed={!onlyIssues}
                                        size="xs"
                                        onClick={() => {
                                            setOnlyIssues(false)
                                            setPage(0)
                                        }}
                                    >
                                        全部{" "}
                                        <span className="num">
                                            {rows.length}
                                        </span>
                                    </Button>
                                    {issueRowCount > 0 || onlyIssues ? (
                                        <Button
                                            id={`${id}-issues`}
                                            type="button"
                                            variant={
                                                onlyIssues
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            aria-pressed={onlyIssues}
                                            size="xs"
                                            onClick={() => {
                                                setOnlyIssues(!onlyIssues)
                                                setPage(0)
                                            }}
                                        >
                                            待完善{" "}
                                            <span className="num">
                                                {issueRowCount}
                                            </span>
                                        </Button>
                                    ) : null}
                                </>
                            ) : null}
                            {showSearch ? (
                                <div className="relative min-w-28 flex-[1_1_9rem]">
                                    <SearchIcon
                                        aria-hidden="true"
                                        className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground"
                                    />
                                    <Input
                                        id={`${id}-search`}
                                        type="search"
                                        size="sm"
                                        aria-label="搜索商品、编码或收货地址"
                                        placeholder="搜索履约明细"
                                        className="pl-7"
                                        value={query}
                                        onChange={(event) => {
                                            setQuery(event.target.value)
                                            setPage(0)
                                        }}
                                    />
                                </div>
                            ) : null}
                        </div>
                        <div className="flex flex-wrap items-center gap-1">
                            {canUndo && onUndo ? (
                                <Button
                                    id={`${id}-undo`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    disabled={disabled}
                                    onClick={onUndo}
                                >
                                    <Undo2Icon aria-hidden="true" />
                                    撤销
                                </Button>
                            ) : null}
                            {fillableAll.length > 0 ? (
                                <Button
                                    id={`${id}-fill-all`}
                                    type="button"
                                    size="xs"
                                    variant="outline"
                                    disabled={disabled}
                                    onClick={() => applyQuantities(fillableAll)}
                                >
                                    全量填入
                                </Button>
                            ) : null}
                        </div>
                    </>
                )}
            </div>

            <Table className="table-fixed [&_td]:px-2 [&_th]:bg-surface-sunken [&_th]:px-2 [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md">
                <colgroup>
                    {showCheckboxes ? <col className="w-9" /> : null}
                    <col />
                    <col className={receipt ? "w-[28%]" : "w-[38%]"} />
                    {receipt ? <col className="w-[34%]" /> : null}
                </colgroup>
                <TableHeader className="bg-transparent [&_tr]:border-0">
                    <TableRow className="border-0 hover:bg-transparent">
                        {showCheckboxes ? (
                            <TableHead>
                                <NativeCheckbox
                                    id={`${id}-check-visible`}
                                    aria-label="勾选当前页履约明细"
                                    checked={
                                        visible.length > 0 &&
                                        visibleCheckedCount === visible.length
                                    }
                                    indeterminate={
                                        visibleCheckedCount > 0 &&
                                        visibleCheckedCount < visible.length
                                    }
                                    disabled={disabled || visible.length === 0}
                                    onCheckedChange={(value) =>
                                        setCheckedRows(visible, value)
                                    }
                                />
                            </TableHead>
                        ) : null}
                        <TableHead>商品／项目</TableHead>
                        <TableHead className="whitespace-normal">
                            {quantityLabel} / {remainingHeaderLabel}
                        </TableHead>
                        {receipt ? <TableHead>质检</TableHead> : null}
                    </TableRow>
                </TableHeader>
                <TableBody>
                    {visible.flatMap((row) => {
                        const rowAlerts = [...new Set(alertProblems(row))]
                        const fill =
                            row.editableKind !== "readonly" &&
                            row.limit &&
                            positiveQuantity(row.limit) &&
                            !isQuantityAtLimit(row.quantity, row.limit)
                                ? { row, quantity: row.limit }
                                : null
                        const isZeroQuantity = !positiveQuantity(row.quantity)

                        const mainRow = (
                            <TableRow
                                key={row.id}
                                tabIndex={-1}
                                data-state={
                                    checked.has(row.id) ? "selected" : undefined
                                }
                                className={cn(
                                    isZeroQuantity && "opacity-60",
                                    rowAlerts.length > 0 && "border-b-0",
                                )}
                            >
                                {showCheckboxes ? (
                                    <TableCell className="align-top">
                                        <NativeCheckbox
                                            id={`${row.id}-check`}
                                            aria-label={`勾选 ${row.name} 批量处理`}
                                            checked={checked.has(row.id)}
                                            disabled={disabled}
                                            onCheckedChange={(value) =>
                                                setCheckedRows([row], value)
                                            }
                                        />
                                    </TableCell>
                                ) : null}
                                <TableCell className="align-top whitespace-normal">
                                    <p className="wrap-anywhere font-medium">
                                        {row.name}
                                    </p>
                                    {row.sku || row.address ? (
                                        <p className="mt-0.5 wrap-anywhere text-xs text-muted-foreground">
                                            {[row.sku, row.address]
                                                .filter(Boolean)
                                                .join(" · ")}
                                        </p>
                                    ) : null}
                                </TableCell>
                                <TableCell className="align-top whitespace-normal">
                                    <div className="flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1">
                                        {row.editableKind !== "readonly" ? (
                                            <Input
                                                id={row.id}
                                                size="sm"
                                                aria-label={`${row.name}${row.address ? ` · ${row.address}` : ""} · ${quantityLabel}`}
                                                aria-invalid={
                                                    alertMessagesByTarget.has(
                                                        row.targetId,
                                                    ) || undefined
                                                }
                                                aria-describedby={
                                                    rowAlerts.length
                                                        ? `${row.id}-issues`
                                                        : undefined
                                                }
                                                inputMode="decimal"
                                                value={row.quantity}
                                                disabled={disabled}
                                                className={cn(
                                                    inlineInputClassName,
                                                    "w-16 max-w-full",
                                                )}
                                                onFocus={(event) =>
                                                    event.currentTarget.select()
                                                }
                                                onChange={(event) =>
                                                    applyQuantities([
                                                        {
                                                            row,
                                                            quantity:
                                                                event.target
                                                                    .value,
                                                        },
                                                    ])
                                                }
                                            />
                                        ) : (
                                            <span
                                                id={row.id}
                                                tabIndex={-1}
                                                className="num wrap-anywhere font-medium"
                                            >
                                                {row.quantity}
                                            </span>
                                        )}
                                        <span className="num wrap-anywhere text-tiny text-muted-foreground">
                                            {row.limit != null
                                                ? `/ ${row.limit}`
                                                : ""}{" "}
                                            {row.unit}
                                        </span>
                                        {fill ? (
                                            <Button
                                                id={`${row.id}-fill`}
                                                className="h-auto px-1"
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={disabled}
                                                onClick={() =>
                                                    applyQuantities([fill])
                                                }
                                            >
                                                填余量
                                            </Button>
                                        ) : null}
                                    </div>
                                </TableCell>
                                {row.receipt && row.lineIndex !== undefined ? (
                                    <ReceiptQualityCell
                                        line={row.receipt}
                                        itemName={row.name}
                                        disabled={disabled}
                                        messagesByTarget={alertMessagesByTarget}
                                        issueId={
                                            rowAlerts.length
                                                ? `${row.id}-issues`
                                                : undefined
                                        }
                                        onUpdate={(patch, derive) =>
                                            updateReceiptLine(
                                                row.lineIndex!,
                                                patch,
                                                derive,
                                            )
                                        }
                                    />
                                ) : null}
                            </TableRow>
                        )

                        if (rowAlerts.length === 0) {
                            return [mainRow]
                        }

                        return [
                            mainRow,
                            <TableRow
                                key={`${row.id}-risk`}
                                className="hover:bg-transparent"
                            >
                                <TableCell
                                    colSpan={colSpan}
                                    className="pt-0 pb-2 whitespace-normal"
                                >
                                    <div
                                        id={`${row.id}-issues`}
                                        className="flex items-start gap-1.5 rounded-r-md border-l-2 border-l-destructive bg-destructive-soft/50 px-2.5 py-1.5 text-xs text-destructive-soft-foreground"
                                    >
                                        <TriangleAlertIcon
                                            aria-hidden="true"
                                            className="mt-0.5 size-3.5 shrink-0"
                                        />
                                        <span className="wrap-anywhere">
                                            {rowAlerts.join("；")}
                                        </span>
                                    </div>
                                </TableCell>
                            </TableRow>,
                        ]
                    })}
                    {!visible.length ? (
                        <TableRow>
                            <TableCell
                                colSpan={colSpan}
                                className="py-4 text-center text-xs text-muted-foreground"
                            >
                                没有符合条件的明细
                            </TableCell>
                        </TableRow>
                    ) : null}
                </TableBody>
                {showFooter ? (
                    <TableFooter className="border-0 bg-transparent">
                        <TableRow className="border-0 hover:bg-transparent">
                            <TableCell
                                colSpan={colSpan}
                                className="rounded-md bg-surface-sunken whitespace-normal"
                            >
                                <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                    <div className="flex flex-wrap items-baseline gap-x-2 gap-y-0.5">
                                        <span>
                                            整单合计 ·{" "}
                                            <span className="num">
                                                {quantities
                                                    ? `本次 ${quantities.lineCount} 行 · 总数量 ${quantities.total}`
                                                    : `共 ${rows.length} 行`}
                                            </span>
                                        </span>
                                        {isFiltered ? (
                                            <span className="text-tiny text-muted-foreground">
                                                （当前显示{" "}
                                                <span className="num">
                                                    {filtered.length} /{" "}
                                                    {rows.length}
                                                </span>{" "}
                                                项，合计按整单）
                                            </span>
                                        ) : null}
                                    </div>
                                    {showPagination ? (
                                        <div className="flex items-center gap-1">
                                            <Button
                                                id={`${id}-previous`}
                                                type="button"
                                                size="icon-xs"
                                                variant="ghost"
                                                aria-label="上一页"
                                                disabled={currentPage === 0}
                                                onClick={() =>
                                                    setPage(currentPage - 1)
                                                }
                                            >
                                                <ChevronLeftIcon aria-hidden="true" />
                                            </Button>
                                            <span className="num">
                                                {currentPage + 1} / {pageCount}
                                            </span>
                                            <Button
                                                id={`${id}-next`}
                                                type="button"
                                                size="icon-xs"
                                                variant="ghost"
                                                aria-label="下一页"
                                                disabled={
                                                    currentPage + 1 >= pageCount
                                                }
                                                onClick={() =>
                                                    setPage(currentPage + 1)
                                                }
                                            >
                                                <ChevronRightIcon aria-hidden="true" />
                                            </Button>
                                        </div>
                                    ) : null}
                                </div>
                            </TableCell>
                        </TableRow>
                    </TableFooter>
                ) : null}
            </Table>
        </section>
    )
}

function ReceiptQualityCell({
    line,
    itemName,
    disabled,
    messagesByTarget,
    issueId,
    onUpdate,
}: {
    line: ReceiptDraftLine
    itemName: string
    disabled: boolean
    messagesByTarget: ReadonlyMap<string, string[]>
    issueId?: string
    onUpdate: (
        patch: Partial<ReceiptDraftLine>,
        deriveQualified?: boolean,
    ) => void
}) {
    const [expanded, setExpanded] = useState(false)
    const ids = receiptFieldIds(line)
    const normalizedResult =
        QUALITY_LABELS[line.qualityResult] ?? line.qualityResult
    const hasQtyError =
        messagesByTarget.has(ids.qualified) ||
        messagesByTarget.has(ids.rejected)
    const isCleanPassed =
        normalizedResult === "合格" &&
        (line.rejectedQuantity === "0" || line.rejectedQuantity === "") &&
        line.qualifiedQuantity === line.receivedQuantity &&
        !hasQtyError

    return (
        <TableCell className="align-top whitespace-normal">
            <div className="space-y-1.5">
                <OptionCombobox
                    id={ids.result}
                    size="sm"
                    options={QUALITY_RESULT_OPTIONS}
                    value={normalizedResult || null}
                    disabled={disabled}
                    allowClear={false}
                    placeholder="选择质量结果"
                    aria-label={`${itemName} 质量结果`}
                    aria-invalid={messagesByTarget.has(ids.result) || undefined}
                    aria-describedby={issueId}
                    inputClassName="border-input/85 bg-surface-control shadow-none hover:border-primary/55"
                    onValueChange={(value) => {
                        const nextResult = value ?? ""
                        if (nextResult === "合格") {
                            setExpanded(false)
                            onUpdate({
                                qualityResult: nextResult,
                                qualifiedQuantity: line.receivedQuantity,
                                rejectedQuantity: "0",
                            })
                        } else if (nextResult === "不合格") {
                            setExpanded(true)
                            onUpdate({
                                qualityResult: nextResult,
                                qualifiedQuantity: "0",
                                rejectedQuantity: line.receivedQuantity,
                            })
                        } else {
                            setExpanded(true)
                            onUpdate({ qualityResult: nextResult })
                        }
                    }}
                />
                {isCleanPassed && !expanded ? (
                    <div className="flex items-center justify-between gap-2 text-xs text-muted-foreground">
                        <span className="num">
                            合格 {line.qualifiedQuantity} · 不合格 0
                        </span>
                        <Button
                            id={`${ids.result}-edit-qty`}
                            type="button"
                            size="xs"
                            variant="ghost"
                            className="h-auto px-1 text-xs"
                            disabled={disabled}
                            onClick={() => setExpanded(true)}
                        >
                            改数
                        </Button>
                    </div>
                ) : (
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                        <label
                            htmlFor={ids.qualified}
                            className="inline-flex items-center gap-1 text-tiny text-muted-foreground"
                        >
                            <span>合格</span>
                            <Input
                                id={ids.qualified}
                                size="sm"
                                aria-label={`${itemName} 合格数量`}
                                aria-invalid={
                                    messagesByTarget.has(ids.qualified) ||
                                    undefined
                                }
                                aria-describedby={issueId}
                                inputMode="decimal"
                                disabled={disabled}
                                value={line.qualifiedQuantity}
                                className={cn(inlineInputClassName, "w-14")}
                                onFocus={(event) =>
                                    event.currentTarget.select()
                                }
                                onChange={(event) =>
                                    onUpdate({
                                        qualifiedQuantity: event.target.value,
                                    })
                                }
                            />
                        </label>
                        <label
                            htmlFor={ids.rejected}
                            className="inline-flex items-center gap-1 text-tiny text-muted-foreground"
                        >
                            <span>不合格</span>
                            <Input
                                id={ids.rejected}
                                size="sm"
                                aria-label={`${itemName} 不合格数量`}
                                aria-invalid={
                                    messagesByTarget.has(ids.rejected) ||
                                    undefined
                                }
                                aria-describedby={issueId}
                                inputMode="decimal"
                                disabled={disabled}
                                value={line.rejectedQuantity}
                                className={cn(inlineInputClassName, "w-14")}
                                onFocus={(event) =>
                                    event.currentTarget.select()
                                }
                                onChange={(event) =>
                                    onUpdate(
                                        {
                                            rejectedQuantity:
                                                event.target.value,
                                        },
                                        true,
                                    )
                                }
                            />
                        </label>
                    </div>
                )}
                {line.evidenceNote ? (
                    <p className="wrap-anywhere text-xs text-muted-foreground">
                        {line.evidenceNote}
                    </p>
                ) : null}
            </div>
        </TableCell>
    )
}
