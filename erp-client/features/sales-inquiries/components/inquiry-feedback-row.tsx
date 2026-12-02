"use client"

import * as React from "react"
import { AlertCircleIcon } from "lucide-react"
import { MoneyValue, QuantityValue, RateValue } from "@/components/business"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { RequiredMark } from "@/components/ui/required-mark"
import { TableCell, TableRow } from "@/components/ui/table"
import { Textarea } from "@/components/ui/textarea"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    compareDecimal,
    multiplyFixed,
    subtractFixed,
} from "@/lib/fixed-decimal"
import { cn } from "@/lib/utils"
import {
    changeFeedbackConclusion,
    feedbackFieldTarget,
    groupFeedbackIssuesByTarget,
    newFeedbackPrice,
    type FeedbackIssue,
    type FeedbackTerms,
} from "../lib/feedback-editing"
import { inquiryDateInput } from "../lib/format"
import type { InternalQuote } from "../lib/internal-quotes"
import type { InquiryFeedbackLine, InquiryLine, InquiryPrice } from "../types"
import { InquiryFeedbackConclusionCell } from "./inquiry-feedback-conclusion-cell"
import { InquiryFeedbackDemand } from "./inquiry-feedback-demand"
import { InquiryProductImage } from "./inquiry-product-image"
import { InquiryQuoteHint } from "./inquiry-quote-hint"
import { InquiryTaxRateInput } from "./inquiry-tax-rate-input"

export type FeedbackNavColumn =
    | "available-quantity"
    | "gross-price"
    | "tax-rate"

const workbenchNumberInput =
    "min-w-0 border-transparent bg-surface-sunken shadow-none hover:bg-card focus-visible:bg-card"

function computeShortage(
    availableQuantity: string,
    demand: InquiryLine,
): string | null {
    if (!availableQuantity.trim()) return null
    try {
        const qty = compareDecimal(
            availableQuantity,
            "0",
            demand.quantity_scale,
        )
        const wanted = compareDecimal(
            availableQuantity,
            demand.quantity,
            demand.quantity_scale,
        )
        if (qty <= 0 || wanted >= 0) return null
        return subtractFixed(demand.quantity, availableQuantity, {
            maxScale: demand.quantity_scale,
            outputScale: demand.quantity_scale,
        })
    } catch {
        return null
    }
}

function missingFieldCueLabel(
    value: InquiryFeedbackLine,
    field: string,
): string {
    const target = feedbackFieldTarget(value, field)
    switch (target) {
        case "conclusion":
            return "待选结论"
        case "available-quantity":
            return "待填可供数"
        case "gross-price":
            return "待填单价"
        case "tax-rate":
            return "待填税率"
        case "public-note":
            return value.conclusion === "unavailable"
                ? "待填不可供原因"
                : "待填缺货原因"
        default:
            return "待完善"
    }
}

export type InquiryFeedbackRowProps = {
    rowPrefix: string
    readOnly: boolean
    compact: boolean
    taxVisible: boolean
    columnCount: number
    feedbackRound: number
    disabled: boolean
    checked: boolean
    highlighted: boolean
    validationRequest: number
    value: InquiryFeedbackLine
    line: InquiryLine
    issues: readonly FeedbackIssue[]
    subtotal: string | null
    unit: string
    assetId?: string
    skuPending: boolean
    skuFailed: boolean
    lineQuotes: InternalQuote[]
    quotesPending: boolean
    quotesFailed: boolean
    touched: readonly string[]
    defaultTerms: Partial<FeedbackTerms>
    onLineChange: (value: InquiryFeedbackLine) => void
    onMarkTouched: (lineId: string, field: string) => void
    onClearLineTouched: (lineId: string) => void
    onToggleCheck: (lineId: string, checked: boolean, shiftKey: boolean) => void
    onFocusIssue: (value: InquiryFeedbackLine, field: string) => void
    onOpenInternalQuote?: (lineId: string) => void
    onVerticalNavigate: (
        lineId: string,
        column: FeedbackNavColumn,
        direction: 1 | -1,
    ) => void
}

