"use client"

import { DeliveryPackingDetails } from "@/features/fulfillment-operations/components/delivery-packing-details"
import { ReasonTextareaField } from "@/components/business/reason-textarea-field"
import { Button } from "@/components/ui/button"
import { Field, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { RequiredMark } from "@/components/ui/required-mark"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import type { AcceptanceSelectionApi } from "@/features/sales-orders/hooks/use-acceptance-selection"
import {
    ACCEPTANCE_REASON_MAX_BYTES,
    compareQty,
    exceptionQuantityLabel,
    formatOccurredAt,
    hasFilledException,
    isPositiveQty,
    isSinglePiece,
    passQuantity,
    qtyWithUnit,
    resultDecisionsForFact,
    visibleFulfillmentLabel,
    type AcceptanceBatchIssue,
} from "@/features/sales-orders/lib/acceptance-model"
import {
    FACT_ONLY_NOTICE,
    SKIP_DECISION,
    type AcceptanceBatchDecision,
    type AcceptanceEligibleFact,
    type AcceptanceOverallResult,
} from "@/features/sales-orders/lib/acceptance-types"

const DECISION_LABEL: Record<AcceptanceBatchDecision, string> = {
    PASS: "全部通过",
    SHORT: "有短少",
    REJECT: "有拒收",
    SERVICE_FAIL: "服务不通过",
    SKIP: "暂不登记",
}

const EXCEPTION_QUANTITY_UNIT_LABEL: Record<AcceptanceOverallResult, string> = {
    PASS: "通过",
    SHORT: "短少",
    REJECT: "拒收",
    SERVICE_FAIL: "不通过",
}

/** 小单（1~3 批）紧凑验收批次卡片：合并是否纳入与结果切换，异常字段按需展开。 */
export function AcceptanceRegisterBatchRow({
    fact,
    selection,
    canPost,
    idPrefix = "sales-orders-acceptance",
    allowSkip = true,
    showLineNo = false,
    issues,
    pulsed = false,
}: {
    fact: AcceptanceEligibleFact
    selection: AcceptanceSelectionApi
    canPost: boolean
    idPrefix?: string
    allowSkip?: boolean
    showLineNo?: boolean
    issues?: readonly AcceptanceBatchIssue[]
    pulsed?: boolean
}) {
    const draft = selection.selected.get(fact.fulfillmentLineId)
    const singlePiece = isSinglePiece(fact.eligibleQuantity)
    const decisions: AcceptanceBatchDecision[] = allowSkip
        ? [...resultDecisionsForFact(fact), SKIP_DECISION]
        : resultDecisionsForFact(fact)
    const activeDecision: AcceptanceBatchDecision = draft
        ? draft.result
        : SKIP_DECISION
    const passed = draft ? passQuantity(draft) : "0"
    const fullException = Boolean(
        draft &&
        draft.result !== "PASS" &&
        ![...selection.selected.values()].some(
            (entry) =>
                entry.fact.salesOrderLineId === fact.salesOrderLineId &&
                isPositiveQty(passQuantity(entry)),
        ),
    )
    const showExceptionNotice = Boolean(draft && hasFilledException(draft))
    const isSevere =
        draft?.result === "REJECT" || draft?.result === "SERVICE_FAIL"
    const trackingEntries = (fact.trackingEntries ?? []).filter(
        (entry) => entry.salesOrderLineId === fact.salesOrderLineId,
    )
    const segmentId = toAutomationIdSegment(fact.fulfillmentLineId)
    const rowPrefix = `${idPrefix}-batch-${segmentId}`
    const hasFieldIssue = (field: "qty" | "exc" | "reason") =>
        Boolean(issues?.some((issue) => issue.field === field))
    const canFillFull =
        Boolean(draft) &&
        !singlePiece &&
        compareQty(draft?.qty ?? "0", fact.eligibleQuantity) !== 0

    const handleDecisionClick = (decision: AcceptanceBatchDecision) => {
        if (!canPost) return
        if (decision === SKIP_DECISION) {
            selection.skipFact(fact.fulfillmentLineId)
        } else {
            selection.selectResult(fact, decision)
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
                <div
                    role="radiogroup"
                    aria-label={`${fact.itemSnapshot} 本批验收结果`}
                    className="inline-flex flex-wrap items-center gap-1 rounded-lg bg-surface-sunken p-1"
                >
                    {decisions.map((decision) => {
                        const selected = activeDecision === decision
                        const controlId =
                            decision === SKIP_DECISION
                                ? `${rowPrefix}-skip-option`
                                : `${rowPrefix}-result-${toAutomationIdSegment(decision)}`
                        return (
                            <button
                                key={decision}
                                id={controlId}
                                type="button"
                                role="radio"
                                aria-checked={selected}
                                disabled={!canPost}
                                onClick={() => handleDecisionClick(decision)}
                                className={cn(
                                    "cursor-pointer rounded-md px-2.5 py-1 text-xs font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50",
                                    selected &&
                                        decision === "PASS" &&
                                        "bg-card text-primary shadow-xs ring-1 ring-primary/30",
                                    selected &&
                                        decision === "SHORT" &&
                                        "bg-warning-soft text-warning-soft-foreground shadow-xs ring-1 ring-warning-border",
                                    selected &&
                                        (decision === "REJECT" ||
                                            decision === "SERVICE_FAIL") &&
                                        "bg-destructive-soft text-destructive-soft-foreground shadow-xs ring-1 ring-destructive-border",
                                    selected &&
                                        decision === SKIP_DECISION &&
                                        "bg-card text-muted-foreground shadow-xs ring-1 ring-border",
                                    !selected &&
                                        "text-muted-foreground hover:bg-card/70 hover:text-foreground",
                                )}
                            >
                                {DECISION_LABEL[decision]}
                            </button>
                        )
                    })}
                </div>

                {draft && !singlePiece ? (
                    <div className="flex items-center gap-1.5">
                        <label
                            htmlFor={`${rowPrefix}-qty`}
                            className="text-xs text-muted-foreground"
                        >
                            本次验收
                        </label>
                        <Input
                            id={`${rowPrefix}-qty`}
                            size="sm"
                            className="num w-20 text-right"
                            inputMode="decimal"
                            value={draft.qty}
                            disabled={!canPost}
                            aria-invalid={hasFieldIssue("qty") || undefined}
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

            {draft && draft.result !== "PASS" ? (
                <div
                    className={cn(
                        "mt-3 space-y-2.5 rounded-r-md border-l-2 px-3 py-2.5",
                        isSevere
                            ? "border-l-destructive bg-destructive-soft/40"
                            : "border-l-warning bg-warning-soft/45",
                    )}
                >
                    {!(singlePiece && fullException) ? (
                        <>
                            <div
                                className={cn(
                                    "grid min-w-0 gap-2.5",
                                    !singlePiece &&
                                        "sm:grid-cols-[7.5rem_minmax(0,1fr)]",
                                )}
                            >
                                {!singlePiece ? (
                                    <Field className="min-w-0 gap-1">
                                        <FieldLabel
                                            htmlFor={`${rowPrefix}-exception-qty`}
                                        >
                                            {exceptionQuantityLabel(
                                                draft.result,
                                            )}
                                            <RequiredMark />
                                        </FieldLabel>
                                        <Input
                                            id={`${rowPrefix}-exception-qty`}
                                            size="sm"
                                            className="num text-right"
                                            inputMode="decimal"
                                            value={draft.exceptionQty}
                                            disabled={!canPost}
                                            aria-invalid={
                                                hasFieldIssue("exc") ||
                                                undefined
                                            }
                                            onChange={(event) =>
                                                selection.updateDraft(
                                                    fact.fulfillmentLineId,
                                                    {
                                                        exceptionQty:
                                                            event.target.value,
                                                    },
                                                )
                                            }
                                        />
                                    </Field>
                                ) : null}
                                <ReasonTextareaField
                                    id={`${rowPrefix}-reason`}
                                    mode="utf8-bytes"
                                    max={ACCEPTANCE_REASON_MAX_BYTES}
                                    label="客户反馈"
                                    rows={2}
                                    required
                                    disabled={!canPost}
                                    invalid={hasFieldIssue("reason")}
                                    value={draft.reason}
                                    placeholder={
                                        draft.result === "SERVICE_FAIL"
                                            ? "说明服务不通过情况（必填）"
                                            : "说明短少或拒收情况（必填）"
                                    }
                                    onChange={(reason) =>
                                        selection.updateDraft(
                                            fact.fulfillmentLineId,
                                            { reason },
                                        )
                                    }
                                />
                            </div>
                            <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                                <span
                                    className="num font-medium text-foreground"
                                    role="status"
                                >
                                    通过 {qtyWithUnit(passed, fact.unitName)} ·{" "}
                                    {
                                        EXCEPTION_QUANTITY_UNIT_LABEL[
                                            draft.result
                                        ]
                                    }{" "}
                                    {qtyWithUnit(
                                        draft.exceptionQty,
                                        fact.unitName,
                                    )}
                                </span>
                                {showExceptionNotice && !fullException ? (
                                    <span className="text-warning-soft-foreground">
                                        {FACT_ONLY_NOTICE}
                                    </span>
                                ) : null}
                            </div>
                        </>
                    ) : null}

                    {fullException ? (
                        <div
                            role="alert"
                            className={cn(
                                "space-y-1.5",
                                !singlePiece &&
                                    "border-t border-warning-border/60 pt-2",
                            )}
                        >
                            <p className="text-xs font-semibold text-warning-soft-foreground">
                                本明细当前通过数量为 0，暂不能登记验收
                            </p>
                            <p className="text-xs text-warning-soft-foreground">
                                {singlePiece
                                    ? "单件商品若全部短少、拒收或服务不通过，当前页面不支持登记 0 通过验收，请另开退货或拒收处理单。"
                                    : "请调小异常数量（保留部分通过数量）；若整单明细全额异常，请暂不登记对应批次并另开异常处理单。"}
                            </p>
                            {allowSkip ? (
                                <Button
                                    id={`${rowPrefix}-skip`}
                                    type="button"
                                    variant="outline"
                                    size="xs"
                                    disabled={!canPost}
                                    onClick={() =>
                                        selection.skipFact(
                                            fact.fulfillmentLineId,
                                        )
                                    }
                                >
                                    暂不登记本批
                                </Button>
                            ) : null}
                        </div>
                    ) : null}
                </div>
            ) : null}

            {issues?.some(
                (issue) => !(fullException && issue.field === "line"),
            ) ? (
                <ul
                    role="alert"
                    className="mt-2 space-y-0.5 text-xs text-destructive"
                >
                    {issues
                        .filter(
                            (issue) =>
                                !(fullException && issue.field === "line"),
                        )
                        .map((issue) => (
                            <li key={issue.id}>{issue.message}</li>
                        ))}
                </ul>
            ) : null}
        </article>
    )
}
