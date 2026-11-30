"use client"

import * as React from "react"
import { flushSync } from "react-dom"
import { TriangleAlertIcon } from "lucide-react"
import {
    WorkspaceTaskFooter,
    type ValidationIssue,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import {
    FulfillmentDraftForm,
    FulfillmentDraftReadOnly,
} from "../../components/forms/fulfillment-draft-form"
import { buildEffectivePacking } from "../../lib/packing-allocation"
import { buildPackingIndex } from "../../lib/packing-index"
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
    isPendingEntryIssue,
    type FulfillmentTaskContext,
} from "./fulfillment-task-overview"
import { fulfillmentBatchQuantities } from "./fulfillment-task-quantities"
import type { FulfillmentWorkSurfaceProps } from "./fulfillment-work-surface"
import { PackingConfirmPreviewDialog } from "./packing/packing-confirm-preview-dialog"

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
    const [previewOpen, setPreviewOpen] = React.useState(false)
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
    const alertIssues = fieldIssues.filter(
        (issue) => !isPendingEntryIssue(issue),
    )
    const firstAlertIssue =
        alertIssues.find((issue) => issue.targetId) ?? alertIssues[0]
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
    const addressSnapshot = isDelivery ? draft.addressSnapshot : undefined
    const effectivePacking = React.useMemo(() => {
        if (
            !(
                (draft.type === "WAREHOUSE_SHIP" ||
                    draft.type === "SUPPLIER_DIRECT") &&
                draft.packing &&
                draft.addressSnapshot
            )
        ) {
            return undefined
        }
        return buildEffectivePacking(
            draft.packing,
            draft.addressSnapshot,
            draft.legacyTrackingNeedsAllocation,
        )
    }, [draft])
    const packingMeta = React.useMemo(() => {
        if (!effectivePacking || !addressSnapshot) {
            return undefined
        }
        const index = buildPackingIndex(effectivePacking, addressSnapshot)
        let ready = 0
        let missingTrackingParcels = 0
        for (const destination of addressSnapshot.destinations) {
            if (destination.pending_address) continue
            const summary = index.destSummary.get(destination.key)
            if (summary?.ready) ready += 1
            missingTrackingParcels += summary?.missingLogisticsCount ?? 0
        }
        return {
            addressProgress: {
                ready,
                total: addressSnapshot.destinations.length,
            },
            totalItemRows: index.totalItemRows,
            totalPackages: effectivePacking.packages.length,
            missingTrackingParcels,
        }
    }, [addressSnapshot, effectivePacking])
    const addressProgress = packingMeta?.addressProgress
    const missingTrackingParcels = packingMeta?.missingTrackingParcels ?? 0
    const requireConfirmPreview = Boolean(
        packingMeta &&
        (packingMeta.totalItemRows > 10 || packingMeta.totalPackages > 5),
    )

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
            <div className="flex min-w-0 items-center justify-end gap-1.5">
                {firstAlertIssue ? (
                    <Button
                        id={`${task.id}-locate`}
                        type="button"
                        size="sm"
                        variant="outline"
                        className="border-destructive/40 bg-destructive-soft/50 text-destructive-soft-foreground hover:bg-destructive-soft"
                        disabled={editingDisabled}
                        onClick={() => focusIssue(firstAlertIssue)}
                    >
                        <TriangleAlertIcon aria-hidden="true" />
                        {alertIssues.length} 处异常待修正 · 定位
                    </Button>
                ) : addressPacking && missingTrackingParcels > 0 ? (
                    <Button
                        id={`${task.id}-locate`}
                        type="button"
                        size="sm"
                        variant="outline"
                        className="border-warning-border bg-warning-soft/60 text-warning-soft-foreground hover:bg-warning-soft"
                        disabled={editingDisabled}
                        onClick={() => focusIssue()}
                    >
                        <TriangleAlertIcon aria-hidden="true" />
                        {missingTrackingParcels} 个包裹待填单号 · 定位
                    </Button>
                ) : firstIssue ? (
                    <Button
                        id={`${task.id}-locate`}
                        type="button"
                        size="sm"
                        variant="outline"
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
                {addressPacking &&
                !firstIssue &&
                effectivePacking &&
                effectivePacking.packages.length > 0 ? (
                    <Button
                        id="fulfillment-operations-work-surface-preview"
                        type="button"
                        variant="outline"
                        size="sm"
                        disabled={editingDisabled || savePending}
                        onClick={() => setPreviewOpen(true)}
                    >
                        核对预览
                    </Button>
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
                    onClick={() => {
                        if (requireConfirmPreview) {
                            setPreviewOpen(true)
                        } else {
                            onConfirm()
                        }
                    }}
                >
                    {OPERATION_ACTION_LABEL[operation.operationType]}
                </LoadingButton>
            </div>
        ) : (
            <p className="text-xs text-muted-foreground">{readOnlyNote}</p>
        )
    const summary =
        addressPacking && packingMeta ? (
            <p
                className="num flex min-w-0 flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground"
                aria-live="polite"
                aria-label="本次登记汇总"
            >
                <span>
                    共{" "}
                    <strong className="font-medium text-foreground">
                        {packingMeta.addressProgress.total}
                    </strong>{" "}
                    地址
                </span>
                <span aria-hidden="true">·</span>
                <span>
                    <strong className="font-medium text-foreground">
                        {packingMeta.totalPackages}
                    </strong>{" "}
                    包裹
                </span>
                <span aria-hidden="true">·</span>
                <span>
                    本次发{" "}
                    <strong className="font-medium text-foreground">
                        {quantities.total}
                    </strong>
                    （余 {quantities.remaining}）
                </span>
            </p>
        ) : (
            <FulfillmentBatchSummary
                quantities={quantities}
                operation={operation}
            />
        )

    const riskStrip = (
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
    )

    return (
        <div
            className={
                addressPacking
                    ? "flex min-h-0 min-w-0 flex-1 flex-col gap-0 overflow-y-auto bg-card py-0 @[960px]/fulfillment-task:overflow-hidden"
                    : "flex min-h-full min-w-0 flex-1 flex-col gap-4 bg-card py-4"
            }
        >
            {addressPacking ? (
                <div className="shrink-0 border-b border-border/60 py-2 empty:hidden">
                    {riskStrip}
                </div>
            ) : (
                riskStrip
            )}
            {addressPacking ? (
                <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-0">
                    <div
                        id={`${task.id}-detail`}
                        tabIndex={-1}
                        className="flex min-h-0 min-w-0 flex-1 flex-col gap-0 outline-none"
                    >
                        <h3
                            id={`${task.id}-detail-heading`}
                            tabIndex={-1}
                            ref={headingRef}
                            className="sr-only"
                        >
                            {OPERATION_ACTION_LABEL[operation.operationType]}
                        </h3>
                        {canExecute &&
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
                                dirty={dirty}
                                fullPageHref={task.fullPageHref}
                                onChange={handleDraftChange}
                            />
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
                </div>
            ) : (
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
                            isDelivery ? (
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
            )}
            {addressPacking &&
            (draft.type === "WAREHOUSE_SHIP" ||
                draft.type === "SUPPLIER_DIRECT") &&
            effectivePacking &&
            draft.addressSnapshot ? (
                <PackingConfirmPreviewDialog
                    open={previewOpen}
                    onOpenChange={setPreviewOpen}
                    operation={operation}
                    packing={effectivePacking}
                    source={draft.addressSnapshot}
                    pending={formalPending}
                    actionLabel={
                        OPERATION_ACTION_LABEL[operation.operationType]
                    }
                    onLocateTarget={(targetId) =>
                        focusIssue({
                            id: "preview-locate",
                            label: "核对回改",
                            message: "",
                            targetId,
                        })
                    }
                    onConfirmPost={() => {
                        setPreviewOpen(false)
                        onConfirm()
                    }}
                />
            ) : null}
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