export const InquiryFeedbackRow = React.memo(function InquiryFeedbackRow({
    rowPrefix,
    readOnly,
    compact,
    taxVisible,
    columnCount,
    feedbackRound,
    disabled,
    checked,
    highlighted,
    validationRequest,
    value,
    line,
    issues,
    subtotal,
    unit,
    assetId,
    skuPending,
    skuFailed,
    lineQuotes,
    quotesPending,
    quotesFailed,
    touched,
    defaultTerms,
    onLineChange,
    onMarkTouched,
    onClearLineTouched,
    onToggleCheck,
    onFocusIssue,
    onOpenInternalQuote,
    onVerticalNavigate,
}: InquiryFeedbackRowProps) {
    const shiftHeldRef = React.useRef(false)
    const prefix = `${rowPrefix}-line-${toAutomationIdSegment(line.line_id)}`
    const price = value.prices[0]
    const unavailable = value.conclusion === "unavailable"
    const partial = value.conclusion === "partially_available"
    const hasIssues = !readOnly && issues.length > 0
    const showAttentionTint =
        hasIssues && (value.conclusion !== "pending" || validationRequest > 0)
    const shortage = partial
        ? computeShortage(value.available_quantity, line)
        : null
    const hasReasonRow = readOnly
        ? Boolean(value.public_note.trim())
        : partial || unavailable

    const updatePrice = (patch: Partial<InquiryPrice>) => {
        const next = price ?? newFeedbackPrice(defaultTerms)
        onLineChange({
            ...value,
            prices: [{ ...next, ...patch }],
        })
    }

    const specLine = [
        line.specification && line.specification !== "无规格"
            ? line.specification
            : null,
        `SKU ${line.sku_code}`,
    ]
        .filter(Boolean)
        .join(" · ")
    const dueDate = inquiryDateInput(line.delivery_due_at) || "未设置"

    const fieldIssues = readOnly
        ? {}
        : groupFeedbackIssuesByTarget(value, issues)
    const isFieldTouched = (field: string) =>
        validationRequest > 0 || touched.includes(field)
    const conclusionError =
        validationRequest > 0 ||
        (unavailable && Boolean(fieldIssues.conclusion))
            ? fieldIssues.conclusion
            : undefined
    const quantityError = isFieldTouched("available-quantity")
        ? fieldIssues["available-quantity"]
        : undefined
    const noteError = isFieldTouched("public-note")
        ? fieldIssues["public-note"]
        : undefined
    const priceError =
        isFieldTouched("gross-price") ||
        (price?.unit_price_gross != null && Boolean(fieldIssues["gross-price"]))
            ? fieldIssues["gross-price"]
            : undefined
    const taxError =
        isFieldTouched("tax-rate") ||
        (price?.tax_rate != null && Boolean(fieldIssues["tax-rate"]))
            ? fieldIssues["tax-rate"]
            : undefined

    const rowSurfaceClass = unavailable
        ? "bg-surface-sunken/35 hover:bg-surface-sunken/50"
        : showAttentionTint
          ? "bg-warning-soft/20 hover:bg-warning-soft/30"
          : undefined

    const handleNavKeyDown = (
        event: React.KeyboardEvent<HTMLInputElement>,
        column: FeedbackNavColumn,
    ) => {
        if (
            event.nativeEvent.isComposing ||
            event.altKey ||
            event.ctrlKey ||
            event.metaKey ||
            event.shiftKey
        ) {
            return
        }
        if (event.key === "Enter" || event.key === "ArrowDown") {
            event.preventDefault()
            onVerticalNavigate(line.line_id, column, 1)
        } else if (event.key === "ArrowUp") {
            event.preventDefault()
            onVerticalNavigate(line.line_id, column, -1)
        }
    }

    return (
        <>
            <TableRow
                id={!readOnly ? prefix : undefined}
                tabIndex={!readOnly ? -1 : undefined}
                className={cn(
                    "[&>td]:align-top",
                    compact
                        ? hasReasonRow
                            ? "border-b-0 [&>td]:pt-1.5 [&>td]:pb-1"
                            : "[&>td]:py-1.5"
                        : hasReasonRow
                          ? "border-b-0 [&>td]:pt-3.5 [&>td]:pb-2"
                          : "[&>td]:py-3.5",
                    rowSurfaceClass,
                    highlighted &&
                        "bg-info-soft/25 ring-1 ring-info-border ring-inset motion-safe:animate-pulse",
                )}
            >
                {!readOnly && (
                    <TableCell data-align="center">
                        <NativeCheckbox
                            id={`${prefix}-batch-select`}
                            aria-label={`勾选${line.product_name}用于批量操作`}
                            checked={checked}
                            disabled={disabled}
                            onMouseDown={(event) => {
                                shiftHeldRef.current = event.shiftKey
                            }}
                            onKeyDown={(event) => {
                                shiftHeldRef.current = event.shiftKey
                            }}
                            onCheckedChange={(nextChecked) => {
                                const shift = shiftHeldRef.current
                                shiftHeldRef.current = false
                                onToggleCheck(
                                    line.line_id,
                                    Boolean(nextChecked),
                                    shift,
                                )
                            }}
                        />
                    </TableCell>
                )}

                <TableCell className="whitespace-normal">
                    <div className="flex items-start gap-2.5">
                        {!compact && (
                            <InquiryProductImage
                                idPrefix={`${prefix}-image`}
                                size="sm"
                                label={line.product_name}
                                assetId={assetId}
                                pending={skuPending}
                                lookupFailed={skuFailed}
                            />
                        )}
                        <div className="min-w-0 flex-1 space-y-1">
                            <p
                                className={cn(
                                    "line-clamp-2 font-medium wrap-anywhere",
                                    unavailable
                                        ? "text-muted-foreground"
                                        : "text-foreground",
                                )}
                                title={line.product_name}
                            >
                                {line.product_name}
                            </p>
                            <p
                                className="num truncate text-xs text-muted-foreground"
                                title={specLine}
                            >
                                {specLine}
                            </p>
                            {readOnly && (
                                <div className="flex flex-wrap items-center gap-x-2 gap-y-1 pt-0.5">
                                    <span className="num text-xs text-muted-foreground">
                                        交期 {dueDate}
                                    </span>
                                    <InquiryFeedbackDemand
                                        line={line}
                                        unit={unit}
                                        idPrefix={prefix}
                                        appearance="badge"
                                    />
                                </div>
                            )}
                        </div>
                    </div>
                </TableCell>

                <TableCell
                    className={cn(
                        "whitespace-normal",
                        !compact && "border-l border-border/50",
                    )}
                >
                    <InquiryFeedbackConclusionCell
                        compact={compact}
                        readOnly={readOnly}
                        prefix={prefix}
                        value={value}
                        line={line}
                        disabled={disabled}
                        conclusionError={conclusionError}
                        onChangeConclusion={(conclusion) => {
                            onClearLineTouched(line.line_id)
                            onLineChange(
                                changeFeedbackConclusion(
                                    value,
                                    line,
                                    conclusion,
                                    defaultTerms,
                                ),
                            )
                            if (conclusion === "partially_available") {
                                requestAnimationFrame(() =>
                                    document
                                        .getElementById(
                                            `${prefix}-available-quantity`,
                                        )
                                        ?.focus(),
                                )
                            } else if (conclusion === "unavailable") {
                                requestAnimationFrame(() =>
                                    document
                                        .getElementById(`${prefix}-public-note`)
                                        ?.focus(),
                                )
                            }
                        }}
                    />
                </TableCell>

                <TableCell
                    data-align="end"
                    className="whitespace-normal text-right"
                >
                    {readOnly ? (
                        <div className="flex min-h-control-sm items-center justify-end">
                            {value.conclusion === "available" ? (
                                <QuantityValue
                                    value={value.available_quantity}
                                    unit={unit}
                                    className="font-medium text-foreground"
                                />
                            ) : (
                                <span className="num inline-flex items-baseline gap-1">
                                    <span
                                        className={cn(
                                            "font-medium",
                                            unavailable
                                                ? "text-muted-foreground"
                                                : "text-foreground",
                                        )}
                                    >
                                        {value.available_quantity}
                                    </span>
                                    <span className="text-muted-foreground/50">
                                        /
                                    </span>
                                    <QuantityValue
                                        value={line.quantity}
                                        unit={unit}
                                        className="text-muted-foreground"
                                    />
                                </span>
                            )}
                        </div>
                    ) : partial ? (
                        <div className="space-y-1">
                            <div className="flex items-center justify-end gap-1.5">
                                <Input
                                    id={`${prefix}-available-quantity`}
                                    size="sm"
                                    disabled={disabled}
                                    className={cn(
                                        "num flex-1 text-right",
                                        compact
                                            ? workbenchNumberInput
                                            : "min-w-16",
                                        !value.available_quantity.trim() &&
                                            !quantityError &&
                                            "ring-1 ring-warning/60",
                                    )}
                                    aria-label={`${line.product_name}可供数量`}
                                    aria-invalid={
                                        Boolean(quantityError) || undefined
                                    }
                                    aria-describedby={
                                        quantityError
                                            ? `${prefix}-available-quantity-error`
                                            : undefined
                                    }
                                    inputMode="decimal"
                                    placeholder={`< ${line.quantity}`}
                                    value={value.available_quantity}
                                    onBlur={() =>
                                        onMarkTouched(
                                            line.line_id,
                                            "available-quantity",
                                        )
                                    }
                                    onKeyDown={(event) =>
                                        handleNavKeyDown(
                                            event,
                                            "available-quantity",
                                        )
                                    }
                                    onChange={(event) =>
                                        onLineChange({
                                            ...value,
                                            available_quantity:
                                                event.target.value,
                                        })
                                    }
                                />
                                {unit ? (
                                    <span className="shrink-0 text-xs text-muted-foreground">
                                        {unit}
                                    </span>
                                ) : null}
                            </div>
                            {quantityError ? (
                                <div className="space-y-1 text-right">
                                    <p
                                        id={`${prefix}-available-quantity-error`}
                                        className="text-xs text-destructive"
                                    >
                                        {quantityError}
                                    </p>
                                    {(() => {
                                        try {
                                            return (
                                                compareDecimal(
                                                    value.available_quantity.trim(),
                                                    line.quantity,
                                                    line.quantity_scale,
                                                ) >= 0
                                            )
                                        } catch {
                                            return false
                                        }
                                    })() && (
                                        <Button
                                            id={`${prefix}-switch-available`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            disabled={disabled}
                                            className="h-5 px-1.5 text-xs text-primary"
                                            onClick={() => {
                                                onClearLineTouched(line.line_id)
                                                onLineChange(
                                                    changeFeedbackConclusion(
                                                        value,
                                                        line,
                                                        "available",
                                                        defaultTerms,
                                                    ),
                                                )
                                            }}
                                        >
                                            改为全量可供
                                        </Button>
                                    )}
                                </div>
                            ) : shortage !== null ? (
                                <p className="num text-right text-xs text-warning-soft-foreground">
                                    需求 {line.quantity} · 缺 {shortage}
                                </p>
                            ) : (
                                <p className="num text-right text-xs text-muted-foreground">
                                    需求 {line.quantity}
                                    {unit ? ` ${unit}` : ""}
                                </p>
                            )}
                        </div>
                    ) : unavailable ? (
                        <div className="flex min-h-control-sm items-center justify-end">
                            <span className="num text-muted-foreground/75">
                                0 / {line.quantity}
                                {unit ? ` ${unit}` : ""}
                            </span>
                        </div>
                    ) : (
                        <div className="flex min-h-control-sm items-center justify-end">
                            <QuantityValue
                                value={line.quantity}
                                unit={unit}
                                className={cn(
                                    "font-medium",
                                    value.conclusion === "pending"
                                        ? "text-muted-foreground"
                                        : "text-foreground",
                                )}
                            />
                        </div>
                    )}
                </TableCell>

                <TableCell
                    data-align="end"
                    className="whitespace-normal text-right"
                >
                    {readOnly ? (
                        <div className="flex min-h-control-sm items-center justify-end">
                            {!unavailable && price?.unit_price_gross != null ? (
                                <MoneyValue
                                    value={price.unit_price_gross}
                                    display="exact"
                                    showHint={false}
                                />
                            ) : (
                                <span className="text-muted-foreground">—</span>
                            )}
                        </div>
                    ) : unavailable ? (
                        <div className="space-y-1">
                            <span className="flex h-control-sm items-center justify-end text-muted-foreground/70">
                                —
                            </span>
                            {onOpenInternalQuote && (
                                <InquiryQuoteHint
                                    id={`${prefix}-internal-quotes`}
                                    quotes={lineQuotes}
                                    line={line}
                                    round={feedbackRound}
                                    pending={quotesPending}
                                    failed={quotesFailed}
                                    disabled={disabled}
                                    unavailable
                                    onOpenQuotes={() =>
                                        onOpenInternalQuote(line.line_id)
                                    }
                                />
                            )}
                        </div>
                    ) : (
                        <div className="space-y-1">
                            <div className="relative">
                                <span
                                    aria-hidden="true"
                                    className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-xs text-muted-foreground/70"
                                >
                                    ¥
                                </span>
                                <Input
                                    id={`${prefix}-gross-price`}
                                    size="sm"
                                    disabled={disabled}
                                    className={cn(
                                        "num pl-6 text-right",
                                        compact && workbenchNumberInput,
                                    )}
                                    aria-label={`${line.product_name}含税供给单价`}
                                    aria-invalid={
                                        Boolean(priceError) || undefined
                                    }
                                    aria-describedby={
                                        priceError
                                            ? `${prefix}-gross-price-error`
                                            : undefined
                                    }
                                    inputMode="decimal"
                                    placeholder="填写单价"
                                    value={price?.unit_price_gross ?? ""}
                                    onBlur={() =>
                                        onMarkTouched(
                                            line.line_id,
                                            "gross-price",
                                        )
                                    }
                                    onKeyDown={(event) =>
                                        handleNavKeyDown(event, "gross-price")
                                    }
                                    onChange={(event) =>
                                        updatePrice({
                                            unit_price_gross:
                                                event.target.value.replaceAll(
                                                    "¥",
                                                    "",
                                                ) || null,
                                        })
                                    }
                                />
                            </div>
                            {priceError ? (
                                <p
                                    id={`${prefix}-gross-price-error`}
                                    className="text-right text-xs text-destructive"
                                >
                                    {priceError}
                                </p>
                            ) : null}
                            {onOpenInternalQuote && (
                                <InquiryQuoteHint
                                    id={`${prefix}-internal-quotes`}
                                    quotes={lineQuotes}
                                    line={line}
                                    round={feedbackRound}
                                    price={price?.unit_price_gross}
                                    tax={price?.tax_rate}
                                    pending={quotesPending}
                                    failed={quotesFailed}
                                    disabled={disabled}
                                    onOpenQuotes={() =>
                                        onOpenInternalQuote(line.line_id)
                                    }
                                />
                            )}
                        </div>
                    )}
                </TableCell>

                {taxVisible && (
                    <TableCell
                        data-align="end"
                        className="whitespace-normal text-right"
                    >
                        {readOnly ? (
                            <div className="flex min-h-control-sm items-center justify-end">
                                {!unavailable && price?.tax_rate != null ? (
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
                                    <span className="text-muted-foreground">
                                        —
                                    </span>
                                )}
                            </div>
                        ) : unavailable ? (
                            <span className="flex h-control-sm items-center justify-end text-muted-foreground/70">
                                —
                            </span>
                        ) : (
                            <div className="space-y-1">
                                <InquiryTaxRateInput
                                    id={`${prefix}-tax-rate`}
                                    className={cn(
                                        "h-control-sm num text-right",
                                        compact && workbenchNumberInput,
                                    )}
                                    disabled={disabled}
                                    aria-label={`${line.product_name}税率（%）`}
                                    aria-invalid={
                                        Boolean(taxError) || undefined
                                    }
                                    aria-describedby={
                                        taxError
                                            ? `${prefix}-tax-rate-error`
                                            : undefined
                                    }
                                    placeholder="如 13"
                                    title="输入 13 表示 13%，最多 4 位小数"
                                    value={price?.tax_rate ?? ""}
                                    onBlur={() =>
                                        onMarkTouched(line.line_id, "tax-rate")
                                    }
                                    onKeyDown={(event) =>
                                        handleNavKeyDown(event, "tax-rate")
                                    }
                                    onValueChange={(rate) =>
                                        updatePrice({
                                            tax_rate: rate || null,
                                        })
                                    }
                                />
                                {taxError ? (
                                    <p
                                        id={`${prefix}-tax-rate-error`}
                                        className="text-right text-xs text-destructive"
                                    >
                                        {taxError}
                                    </p>
                                ) : null}
                            </div>
                        )}
                    </TableCell>
                )}

                {!readOnly && (
                    <TableCell className="whitespace-normal">
                        <div className="flex min-h-control-sm flex-wrap items-center gap-1">
                            <span className="num text-xs text-muted-foreground">
                                {dueDate}
                            </span>
                            <InquiryFeedbackDemand
                                line={line}
                                unit={unit}
                                idPrefix={prefix}
                            />
                        </div>
                    </TableCell>
                )}

                <TableCell
                    data-align="end"
                    className="whitespace-normal text-right"
                >
                    <div className="flex min-h-control-sm flex-col items-end justify-center gap-1">
                        {subtotal !== null ? (
                            <MoneyValue
                                value={subtotal}
                                display="exact"
                                showHint={false}
                            />
                        ) : !hasIssues ? (
                            <span className="text-muted-foreground/60">—</span>
                        ) : null}
                        {hasIssues ? (
                            <button
                                id={`${prefix}-issue-trigger`}
                                type="button"
                                aria-label={`${line.product_name}尚有待完善项：${issues.map((issue) => issue.message).join("；")}，点击定位`}
                                title={`待完善：${issues.map((issue) => issue.message).join("；")}（点击定位）`}
                                className="inline-flex max-w-full cursor-pointer items-center gap-1 rounded-md bg-warning-soft px-1.5 py-0.5 text-xs font-medium text-warning-soft-foreground transition-colors hover:bg-warning-soft/80 focus-visible:outline-2 focus-visible:outline-primary"
                                onClick={() =>
                                    onFocusIssue(value, issues[0].field)
                                }
                            >
                                <AlertCircleIcon
                                    aria-hidden="true"
                                    className="size-3 shrink-0"
                                />
                                <span className="truncate">
                                    {missingFieldCueLabel(
                                        value,
                                        issues[0].field,
                                    )}
                                </span>
                            </button>
                        ) : null}
                    </div>
                </TableCell>
            </TableRow>

            {hasReasonRow ? (
                <TableRow
                    className={cn(
                        "hover:bg-transparent",
                        rowSurfaceClass,
                        highlighted && "bg-info-soft/25",
                    )}
                >
                    <TableCell
                        className={cn(
                            "h-auto pt-0",
                            compact ? "pb-1.5" : "pb-3.5",
                        )}
                    />
                    <TableCell
                        colSpan={columnCount - 1}
                        className={cn(
                            "h-auto whitespace-normal",
                            compact ? "pt-0 pb-1.5" : "pt-0.5 pb-3.5",
                            !compact && "border-l border-border/50",
                        )}
                    >
                        {readOnly ? (
                            <div className="flex items-baseline gap-2 border-l-2 border-border pl-2.5 text-xs text-muted-foreground">
                                <span className="shrink-0 font-medium text-foreground/75">
                                    {unavailable
                                        ? "不可供原因"
                                        : partial
                                          ? "缺货原因"
                                          : "采购说明"}
                                </span>
                                <span className="min-w-0 flex-1 whitespace-pre-wrap wrap-anywhere">
                                    {value.public_note}
                                </span>
                            </div>
                        ) : (
                            <div
                                className={cn(
                                    "flex flex-wrap items-start gap-x-3 border-l-2 pl-3",
                                    compact ? "gap-y-1" : "gap-y-1.5",
                                    partial
                                        ? "border-warning/80"
                                        : "border-muted-foreground/45",
                                )}
                            >
                                <div
                                    className={cn(
                                        "flex shrink-0 items-center gap-1.5",
                                        compact ? "h-7" : "h-control-sm",
                                    )}
                                >
                                    <Label
                                        htmlFor={`${prefix}-public-note`}
                                        className="text-xs font-medium text-foreground/80"
                                    >
                                        {unavailable
                                            ? "不可供原因"
                                            : "缺货原因"}
                                        <RequiredMark />
                                    </Label>
                                    {!compact && (
                                        <span className="rounded-sm bg-muted/85 px-1.5 py-0.5 text-tiny text-muted-foreground">
                                            销售可见
                                        </span>
                                    )}
                                </div>
                                <div className="min-w-56 flex-1 space-y-1">
                                    <Textarea
                                        id={`${prefix}-public-note`}
                                        rows={1}
                                        disabled={disabled}
                                        value={value.public_note}
                                        aria-required="true"
                                        aria-invalid={
                                            Boolean(noteError) || undefined
                                        }
                                        aria-describedby={
                                            noteError
                                                ? `${prefix}-public-note-error`
                                                : undefined
                                        }
                                        placeholder={
                                            unavailable
                                                ? "说明无法供应的原因（如：停产、暂无货源），提交后销售可见"
                                                : "说明缺货原因与补货计划（如：厂方库存不足，预计下周补齐），提交后销售可见"
                                        }
                                        className={cn(
                                            "text-body-compact",
                                            compact
                                                ? cn(
                                                      "min-h-7 px-2 py-0.5",
                                                      workbenchNumberInput,
                                                  )
                                                : "min-h-control-sm px-2.5 py-1",
                                        )}
                                        onBlur={() =>
                                            onMarkTouched(
                                                line.line_id,
                                                "public-note",
                                            )
                                        }
                                        onChange={(event) =>
                                            onLineChange({
                                                ...value,
                                                public_note: event.target.value,
                                            })
                                        }
                                    />
                                    {noteError ? (
                                        <p
                                            id={`${prefix}-public-note-error`}
                                            className="text-xs text-destructive"
                                        >
                                            {noteError}
                                        </p>
                                    ) : null}
                                </div>
                            </div>
                        )}
                    </TableCell>
                </TableRow>
            ) : null}
        </>
    )
})
