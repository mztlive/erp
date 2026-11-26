"use client"

import * as React from "react"
import { useSelector } from "@tanstack/react-form"
import { CircleAlertIcon } from "lucide-react"

import { TaskRiskSummaryBar, WorkspaceTaskFooter } from "@/components/business"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import { isWorkspaceFrameActive } from "@/lib/workspace-hotkeys"
import type { SalesOrderDetailView } from "../api/contracts"
import type { AcceptanceFormApi } from "../hooks/use-acceptance-form"
import type { AcceptanceSelectionApi } from "../hooks/use-acceptance-selection"
import {
    ACCEPTANCE_REASON_MAX_BYTES,
    acceptanceConfirmLines,
    collectBatchRegisterIssues,
    type AcceptanceBatchIssue,
    type AcceptanceBatchSelection,
    type AcceptanceOrderProgress,
    type FormalResultState,
} from "../lib/acceptance-model"
import {
    FACT_ONLY_NOTICE,
    type AcceptanceEligibleFact,
} from "../lib/acceptance-types"
import { AcceptanceConfirmSelection } from "./acceptance-dialogs"
import {
    AcceptanceEvidencePanel,
    ConfirmEvidencePreview,
} from "./acceptance-evidence-panel"
import { AcceptanceRegisterBatchRow } from "./acceptance-register-batch-row"
import {
    AcceptanceRegisterTable,
    type TableLocateRequest,
} from "./acceptance-register-table"
import {
    AcceptanceTaskFooterTotals,
    AcceptanceTaskKpis,
    buildAcceptanceTaskTotals,
} from "./acceptance-task-totals"

const EVIDENCE_TYPES = new Set([
    "application/pdf",
    "image/jpeg",
    "image/png",
    "image/webp",
])
const MAX_EVIDENCE_SIZE = 5 * 1024 * 1024
const COMPACT_BATCH_LIMIT = 3

type TaskValidationIssue = {
    id: string
    target: string
    message: string
    factId?: string
    field?: "qty" | "exc" | "reason" | "line"
    hard?: boolean
}

