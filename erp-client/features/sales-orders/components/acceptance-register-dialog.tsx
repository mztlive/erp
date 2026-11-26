"use client"

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react"
import { useSelector } from "@tanstack/react-form"
import { ArrowRightIcon } from "lucide-react"

import {
    TaskRiskSummaryBar,
    ValidationSummary,
    type ValidationIssue,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { LoadingButton } from "@/components/ui/loading-button"
import { StatusBadge } from "@/components/ui/status-badge"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import type { AcceptanceFormApi } from "@/features/sales-orders/hooks/use-acceptance-form"
import type { AcceptanceSelectionApi } from "@/features/sales-orders/hooks/use-acceptance-selection"
import { AcceptanceConfirmSelection } from "@/features/sales-orders/components/acceptance-dialogs"
import {
    AcceptanceEvidencePanel,
    ConfirmEvidencePreview,
} from "@/features/sales-orders/components/acceptance-evidence-panel"
import { AcceptanceRegisterBatchRow } from "@/features/sales-orders/components/acceptance-register-batch-row"
import {
    AcceptanceRegisterTable,
    type TableLocateRequest,
} from "@/features/sales-orders/components/acceptance-register-table"
import {
    acceptanceConfirmLines,
    collectBatchRegisterIssues,
    isSelectionModifiedFromDefault,
    pendingFactsOf,
    type AcceptanceBatchIssue,
    type AcceptanceBatchSelection,
} from "@/features/sales-orders/lib/acceptance-model"
import {
    OVERALL_RESULT_LABEL,
    type AcceptanceOverallResult,
    type AcceptanceSalesLineGroup,
} from "@/features/sales-orders/lib/acceptance-types"

const COMPACT_BATCH_LIMIT = 3
const TABLE_BATCH_LIMIT = 12

export function AcceptanceRegisterDialog({
    open,
    step,
    onStepChange,
    form,
    salesLines,
    selection,
    confirmSelected,
    overallPreview,
    canPost,
    ownerLabel,
    isOwner,
    clientIssues,
    postBlockerMessage,
    pendingCount,
    postPending,
    onConfirmAcceptance,
    onOpenChange,
    children,
}: {
    open: boolean
    step: "edit" | "confirm"
    onStepChange: (next: "edit" | "confirm") => void
    form: AcceptanceFormApi
    salesLines: AcceptanceSalesLineGroup[]
    selection: AcceptanceSelectionApi
    confirmSelected: AcceptanceBatchSelection
    overallPreview: AcceptanceOverallResult
    canPost: boolean
    ownerLabel: string
    isOwner: boolean
    clientIssues: ValidationIssue[]
    postBlockerMessage?: string
    pendingCount: number
    postPending: boolean
    onConfirmAcceptance: () => Promise<void>
    onOpenChange: (open: boolean) => void
    children?: ReactNode
}) {
    const [confirmError, setConfirmError] = useState<string | null>(null)
    const [submittingConfirm, setSubmittingConfirm] = useState(false)
    const [confirmDiscard, setConfirmDiscard] = useState(false)
    const [hasAttemptedSubmit, setHasAttemptedSubmit] = useState(false)
    const [pulsedFactId, setPulsedFactId] = useState<string | null>(null)
    const [locateRequest, setLocateRequest] =
        useState<TableLocateRequest | null>(null)
    const pulseTimerRef = useRef<ReturnType<typeof setTimeout> | undefined>(
        undefined,
    )
    const locateNonceRef = useRef(0)

    const formValues = useSelector(form.store, (state) => state.values)

    const allPendingFacts = useMemo(
        () => pendingFactsOf(salesLines),
        [salesLines],
    )
    const distinctLineCount = useMemo(
        () =>
            new Set(allPendingFacts.map((fact) => fact.salesOrderLineId)).size,
        [allPendingFacts],
    )

    const scaleMode: "compact" | "table" | "large" =
        allPendingFacts.length <= COMPACT_BATCH_LIMIT
            ? "compact"
            : allPendingFacts.length <= TABLE_BATCH_LIMIT
              ? "table"
              : "large"

    useEffect(() => {
        if (!open || step === "edit") {
            setConfirmError(null)
        }
        if (!open) {
            setConfirmDiscard(false)
            setHasAttemptedSubmit(false)
            setPulsedFactId(null)
        }
    }, [open, step])

    useEffect(() => () => clearTimeout(pulseTimerRef.current), [])

    const busy = postPending || submittingConfirm
    const passCount = [...selection.selected.values()].filter(
        (draft) => draft.result === "PASS",
    ).length
    const exceptionCount = selection.selected.size - passCount
    const skippedCount = Math.max(0, pendingCount - selection.selected.size)
    const confirmLines = useMemo(
        () => acceptanceConfirmLines(confirmSelected),
        [confirmSelected],
    )
    const confirmSkippedCount = Math.max(0, pendingCount - confirmLines.length)
    const overallTone =
        overallPreview === "PASS"
            ? "success"
            : overallPreview === "SHORT"
              ? "warning"
              : "destructive"

    const batchIssues = useMemo(
        () => collectBatchRegisterIssues(selection.selected),
        [selection.selected],
    )
    /** 硬错误（格式/超限/超字节）立即提示；必填项待点击提交后再标红，避免刚切异常就报错。 */
    const visibleBatchIssues = useMemo(
        () =>
            hasAttemptedSubmit
                ? batchIssues
                : batchIssues.filter(
                      (issue) =>
                          issue.id.startsWith("syntax-") ||
                          issue.id.startsWith("qty-cap-") ||
                          issue.id.startsWith("exc-cap-") ||
                          issue.id.startsWith("reason-bytes-"),
                  ),
        [batchIssues, hasAttemptedSubmit],
    )
    const issuesByFact = useMemo(() => {
        const grouped = new Map<string, AcceptanceBatchIssue[]>()
        for (const issue of visibleBatchIssues) {
            if (!issue.factId) continue
            const list = grouped.get(issue.factId) ?? []
            list.push(issue)
            grouped.set(issue.factId, list)
        }
        return grouped
    }, [visibleBatchIssues])

    const hasUnsavedChanges = useMemo(() => {
        if (!open || pendingCount === 0) return false
        if (formValues.evidenceFile != null) return true
        if (formValues.comment.trim().length > 0) return true
        return isSelectionModifiedFromDefault(
            selection.selected,
            allPendingFacts,
        )
    }, [
        allPendingFacts,
        formValues.comment,
        formValues.evidenceFile,
        open,
        pendingCount,
        selection.selected,
    ])

    const triggerPulse = (factId: string) => {
        setPulsedFactId(factId)
        clearTimeout(pulseTimerRef.current)
        pulseTimerRef.current = setTimeout(() => setPulsedFactId(null), 1600)
    }

    const locateFirstIssue = () => {
        const issue = visibleBatchIssues[0] ?? batchIssues[0]
        if (!issue?.factId) {
            document
                .getElementById("acceptance-register-list")
                ?.scrollIntoView({ block: "nearest", behavior: "smooth" })
            return
        }
        if (scaleMode === "compact") {
            const segment = toAutomationIdSegment(issue.factId)
            const targetId =
                issue.field === "qty"
                    ? `sales-orders-acceptance-batch-${segment}-qty`
                    : issue.field === "exc"
                      ? `sales-orders-acceptance-batch-${segment}-exception-qty`
                      : issue.field === "reason"
                        ? `sales-orders-acceptance-batch-${segment}-reason`
                        : `sales-orders-acceptance-batch-${segment}`
            const element =
                document.getElementById(targetId) ??
                document.getElementById(
                    `sales-orders-acceptance-batch-${segment}`,
                )
            element?.scrollIntoView({ block: "center", behavior: "smooth" })
            if (element instanceof HTMLElement) {
                element.focus({ preventScroll: true })
            }
            triggerPulse(issue.factId)
            return
        }
        locateNonceRef.current += 1
        setLocateRequest({
            nonce: locateNonceRef.current,
            factId: issue.factId,
            field: issue.field,
        })
    }

    const requestClose = () => {
        if (busy) return
        if (hasUnsavedChanges && !confirmDiscard) {
            setConfirmDiscard(true)
            return
        }
        setConfirmDiscard(false)
        onOpenChange(false)
    }

    const handleConfirmSubmit = async () => {
        if (busy) return
        setSubmittingConfirm(true)
        setConfirmError(null)
        try {
            await onConfirmAcceptance()
        } catch (error) {
            setConfirmError(getErrorMessage(error, "操作未完成，请稍后重试。"))
        } finally {
            setSubmittingConfirm(false)
        }
    }

    const dialogSize =
        step === "confirm"
            ? confirmLines.length > 6
                ? "xl"
                : "lg"
            : scaleMode === "compact"
              ? "lg"
              : scaleMode === "table"
                ? "xl"
                : "2xl"

    const editDescription =
        pendingCount <= 1
            ? "核对批次结果并上传签收单凭证后即可提交。"
            : `共 ${pendingCount.toLocaleString("zh-CN")} 批待验，默认全部通过；可按需调整数量、标记异常或暂不登记。`

    const footerSummaryText =
        exceptionCount === 0 && skippedCount === 0
            ? `本次登记 ${selection.selected.size} 批 · 全部通过`
            : [
                  `本次登记 ${selection.selected.size} / ${pendingCount} 批`,
                  passCount > 0 ? `通过 ${passCount}` : null,
                  exceptionCount > 0 ? `异常 ${exceptionCount}` : null,
                  skippedCount > 0 ? `暂不登记 ${skippedCount}` : null,
              ]
                  .filter(Boolean)
                  .join(" · ")

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (next) {
                    onOpenChange(true)
                } else {
                    requestClose()
                }
            }}
        >
            <DialogContent
                size={dialogSize}
                scroll="body"
                closeButtonId="sales-orders-acceptance-register-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>
                        {step === "confirm" ? "确认客户验收" : "登记客户验收"}
                    </DialogTitle>
                    <DialogDescription>
                        {step === "confirm"
                            ? `核对本次 ${confirmLines.length.toLocaleString("zh-CN")} 批验收结果，确认后提交登记。`
                            : editDescription}
                    </DialogDescription>
                </DialogHeader>

                {pendingCount === 0 ? (
                    <DialogBody>
                        <p className="text-xs text-muted-foreground">
                            当前没有待验收的交付记录。
                        </p>
                    </DialogBody>
                ) : step === "confirm" ? (
                    <DialogBody className="space-y-4">
                        {children}
                        <section
                            aria-label="状态变化"
                            className="flex flex-wrap items-center gap-2"
                        >
                            <StatusBadge label="待登记" tone="warning" />
                            <ArrowRightIcon
                                aria-label="变更为"
                                className="size-4 text-muted-foreground"
                            />
                            <StatusBadge
                                label={OVERALL_RESULT_LABEL[overallPreview]}
                                tone={overallTone}
                            />
                        </section>
                        <dl className="grid grid-cols-1 gap-x-6 gap-y-2.5 rounded-lg border border-border/80 bg-surface-sunken/60 px-4 py-3 text-xs sm:grid-cols-2 sm:items-center">
                            <div className="flex items-baseline gap-2">
                                <dt className="shrink-0 text-muted-foreground">
                                    客户验收时间
                                </dt>
                                <dd className="num min-w-0 truncate font-medium text-foreground">
                                    {formValues.acceptedAt
                                        ? formValues.acceptedAt.replace(
                                              "T",
                                              " ",
                                          )
                                        : "当前时间"}
                                </dd>
                            </div>
                            <div className="flex items-center gap-2">
                                <dt className="shrink-0 text-muted-foreground">
                                    签收单凭证
                                </dt>
                                <dd className="min-w-0 flex-1">
                                    <ConfirmEvidencePreview
                                        file={formValues.evidenceFile}
                                    />
                                </dd>
                            </div>
                            {formValues.comment.trim() ? (
                                <div className="flex items-baseline gap-2 border-t border-border/60 pt-2 sm:col-span-2">
                                    <dt className="shrink-0 text-muted-foreground">
                                        内部备注
                                    </dt>
                                    <dd className="min-w-0 break-words text-foreground">
                                        {formValues.comment.trim()}
                                    </dd>
                                </div>
                            ) : null}
                        </dl>
                        <AcceptanceConfirmSelection
                            lines={confirmLines}
                            skippedCount={confirmSkippedCount}
                        />
                        {confirmError ? (
                            <Alert variant="destructive" role="alert">
                                <AlertTitle>提交失败</AlertTitle>
                                <AlertDescription>
                                    {confirmError}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                ) : (
                    <form
                        id="acceptance-form"
                        className="flex min-h-0 flex-1 flex-col overflow-hidden"
                        onSubmit={(event) => {
                            event.preventDefault()
                            setHasAttemptedSubmit(true)
                            if (batchIssues.length > 0) {
                                locateFirstIssue()
                            }
                            void form.handleSubmit()
                        }}
                    >
                        {scaleMode === "large" ? (
                            <div className="flex min-h-0 flex-1 flex-col overflow-y-auto lg:flex-row lg:overflow-hidden">
                                <div className="flex min-w-0 flex-1 flex-col gap-3 px-overlay-padding py-3 lg:min-h-0 lg:overflow-hidden">
                                    {children}
                                    {!isOwner ? (
                                        <Alert
                                            variant="warning"
                                            role="status"
                                            className="shrink-0"
                                        >
                                            <AlertTitle>
                                                由{ownerLabel || "负责销售"}登记
                                            </AlertTitle>
                                            <AlertDescription>
                                                只有本单负责销售可以确认客户验收。
                                            </AlertDescription>
                                        </Alert>
                                    ) : null}
                                    {visibleBatchIssues.length > 0 ? (
                                        <TaskRiskSummaryBar
                                            role="status"
                                            severity="warning"
                                            leadLabel={`${visibleBatchIssues.length} 项待完善`}
                                            summary={
                                                visibleBatchIssues[0].message
                                            }
                                            actions={[
                                                {
                                                    id: "locate",
                                                    buttonId:
                                                        "sales-orders-acceptance-issue-locate",
                                                    label: "定位",
                                                    onClick: locateFirstIssue,
                                                },
                                            ]}
                                        />
                                    ) : null}
                                    <AcceptanceRegisterTable
                                        facts={allPendingFacts}
                                        selection={selection}
                                        canPost={canPost && !busy}
                                        issuesByFact={issuesByFact}
                                        pulsedFactId={pulsedFactId}
                                        locateRequest={locateRequest}
                                        onLocateDone={triggerPulse}
                                        fillHeight
                                    />
                                    {postBlockerMessage ? (
                                        <p
                                            className="shrink-0 text-xs text-destructive"
                                            role="alert"
                                        >
                                            {postBlockerMessage}
                                        </p>
                                    ) : null}
                                </div>
                                <aside
                                    aria-label="单据凭证与验收时间"
                                    className="w-full shrink-0 border-t border-border/80 bg-surface-sunken/40 px-overlay-padding py-4 lg:w-80 lg:overflow-y-auto lg:border-t-0 lg:border-l"
                                >
                                    <AcceptanceEvidencePanel
                                        form={form}
                                        canPost={canPost}
                                        busy={busy}
                                        active={open && step === "edit"}
                                        layout="rail"
                                        summary={{
                                            totalCount: pendingCount,
                                            includedCount:
                                                selection.selected.size,
                                            passCount,
                                            exceptionCount,
                                            skippedCount,
                                        }}
                                    />
                                </aside>
                            </div>
                        ) : (
                            <DialogBody className="space-y-4">
                                {children}
                                {!isOwner ? (
                                    <Alert variant="warning" role="status">
                                        <AlertTitle>
                                            由{ownerLabel || "负责销售"}登记
                                        </AlertTitle>
                                        <AlertDescription>
                                            只有本单负责销售可以确认客户验收。
                                        </AlertDescription>
                                    </Alert>
                                ) : null}

                                {scaleMode === "compact" ? (
                                    <section
                                        id="acceptance-register-list"
                                        aria-label="待验交付批次"
                                        className="flex flex-col gap-2.5"
                                    >
                                        {allPendingFacts.map((fact) => (
                                            <AcceptanceRegisterBatchRow
                                                key={fact.fulfillmentLineId}
                                                fact={fact}
                                                selection={selection}
                                                canPost={canPost && !busy}
                                                allowSkip={
                                                    allPendingFacts.length > 1
                                                }
                                                showLineNo={
                                                    distinctLineCount > 1
                                                }
                                                issues={issuesByFact.get(
                                                    fact.fulfillmentLineId,
                                                )}
                                                pulsed={
                                                    pulsedFactId ===
                                                    fact.fulfillmentLineId
                                                }
                                            />
                                        ))}
                                    </section>
                                ) : (
                                    <AcceptanceRegisterTable
                                        facts={allPendingFacts}
                                        selection={selection}
                                        canPost={canPost && !busy}
                                        issuesByFact={issuesByFact}
                                        pulsedFactId={pulsedFactId}
                                        locateRequest={locateRequest}
                                        onLocateDone={triggerPulse}
                                    />
                                )}

                                <div className="border-t border-border/60 pt-4">
                                    <AcceptanceEvidencePanel
                                        form={form}
                                        canPost={canPost}
                                        busy={busy}
                                        active={open && step === "edit"}
                                        layout="horizontal"
                                    />
                                </div>

                                {clientIssues.length > 0 &&
                                visibleBatchIssues.some(
                                    (issue) => !issue.factId,
                                ) ? (
                                    <ValidationSummary
                                        issues={clientIssues.filter(
                                            (issue) =>
                                                issue.targetId ===
                                                "acceptance-register-list",
                                        )}
                                        title="提交前请先处理以下问题"
                                    />
                                ) : null}

                                {postBlockerMessage ? (
                                    <p
                                        className="text-xs text-destructive"
                                        role="alert"
                                    >
                                        {postBlockerMessage}
                                    </p>
                                ) : null}
                            </DialogBody>
                        )}
                    </form>
                )}

                <DialogFooter
                    className={
                        confirmDiscard
                            ? "bg-warning-soft/50 sm:items-center sm:justify-between"
                            : "sm:items-center sm:justify-between"
                    }
                >
                    {confirmDiscard ? (
                        <>
                            <p
                                role="alert"
                                className="text-xs font-medium text-warning-soft-foreground"
                            >
                                已修改本次验收内容，关闭后将不会保存。
                            </p>
                            <div className="flex flex-wrap justify-end gap-2">
                                <Button
                                    id="sales-orders-acceptance-discard-cancel"
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    onClick={() => setConfirmDiscard(false)}
                                >
                                    继续编辑
                                </Button>
                                <Button
                                    id="sales-orders-acceptance-discard-confirm"
                                    type="button"
                                    variant="destructive"
                                    size="sm"
                                    onClick={() => {
                                        setConfirmDiscard(false)
                                        onOpenChange(false)
                                    }}
                                >
                                    放弃并关闭
                                </Button>
                            </div>
                        </>
                    ) : (
                        <>
                            <div
                                className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground"
                                role="status"
                                aria-live="polite"
                            >
                                <span className="num font-medium text-foreground">
                                    {footerSummaryText}
                                </span>
                                {step === "edit" &&
                                visibleBatchIssues.length > 0 ? (
                                    <Button
                                        id="sales-orders-acceptance-footer-locate"
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        className="text-destructive hover:text-destructive"
                                        onClick={locateFirstIssue}
                                    >
                                        {visibleBatchIssues.length} 项待完善 ·
                                        定位
                                    </Button>
                                ) : null}
                            </div>
                            <div className="flex flex-wrap justify-end gap-2">
                                {step === "confirm" ? (
                                    <>
                                        <Button
                                            id="sales-orders-acceptance-confirm-back"
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            disabled={busy}
                                            onClick={() => onStepChange("edit")}
                                        >
                                            返回修改
                                        </Button>
                                        <LoadingButton
                                            id="sales-orders-acceptance-confirm-submit"
                                            type="button"
                                            size="sm"
                                            loading={busy}
                                            disabled={
                                                busy ||
                                                confirmLines.length === 0
                                            }
                                            onClick={() =>
                                                void handleConfirmSubmit()
                                            }
                                        >
                                            {busy ? "提交中…" : "确认本次验收"}
                                        </LoadingButton>
                                    </>
                                ) : (
                                    <>
                                        <Button
                                            id="sales-orders-acceptance-register-cancel"
                                            type="button"
                                            variant="outline"
                                            size="sm"
                                            disabled={busy}
                                            onClick={requestClose}
                                        >
                                            取消
                                        </Button>
                                        <form.AppForm>
                                            <form.SubmitButton
                                                id="sales-orders-acceptance-register-submit"
                                                form="acceptance-form"
                                                size="sm"
                                                label={
                                                    busy
                                                        ? "提交中…"
                                                        : "下一步：核对结果"
                                                }
                                                pendingLabel="提交中…"
                                                loading={busy}
                                                disabled={
                                                    !canPost ||
                                                    busy ||
                                                    selection.selected.size ===
                                                        0
                                                }
                                            />
                                        </form.AppForm>
                                    </>
                                )}
                            </div>
                        </>
                    )}
                </DialogFooter>
            </DialogContent>
        </Dialog>
    )
}
