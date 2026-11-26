"use client"

import { DeliveryPackingDetails } from "@/features/fulfillment-operations/components/delivery-packing-details"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { StatusBadge } from "@/components/ui/status-badge"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import type { AcceptanceSelectionApi } from "@/features/sales-orders/hooks/use-acceptance-selection"
import {
    compareQty,
    formatOccurredAt,
    isPositiveQty,
    isSinglePiece,
    qtyWithUnit,
    visibleFulfillmentLabel,
    type AcceptanceBatchIssue,
} from "@/features/sales-orders/lib/acceptance-model"
import {
    SKIP_DECISION,
    type AcceptanceBatchDecision,
    type AcceptanceEligibleFact,
} from "@/features/sales-orders/lib/acceptance-types"

const DECISION_LABEL: Record<AcceptanceBatchDecision, string> = {
    PASS: "登记验收",
    SKIP: "暂不登记",
}

/** 小单（1~3 批）正向客户验收批次卡片；短少、拒收或服务不通过走独立履约异常处理单。 */
export function AcceptanceRegisterBatchRow({
    fact,
    selection,
    canPost,
    idPrefix = "sales-orders-acceptance",
    allowSkip = true,
    showLineNo = false,
    issues,
    pulsed = false,
    onReportException,
}: {
    fact: AcceptanceEligibleFact
    selection: AcceptanceSelectionApi
    canPost: boolean
    idPrefix?: string
    allowSkip?: boolean
    showLineNo?: boolean
    issues?: readonly AcceptanceBatchIssue[]
    pulsed?: boolean
    onReportException?: (fact: AcceptanceEligibleFact) => void
}) {
    const draft = selection.selected.get(fact.fulfillmentLineId)
    const singlePiece = isSinglePiece(fact.eligibleQuantity)
    const activeDecision: AcceptanceBatchDecision = draft
        ? "PASS"
        : SKIP_DECISION
    const trackingEntries = (fact.trackingEntries ?? []).filter(
        (entry) => entry.salesOrderLineId === fact.salesOrderLineId,
    )
    const segmentId = toAutomationIdSegment(fact.fulfillmentLineId)
    const rowPrefix = `${idPrefix}-batch-${segmentId}`
    const hasQtyIssue = Boolean(issues?.some((issue) => issue.field === "qty"))
    const canFillFull =
        Boolean(draft) &&
        !singlePiece &&
        compareQty(draft?.qty ?? "0", fact.eligibleQuantity) !== 0
    const hasReleased = isPositiveQty(fact.exceptionReleasedQuantity)

    const handleDecisionClick = (decision: AcceptanceBatchDecision) => {
        if (!canPost) return
        if (decision === SKIP_DECISION) {
            selection.skipFact(fact.fulfillmentLineId)
        } else {
            selection.includeFact(fact)
        }
    }

    return (
        <article
            id={rowPrefix}
            tabIndex={-1}
            className={cn(
                "rounded-lg border border-border/80 bg-card px-4 py-3 outline-none transition-all",
                !draft && "bg-surface-sunken/50 opacity-75",
                issues?.length && "border-destructive/60",
                pulsed && "ring-2 ring-primary/60",
            )}
        >
            <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-1">
                <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-1.5">
                        {showLineNo ? (
                            <span className="num rounded bg-muted px-1.5 py-0.5 text-tiny font-medium text-muted-foreground">
                                明细 {fact.lineNo}
                            </span>
                        ) : null}
                        <h3 className="text-body-compact font-semibold text-foreground wrap-anywhere">
                            {fact.itemSnapshot}
                        </h3>
                        {fact.isReship ? (
                            <StatusBadge tone="info" label="补发" />
                        ) : null}
                    </div>
                    <p className="mt-0.5 flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-muted-foreground">
                        <span className="num font-mono">
                            {visibleFulfillmentLabel(fact)}
                        </span>
                        <span aria-hidden="true">·</span>
                        <span>{formatOccurredAt(fact.occurredAt)}</span>
                        {trackingEntries.map((entry) => (
                            <span
                                key={`${entry.salesOrderLineId}:${entry.carrier ?? ""}:${entry.trackingNo}`}
                                className="inline-flex items-center gap-1"
                            >
                                <span aria-hidden="true">·</span>
                                {entry.carrier ? `${entry.carrier} ` : ""}
                                <span className="num font-mono">
                                    {entry.trackingNo}
                                </span>
                            </span>
                        ))}
                    </p>
                </div>
                <div className="shrink-0 text-right">
                    <span className="num text-xs font-medium text-foreground">
                        待验 {qtyWithUnit(fact.eligibleQuantity, fact.unitName)}
                    </span>
                    {hasReleased ? (
                        <p className="num text-tiny text-muted-foreground">
                            已转售后{" "}
                            {qtyWithUnit(
                                fact.exceptionReleasedQuantity,
                                fact.unitName,
                            )}
                        </p>
                    ) : null}
                </div>
            </div>

            {fact.deliveryId ? (
                <DeliveryPackingDetails
                    deliveryId={fact.deliveryId}
                    fulfillmentLineId={fact.fulfillmentLineId}
                    idPrefix={`acceptance-${segmentId}`}
                />
            ) : null}

            <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2.5">
                <div className="flex flex-wrap items-center gap-2">
                    {allowSkip ? (
                        <div
                            role="radiogroup"
                            aria-label={`${fact.itemSnapshot} 是否纳入本次验收`}
                            className="inline-flex flex-wrap items-center gap-1 rounded-lg bg-surface-sunken p-1"
                        >
                            {(["PASS", SKIP_DECISION] as const).map(
                                (decision) => {
                                    const selected = activeDecision === decision
                                    const controlId =
                                        decision === SKIP_DECISION
                                            ? `${rowPrefix}-skip-option`
                                            : `${rowPrefix}-result-pass`
                                    return (
                                        <button
                                            key={decision}
                                            id={controlId}
                                            type="button"
                                            role="radio"
                                            aria-checked={selected}
                                            disabled={!canPost}
                                            onClick={() =>
                                                handleDecisionClick(decision)
                                            }
                                            className={cn(
                                                "cursor-pointer rounded-md px-2.5 py-1 text-xs font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50",
                                                selected &&
                                                    decision === "PASS" &&
                                                    "bg-card text-primary shadow-xs ring-1 ring-primary/30",
                                                selected &&
                                                    decision ===
                                                        SKIP_DECISION &&
                                                    "bg-card text-muted-foreground shadow-xs ring-1 ring-border",
                                                !selected &&
                                                    "text-muted-foreground hover:bg-card/70 hover:text-foreground",
                                            )}
                                        >
                                            {DECISION_LABEL[decision]}
                                        </button>
                                    )
                                },
                            )}
                        </div>
                    ) : draft ? (
                        <StatusBadge
                            tone="neutral"
                            appearance="quiet"
                            label="已纳入本次登记"
                        />
                    ) : null}
                    {onReportException ? (
                        <Button
                            id={`${rowPrefix}-report-exception`}
                            type="button"
                            variant="ghost"
                            size="xs"
                            className="text-muted-foreground hover:text-warning-soft-foreground"
                            onClick={() => onReportException(fact)}
                        >
                            短少/拒收？登记履约异常
                        </Button>
                    ) : null}
                </div>

                {draft && !singlePiece ? (
                    <div className="flex items-center gap-1.5">
                        <label
                            htmlFor={`${rowPrefix}-qty`}
                            className="text-xs text-muted-foreground"
                        >
                            本次通过
                        </label>
                        <Input
                            id={`${rowPrefix}-qty`}
                            size="sm"
                            className="num w-20 text-right"
                            inputMode="decimal"
                            value={draft.qty}
                            disabled={!canPost}
                            aria-invalid={hasQtyIssue || undefined}
                            onChange={(event) =>
                                selection.updateDraft(fact.fulfillmentLineId, {
                                    qty: event.target.value,
                                })
                            }
                        />
                        <span className="num text-xs text-muted-foreground">
                            /{" "}
                            {qtyWithUnit(fact.eligibleQuantity, fact.unitName)}
                        </span>
                        {canFillFull ? (
                            <Button
                                id={`${rowPrefix}-fill`}
                                type="button"
                                variant="ghost"
                                size="xs"
                                disabled={!canPost}
                                onClick={() =>
                                    selection.updateDraft(
                                        fact.fulfillmentLineId,
                                        {
                                            qty: fact.eligibleQuantity,
                                        },
                                    )
                                }
                            >
                                填满
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </div>

            {!draft ? (
                <p className="mt-2 text-xs text-muted-foreground" role="status">
                    本批暂不登记，提交后仍保留待验状态。
                </p>
            ) : null}

            {issues?.length ? (
                <ul
                    role="alert"
                    className="mt-2 space-y-0.5 text-xs text-destructive"
                >
                    {issues.map((issue) => (
                        <li key={issue.id}>{issue.message}</li>
                    ))}
                </ul>
            ) : null}
        </article>
    )
}