export function AcceptanceTaskRegister({
    idPrefix,
    facts,
    progress,
    referenceOrder,
    selection,
    confirmSelected,
    form,
    blocker,
    canPost,
    busy,
    reviewing,
    pendingOutcome,
    idempotencyKey,
    result,
    onConfirm,
    onBack,
    relatedSection,
}: {
    idPrefix: string
    facts: AcceptanceEligibleFact[]
    progress: AcceptanceOrderProgress
    referenceOrder?: SalesOrderDetailView | null
    selection: AcceptanceSelectionApi
    confirmSelected?: AcceptanceBatchSelection
    form: AcceptanceFormApi
    blocker?: string
    canPost: boolean
    busy: boolean
    reviewing: boolean
    pendingOutcome: boolean
    idempotencyKey?: string
    result: FormalResultState | null
    onConfirm: () => Promise<void>
    onBack: () => void
    relatedSection?: { id: string; label: string }
}) {
    const [hasAttemptedSubmit, setHasAttemptedSubmit] = React.useState(false)
    const [highlight, setHighlight] = React.useState<string>()
    const [pulsedFactId, setPulsedFactId] = React.useState<string | null>(null)
    const [locateRequest, setLocateRequest] =
        React.useState<TableLocateRequest | null>(null)
    const pulseTimer = React.useRef<ReturnType<typeof setTimeout> | undefined>(
        undefined,
    )
    const locateNonceRef = React.useRef(0)

    const values = useSelector(form.store, (state) => state.values)
    const readOnly = !canPost || busy || pendingOutcome || reviewing
    const tableId = `${idPrefix}-lines`
    const dateId = `${idPrefix}-date`
    const fileId = `${idPrefix}-evidence`
    const commentId = `${idPrefix}-comment`
    const blockerId = `${idPrefix}-blocker`
    const reviewId = `${idPrefix}-review`

    const isCompact = facts.length <= COMPACT_BATCH_LIMIT
    const distinctLineCount = React.useMemo(
        () => new Set(facts.map((fact) => fact.salesOrderLineId)).size,
        [facts],
    )

    React.useEffect(() => () => clearTimeout(pulseTimer.current), [])
    React.useEffect(() => {
        if (reviewing) document.getElementById(reviewId)?.focus()
    }, [reviewing, reviewId])

    const totals = buildAcceptanceTaskTotals(
        progress,
        facts,
        selection.selected,
        referenceOrder,
    )

    const batchIssues = React.useMemo(
        () =>
            canPost && facts.length && !pendingOutcome
                ? collectBatchRegisterIssues(selection.selected)
                : [],
        [canPost, facts.length, pendingOutcome, selection.selected],
    )

    const allIssues = React.useMemo<TaskValidationIssue[]>(() => {
        if (blocker) {
            return [
                {
                    id: "blocker",
                    target: blockerId,
                    message: blocker,
                    hard: true,
                },
            ]
        }
        if (!canPost || facts.length === 0 || pendingOutcome) return []

        const list: TaskValidationIssue[] = batchIssues.map((issue) => {
            const segment = issue.factId
                ? toAutomationIdSegment(issue.factId)
                : ""
            const target =
                issue.factId && issue.field === "qty"
                    ? `${idPrefix}-batch-${segment}-qty`
                    : issue.factId && issue.field === "exc"
                      ? `${idPrefix}-batch-${segment}-exception-qty`
                      : issue.factId && issue.field === "reason"
                        ? `${idPrefix}-batch-${segment}-reason`
                        : issue.factId
                          ? `${idPrefix}-batch-${segment}`
                          : tableId
            const hard =
                issue.id.startsWith("syntax-") ||
                issue.id.startsWith("qty-cap-") ||
                issue.id.startsWith("exc-cap-") ||
                issue.id.startsWith("reason-bytes-")
            return {
                id: issue.id,
                target,
                message: issue.message,
                factId: issue.factId,
                field: issue.field,
                hard,
            }
        })

        if (
            !values.acceptedAt ||
            !Number.isFinite(Date.parse(values.acceptedAt))
        ) {
            list.push({
                id: "date-invalid",
                target: dateId,
                message: "请填写有效的客户验收时间。",
                hard: Boolean(values.acceptedAt),
            })
        }

        const evidence = values.evidenceFile
        if (!evidence) {
            list.push({
                id: "evidence-missing",
                target: `${fileId}-input`,
                message: "请上传签收单凭证（PDF 或图片，不超过 5 MB）。",
                hard: false,
            })
        } else if (
            !EVIDENCE_TYPES.has(evidence.type) ||
            evidence.size === 0 ||
            evidence.size > MAX_EVIDENCE_SIZE
        ) {
            list.push({
                id: "evidence-invalid",
                target: `${fileId}-input`,
                message:
                    "签收单凭证仅支持不超过 5 MB 的 PDF、JPG、PNG 或 WebP 文件。",
                hard: true,
            })
        }

        if (utf8ByteLength(values.comment) > ACCEPTANCE_REASON_MAX_BYTES) {
            list.push({
                id: "comment-bytes",
                target: commentId,
                message: `内部备注不能超过 ${ACCEPTANCE_REASON_MAX_BYTES} 字节。`,
                hard: true,
            })
        }

        return list
    }, [
        batchIssues,
        blocker,
        blockerId,
        canPost,
        commentId,
        dateId,
        facts.length,
        fileId,
        idPrefix,
        pendingOutcome,
        tableId,
        values.acceptedAt,
        values.comment,
        values.evidenceFile,
    ])

    /** 硬错与办理限制立即提示；缺漏项待点击“核对本次验收”后再高亮，避免刚进页面就被告警包裹。 */
    const visibleIssues = React.useMemo(
        () =>
            hasAttemptedSubmit || Boolean(blocker)
                ? allIssues
                : allIssues.filter((issue) => issue.hard),
        [allIssues, blocker, hasAttemptedSubmit],
    )

    const issuesByFact = React.useMemo(() => {
        const grouped = new Map<string, AcceptanceBatchIssue[]>()
        const visibleIds = new Set(visibleIssues.map((item) => item.id))
        for (const issue of batchIssues) {
            if (!issue.factId || !visibleIds.has(issue.id)) continue
            const rowIssues = grouped.get(issue.factId) ?? []
            rowIssues.push(issue)
            grouped.set(issue.factId, rowIssues)
        }
        return grouped
    }, [batchIssues, visibleIssues])

    const triggerPulse = React.useCallback(
        (targetId: string, factId?: string) => {
            clearTimeout(pulseTimer.current)
            setHighlight(targetId)
            setPulsedFactId(factId ?? null)
            pulseTimer.current = setTimeout(() => {
                setHighlight(undefined)
                setPulsedFactId(null)
            }, 2000)
        },
        [],
    )

    const locate = React.useCallback(
        (preferred?: TaskValidationIssue) => {
            const issue = preferred ?? visibleIssues[0] ?? allIssues[0]
            if (!issue) return

            if (issue.factId && !isCompact) {
                locateNonceRef.current += 1
                setLocateRequest({
                    nonce: locateNonceRef.current,
                    factId: issue.factId,
                    field: issue.field,
                })
                return
            }

            const focusId =
                issue.target === `${fileId}-input`
                    ? `${fileId}-select`
                    : issue.target
            const anchorId =
                issue.target === `${fileId}-input`
                    ? `${fileId}-dropzone`
                    : issue.factId
                      ? `${idPrefix}-batch-${toAutomationIdSegment(issue.factId)}`
                      : issue.target

            triggerPulse(issue.target, issue.factId)
            requestAnimationFrame(() => {
                const field = document.getElementById(focusId)
                const anchor = document.getElementById(anchorId) ?? field
                const details = anchor?.closest("details")
                if (details) details.open = true
                anchor?.scrollIntoView({
                    block: "center",
                    behavior: "smooth",
                })
                if (field instanceof HTMLElement) {
                    field.focus({ preventScroll: true })
                }
            })
        },
        [allIssues, fileId, idPrefix, isCompact, triggerPulse, visibleIssues],
    )

    const pulse = (id: string) =>
        highlight === id &&
        "bg-info-soft/50 ring-1 ring-inset ring-info-border motion-safe:animate-pulse"

    const attemptProceed = React.useCallback(() => {
        if (readOnly || facts.length === 0) return
        setHasAttemptedSubmit(true)
        if (allIssues.length > 0) {
            void form.validateAllFields("change")
            locate(allIssues[0])
            return
        }
        void form.handleSubmit()
    }, [allIssues, facts.length, form, locate, readOnly])

    const submitShortcutRef = React.useRef<() => void>(() => undefined)
    submitShortcutRef.current = () => {
        if (busy) return
        if (pendingOutcome) {
            void onConfirm()
            return
        }
        if (reviewing) {
            if (canPost && allIssues.length === 0) void onConfirm()
            return
        }
        attemptProceed()
    }

    React.useEffect(() => {
        const handleKeyDown = (event: KeyboardEvent) => {
            if (
                !isWorkspaceFrameActive() ||
                event.defaultPrevented ||
                event.isComposing ||
                event.keyCode === 229
            ) {
                return
            }
            if (!(event.ctrlKey || event.metaKey) || event.altKey) return
            if (event.key !== "Enter") return
            if (
                document.querySelector(
                    '[role="dialog"]:not([data-closed]):not([data-slot="toast"]):not([data-business-component="task-action-sheet"]), [role="alertdialog"]:not([data-closed])',
                )
            ) {
                return
            }
            event.preventDefault()
            submitShortcutRef.current()
        }
        window.addEventListener("keydown", handleKeyDown)
        return () => window.removeEventListener("keydown", handleKeyDown)
    }, [])

    const openRelatedSection = () => {
        if (!relatedSection) return
        const section = document.getElementById(relatedSection.id)
        if (section instanceof HTMLDetailsElement) section.open = true
        section?.scrollIntoView({ block: "start", behavior: "smooth" })
        section?.querySelector("summary")?.focus({ preventScroll: true })
    }

    const effectiveConfirmSelection = confirmSelected ?? selection.selected
    const confirmLines = React.useMemo(
        () => acceptanceConfirmLines(effectiveConfirmSelection),
        [effectiveConfirmSelection],
    )
    const confirmSkippedCount = Math.max(
        0,
        facts.length - effectiveConfirmSelection.size,
    )

    const summary = <AcceptanceTaskFooterTotals totals={totals} />
    const footerActions = (
        <>
            {visibleIssues.length > 0 &&
            !blocker &&
            !reviewing &&
            !pendingOutcome ? (
                <Button
                    id={`${idPrefix}-footer-locate`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    className="text-destructive hover:text-destructive"
                    onClick={() => locate()}
                >
                    {visibleIssues.length} 项待完善 · 定位
                </Button>
            ) : null}
            {reviewing && !pendingOutcome ? (
                <Button
                    id={`${idPrefix}-edit`}
                    type="button"
                    variant="outline"
                    size="sm"
                    disabled={busy}
                    onClick={onBack}
                >
                    返回修改
                </Button>
            ) : relatedSection ? (
                <Button
                    id={`${idPrefix}-related-jump`}
                    type="button"
                    variant="ghost"
                    size="sm"
                    onClick={openRelatedSection}
                >
                    {relatedSection.label}
                </Button>
            ) : null}
            {pendingOutcome || reviewing ? (
                <LoadingButton
                    id={`${idPrefix}-confirm`}
                    type="button"
                    variant="default"
                    size="sm"
                    loading={busy}
                    disabled={
                        busy ||
                        (!pendingOutcome && (!canPost || allIssues.length > 0))
                    }
                    onClick={() => void onConfirm()}
                >
                    {pendingOutcome ? "核对提交结果" : "提交本次验收"}
                </LoadingButton>
            ) : canPost && facts.length > 0 ? (
                <Button
                    id={`${idPrefix}-review-submit`}
                    type="submit"
                    form={`${idPrefix}-form`}
                    variant="default"
                    size="sm"
                    disabled={busy}
                >
                    核对本次验收
                </Button>
            ) : null}
        </>
    )

    return (
        <div className="flex min-w-0 flex-col gap-3 bg-card py-3">
            {pendingOutcome ? (
                <div
                    role="status"
                    className="flex min-w-0 items-start gap-2 rounded-r-md border-l-2 border-l-warning bg-warning-soft px-3 py-2 text-xs text-warning-soft-foreground"
                >
                    <CircleAlertIcon
                        aria-hidden="true"
                        className="mt-0.5 size-4 shrink-0"
                    />
                    <div className="min-w-0 space-y-0.5 wrap-anywhere">
                        <p className="font-semibold">验收提交结果待确认</p>
                        <p>
                            请点击「核对提交结果」，按原提交内容与原凭证查询结果，避免重复登记。
                        </p>
                        {result?.description ? (
                            <p>{result.description}</p>
                        ) : null}
                        {idempotencyKey ? (
                            <p className="num select-all text-tiny">
                                原任务号：{idempotencyKey}
                            </p>
                        ) : null}
                    </div>
                </div>
            ) : visibleIssues.length > 0 ? (
                <TaskRiskSummaryBar
                    id={blockerId}
                    tabIndex={-1}
                    role={blocker ? "alert" : "status"}
                    severity={blocker ? "destructive" : "warning"}
                    leadLabel={
                        blocker
                            ? "当前存在办理限制"
                            : `${visibleIssues.length} 项待完善`
                    }
                    summary={visibleIssues[0].message}
                    actions={
                        !blocker
                            ? [
                                  {
                                      id: "locate",
                                      buttonId: `${idPrefix}-issue-locate`,
                                      label: "定位",
                                      onClick: () => locate(),
                                  },
                              ]
                            : undefined
                    }
                    className={cn("outline-none", pulse(blockerId))}
                />
            ) : null}

            <AcceptanceTaskKpis
                totals={totals}
                idPrefix={idPrefix}
                fileName={values.evidenceFile?.name}
                acceptedAt={values.acceptedAt}
            />

            {reviewing || pendingOutcome ? (
                <section
                    id={reviewId}
                    tabIndex={-1}
                    className="space-y-3 outline-none"
                    aria-label="核对本次验收"
                >
                    <h2 className="text-section-title font-semibold">
                        核对本次验收
                    </h2>
                    <dl className="grid grid-cols-1 gap-x-6 gap-y-2.5 rounded-lg border border-border/80 bg-surface-sunken/60 px-4 py-3 text-xs sm:grid-cols-2 sm:items-center">
                        <div className="flex items-baseline gap-2">
                            <dt className="shrink-0 text-muted-foreground">
                                客户验收时间
                            </dt>
                            <dd className="num min-w-0 truncate font-medium text-foreground">
                                {values.acceptedAt
                                    ? values.acceptedAt.replace("T", " ")
                                    : "当前时间"}
                            </dd>
                        </div>
                        <div className="flex items-center gap-2">
                            <dt className="shrink-0 text-muted-foreground">
                                签收单凭证
                            </dt>
                            <dd className="min-w-0 flex-1">
                                <ConfirmEvidencePreview
                                    file={values.evidenceFile}
                                />
                            </dd>
                        </div>
                        {values.comment.trim() ? (
                            <div className="flex items-baseline gap-2 border-t border-border/60 pt-2 sm:col-span-2">
                                <dt className="shrink-0 text-muted-foreground">
                                    内部备注
                                </dt>
                                <dd className="min-w-0 wrap-anywhere text-foreground">
                                    {values.comment.trim()}
                                </dd>
                            </div>
                        ) : null}
                    </dl>
                    {selection.hasExceptionResult ? (
                        <p className="text-xs text-warning-soft-foreground">
                            {FACT_ONLY_NOTICE}
                        </p>
                    ) : null}
                    <AcceptanceConfirmSelection
                        lines={confirmLines}
                        skippedCount={confirmSkippedCount}
                    />
                </section>
            ) : facts.length > 0 ? (
                <form
                    id={`${idPrefix}-form`}
                    className="flex min-w-0 flex-col gap-4"
                    onSubmit={(event) => {
                        event.preventDefault()
                        attemptProceed()
                    }}
                >
                    {isCompact ? (
                        <section
                            id={tableId}
                            aria-label="待验交付批次"
                            className="flex min-w-0 flex-col gap-2.5"
                        >
                            <h2 className="text-body-compact font-semibold">
                                待验交付批次{" "}
                                <span className="num text-xs font-normal text-muted-foreground">
                                    {facts.length} 批
                                </span>
                            </h2>
                            {facts.map((fact) => (
                                <AcceptanceRegisterBatchRow
                                    key={fact.fulfillmentLineId}
                                    fact={fact}
                                    selection={selection}
                                    canPost={!readOnly}
                                    idPrefix={idPrefix}
                                    allowSkip={facts.length > 1}
                                    showLineNo={distinctLineCount > 1}
                                    issues={issuesByFact.get(
                                        fact.fulfillmentLineId,
                                    )}
                                    pulsed={
                                        pulsedFactId === fact.fulfillmentLineId
                                    }
                                />
                            ))}
                        </section>
                    ) : (
                        <AcceptanceRegisterTable
                            facts={facts}
                            selection={selection}
                            canPost={!readOnly}
                            issuesByFact={issuesByFact}
                            pulsedFactId={pulsedFactId}
                            locateRequest={locateRequest}
                            onLocateDone={(factId) =>
                                triggerPulse(
                                    `${idPrefix}-batch-${toAutomationIdSegment(factId)}`,
                                    factId,
                                )
                            }
                            idPrefix={idPrefix}
                            listId={tableId}
                            unboundedHeight
                            footerExtra={
                                <span className="text-muted-foreground">
                                    · 本次{" "}
                                    <span className="num font-medium text-foreground">
                                        {totals.registered}
                                    </span>{" "}
                                    / 可验{" "}
                                    <span className="num">
                                        {totals.pending}
                                    </span>
                                </span>
                            }
                        />
                    )}

                    <div className="border-t border-border/60 pt-4">
                        <AcceptanceEvidencePanel
                            form={form}
                            canPost={canPost}
                            busy={busy || pendingOutcome}
                            active={!readOnly}
                            layout="horizontal"
                            idPrefix={idPrefix}
                            dateId={dateId}
                            respectWorkspaceFrame
                            pulse={pulse}
                        />
                    </div>
                </form>
            ) : (
                <p className="text-xs text-muted-foreground">
                    当前没有可登记的交付批次。
                </p>
            )}

            {canPost ||
            pendingOutcome ||
            relatedSection ||
            visibleIssues.length > 0 ? (
                <WorkspaceTaskFooter
                    summary={summary}
                    fallback={
                        <>
                            <div className="mr-auto min-w-0 flex-[1_1_16rem]">
                                {summary}
                            </div>
                            {footerActions}
                        </>
                    }
                >
                    {footerActions}
                </WorkspaceTaskFooter>
            ) : null}
        </div>
    )
}
