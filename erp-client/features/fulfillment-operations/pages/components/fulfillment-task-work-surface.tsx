"use client"

import * as React from "react"
import { flushSync } from "react-dom"
import {
    WorkspaceTaskFooter,
    type ValidationIssue,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { compareDecimal } from "@/lib/fixed-decimal"
import {
    FulfillmentDraftForm,
    FulfillmentDraftReadOnly,
} from "../../components/forms/fulfillment-draft-form"
import { packingIssues } from "../../lib/delivery-packing"
import { OPERATION_ACTION_LABEL, type FulfillmentDraft } from "../../types"
import { useFulfillmentFieldLocation } from "../hooks/use-fulfillment-field-location"
import {
    FulfillmentBatchTable,
    type FulfillmentBatchTableHandle,
} from "./fulfillment-batch-table"
import {
    FulfillmentPackingTable,
    type FulfillmentPackingTableHandle,
} from "./fulfillment-packing-table"
import { FulfillmentTaskFields } from "./fulfillment-task-fields"
import {
    FulfillmentBatchSummary,
    FulfillmentRiskStrip,
    FulfillmentSourceContext,
    FulfillmentTaskKpis,
    type FulfillmentTaskContext,
} from "./fulfillment-task-overview"
import { fulfillmentBatchQuantities } from "./fulfillment-task-quantities"
import type { FulfillmentWorkSurfaceProps } from "./fulfillment-work-surface"

export function FulfillmentTaskWorkSurface({
    operation,
    draft,
    taskContext: task,
    actionError,
    validationIssues,
    saveMessage,
    canExecute,
    canPost,
    formalPending,
    savePending,
    supportsSave,
    dirty,
    readOnlyNote,
    currentUrl,
    headingRef,
    resultUnknown,
    recovery,
    onDraftChange,
    onDiscard,
    onSave,
    onConfirm,
}: FulfillmentWorkSurfaceProps & { taskContext: FulfillmentTaskContext }) {
    const table = React.useRef<FulfillmentBatchTableHandle>(null)
    const packingTableRef = React.useRef<FulfillmentPackingTableHandle>(null)
    const { deliveryRef, locateIssue } = useFulfillmentFieldLocation()
    const [undoStack, setUndoStack] = React.useState<FulfillmentDraft[]>([])
    const highlight = React.useRef<{ timer: number; element: HTMLElement }>(
        null,
    )
    const isDelivery =
        draft.type === "WAREHOUSE_SHIP" || draft.type === "SUPPLIER_DIRECT"
    const addressPacking =
        isDelivery && Boolean(draft.packing && draft.addressSnapshot)
    const quantities = fulfillmentBatchQuantities(
        operation,
        canExecute ? draft : operation.draft,
    )
    const fieldIssues = validationIssues.filter(({ id }) => id !== "gate")
    const firstIssue =
        fieldIssues.find((issue) => issue.targetId) ?? fieldIssues[0]
    const editingDisabled = formalPending || resultUnknown
    const tableId = `${task.id}-lines`
    const destinations = isDelivery
        ? (draft.addressSnapshot?.destinations ?? [])
        : []
    const pendingAddresses = destinations.filter(
        (destination) => destination.pending_address,
    ).length
    const addressProgress = React.useMemo(() => {
        if (!addressPacking || !draft.packing || !draft.addressSnapshot) {
            return undefined
        }
        const packing = draft.packing
        const source = draft.addressSnapshot
        let ready = 0
        for (const destination of source.destinations) {
            if (destination.pending_address) continue
            const dispatch = packing.dispatch.filter(
                (row) => row.destination_key === destination.key,
            )
            const packages = packing.packages.filter(
                (row) => row.destination_key === destination.key,
            )
            let skipped = false
            try {
                skipped =
                    packages.length === 0 &&
                    Boolean(dispatch[0]?.items.length) &&
                    dispatch[0].items.every(
                        (item) => compareDecimal(item.quantity, "0", 6) === 0,
                    )
            } catch {
                skipped = false
            }
            const duplicateTracking = packages.some(
                (parcel) =>
                    parcel.carrier.trim() &&
                    parcel.tracking_no.trim() &&
                    packing.packages.some(
                        (other) =>
                            other.id !== parcel.id &&
                            other.carrier.trim() === parcel.carrier.trim() &&
                            other.tracking_no.trim() ===
                                parcel.tracking_no.trim(),
                    ),
            )
            if (
                skipped ||
                (!duplicateTracking &&
                    packingIssues({ ...packing, dispatch, packages }, source)
                        .length === 0)
            ) {
                ready += 1
            }
        }
        return { ready, total: source.destinations.length }
    }, [addressPacking, draft])

    React.useEffect(() => {
        if (!dirty) setUndoStack([])
    }, [dirty])

    React.useEffect(
        () => () => {
            if (highlight.current) window.clearTimeout(highlight.current.timer)
        },
        [],
    )

    const handleDraftChange = React.useCallback(
        (next: FulfillmentDraft) => {
            setUndoStack((current) => [...current.slice(-19), draft])
            onDraftChange(next)
        },
        [draft, onDraftChange],
    )

    const handleUndo = React.useCallback(() => {
        setUndoStack((current) => {
            if (!current.length) return current
            const previous = current[current.length - 1]
            onDraftChange(previous)
            return current.slice(0, -1)
        })
    }, [onDraftChange])

    const handleDiscardClick = React.useCallback(() => {
        setUndoStack([])
        onDiscard()
    }, [onDiscard])

    function focusIssue(issue?: ValidationIssue) {
        let targetId: string | undefined
        flushSync(() => {
            targetId =
                packingTableRef.current?.reveal(issue?.targetId) ??
                table.current?.reveal(issue?.targetId)
        })

        const showTarget = () => {
            const fallback = document.getElementById(`${task.id}-detail`)
            const requestedId = targetId ?? issue?.targetId
            const node =
                (requestedId && document.getElementById(requestedId)) ||
                fallback
            if (!node) return

            node.scrollIntoView({ block: "center", behavior: "smooth" })
            const element = node.closest("tr") ?? node
            const control = node.querySelector<HTMLElement>(
                "input:not(:disabled), button:not(:disabled), textarea:not(:disabled)",
            )
            const focusTarget =
                control ?? (node.matches(":disabled") ? element : node)
            if (targetId || !node.contains(document.activeElement)) {
                focusTarget.focus({ preventScroll: true })
            }

            const classes = [
                "bg-info-soft/50",
                "ring-1",
                "ring-inset",
                "ring-info-border",
                "motion-safe:animate-pulse",
            ]
            if (highlight.current) {
                window.clearTimeout(highlight.current.timer)
                highlight.current.element.classList.remove(...classes)
            }
            element.classList.add(...classes)
            highlight.current = {
                element,
                timer: window.setTimeout(() => {
                    element.classList.remove(...classes)
                    highlight.current = null
                }, 2200),
            }
        }

        if (!targetId && issue?.targetId && isDelivery && !addressPacking) {
            locateIssue(issue)
            requestAnimationFrame(() =>
                requestAnimationFrame(() => requestAnimationFrame(showTarget)),
            )
        } else {
            requestAnimationFrame(showTarget)
        }
    }

    const actions =
        resultUnknown && recovery ? (
            <>
                {recovery.onRetry ? (
                    <LoadingButton
                        id={`${task.id}-retry`}
                        type="button"
                        size="sm"
                        variant="outline"
                        loading={recovery.retrying}
                        disabled={recovery.resolving}
                        onClick={recovery.onRetry}
                    >
                        使用本次操作重试
                    </LoadingButton>
                ) : null}
                <LoadingButton
                    id={`${task.id}-resolve`}
                    type="button"
                    size="sm"
                    variant="default"
                    loading={recovery.resolving}
                    disabled={recovery.retrying}
                    onClick={recovery.onResolve}
                >
                    核对提交结果
                </LoadingButton>
            </>
        ) : canExecute ? (
            <div className="flex min-w-0 flex-wrap items-center justify-end gap-1.5">
                {firstIssue ? (
                    <Button
                        id={`${task.id}-locate`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        disabled={editingDisabled}
                        onClick={() => focusIssue(firstIssue)}
                    >
                        {fieldIssues.length} 项待完善 · 定位
                    </Button>
                ) : null}
                {dirty ? (
                    <Button
                        id="fulfillment-operations-work-surface-discard"
                        type="button"
                        variant="ghost"
                        size="sm"
                        disabled={editingDisabled || savePending}
                        onClick={handleDiscardClick}
                    >
                        放弃修改
                    </Button>
                ) : null}
                {supportsSave && draft.type !== "RECEIPT" ? (
                    <LoadingButton
                        id="fulfillment-operations-work-surface-save"
                        type="button"
                        variant="outline"
                        size="sm"
                        loading={savePending}
                        disabled={editingDisabled || !dirty}
                        onClick={onSave}
                    >
                        保存草稿
                    </LoadingButton>
                ) : null}
                <LoadingButton
                    id="fulfillment-operations-work-surface-confirm"
                    type="button"
                    variant="default"
                    size="sm"
                    loading={formalPending}
                    disabled={editingDisabled || savePending || !canPost}
                    aria-describedby={
                        firstIssue && !canPost
                            ? `${task.id}-first-issue`
                            : undefined
                    }
                    onClick={onConfirm}
                >
                    {OPERATION_ACTION_LABEL[operation.operationType]}
                </LoadingButton>
            </div>
        ) : (
            <p className="text-xs text-muted-foreground">{readOnlyNote}</p>
        )
    const summary = (
        <FulfillmentBatchSummary
            quantities={quantities}
            operation={operation}
        />
    )

    return (
        <div className="flex min-h-full min-w-0 flex-1 flex-col gap-4 bg-card py-4">
            <FulfillmentRiskStrip
                id={
                    firstIssue && !resultUnknown
                        ? `${task.id}-first-issue`
                        : undefined
                }
                task={task}
                operation={operation}
                actionError={actionError}
                pendingAddresses={pendingAddresses}
                validationIssues={validationIssues}
                onLocate={() => focusIssue()}
                onLocateIssue={focusIssue}
            />
            <div className="grid min-w-0 flex-1 grid-cols-1 gap-y-5 @[1020px]/fulfillment-task:grid-cols-[minmax(0,1fr)_21rem] @[1020px]/fulfillment-task:gap-x-0 @[1280px]/fulfillment-task:grid-cols-[minmax(0,1fr)_23rem]">
                <div
                    id={`${task.id}-detail`}
                    tabIndex={-1}
                    className="flex min-w-0 flex-col gap-3 outline-none @[1020px]/fulfillment-task:pr-6"
                >
                    <h3
                        id={`${task.id}-detail-heading`}
                        tabIndex={-1}
                        ref={headingRef}
                        className="sr-only"
                    >
                        {OPERATION_ACTION_LABEL[operation.operationType]}
                    </h3>
                    {canExecute ? (
                        addressPacking &&
                        (draft.type === "WAREHOUSE_SHIP" ||
                            draft.type === "SUPPLIER_DIRECT") &&
                        draft.packing &&
                        draft.addressSnapshot ? (
                            <FulfillmentPackingTable
                                id={tableId}
                                ref={packingTableRef}
                                operation={operation}
                                draft={draft}
                                packing={draft.packing}
                                source={draft.addressSnapshot}
                                quantities={quantities}
                                disabled={editingDisabled}
                                issues={fieldIssues}
                                canUndo={undoStack.length > 0}
                                onUndo={handleUndo}
                                inspectorMode={task.inspectorMode}
                                fullPageHref={task.fullPageHref}
                                onChange={handleDraftChange}
                            />
                        ) : isDelivery ? (
                            <FulfillmentDraftForm
                                deliveryRef={deliveryRef}
                                operation={operation}
                                draft={draft}
                                onChange={handleDraftChange}
                                disabled={editingDisabled}
                                embeddedInTask
                                inspectorMode={task.inspectorMode}
                                fullPageHref={task.fullPageHref}
                            />
                        ) : (
                            <section
                                aria-label={
                                    draft.type === "RECEIPT"
                                        ? "入库表单"
                                        : draft.type === "ELECTRONIC"
                                          ? "电子交付表单"
                                          : "线下服务表单"
                                }
                                className="space-y-4"
                            >
                                <FulfillmentBatchTable
                                    id={tableId}
                                    ref={table}
                                    operation={operation}
                                    draft={draft}
                                    quantities={quantities}
                                    disabled={editingDisabled}
                                    issues={fieldIssues}
                                    canUndo={undoStack.length > 0}
                                    onUndo={handleUndo}
                                    onChange={handleDraftChange}
                                />
                                <FulfillmentTaskFields
                                    operation={operation}
                                    draft={draft}
                                    onChange={handleDraftChange}
                                    disabled={editingDisabled}
                                />
                            </section>
                        )
                    ) : (
                        <FulfillmentDraftReadOnly
                            operation={operation}
                            draft={operation.draft}
                        />
                    )}
                    {saveMessage ? (
                        <p
                            role="status"
                            className="text-xs text-muted-foreground"
                        >
                            {saveMessage}
                        </p>
                    ) : null}
                </div>

                <aside
                    aria-label="履约概览与来源单据"
                    className="min-w-0 border-t border-border/60 pt-4 @[1020px]/fulfillment-task:border-t-0 @[1020px]/fulfillment-task:border-l @[1020px]/fulfillment-task:pt-0 @[1020px]/fulfillment-task:pl-6"
                >
                    <div className="space-y-4 @[1020px]/fulfillment-task:sticky @[1020px]/fulfillment-task:top-4">
                        <FulfillmentTaskKpis
                            task={task}
                            operation={operation}
                            pending={quantities.pending}
                            progress={quantities.progress}
                            quantities={quantities}
                            addressProgress={addressProgress}
                            pendingAddresses={pendingAddresses}
                            sidebar
                        />
                        <FulfillmentSourceContext
                            operation={operation}
                            currentUrl={currentUrl}
                            customerInTitle
                            task={task}
                            sidebar
                        />
                    </div>
                </aside>
            </div>
            <WorkspaceTaskFooter
                summary={summary}
                fallback={
                    <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
                        {summary}
                        {actions}
                    </div>
                }
            >
                {actions}
            </WorkspaceTaskFooter>
        </div>
    )
}
