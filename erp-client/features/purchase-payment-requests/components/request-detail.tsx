"use client"

import {
    Fragment,
    useEffect,
    useMemo,
    useRef,
    useState,
    type ReactNode,
} from "react"
import { useStore } from "@tanstack/react-form"
import { z } from "zod"
import { useAppForm } from "@/components/form"
import {
    APPROVAL_TABLE_DEFAULT_PAGE_SIZE,
    ApprovalLineFilterBar,
    ApprovalLinePagination,
    DecisionKpiBar,
    DecisionKpiCell,
    FormalActionConfirmDialog,
    MoneyValue,
    QuantityValue,
    RateValue,
    SensitiveValue,
    TaskRiskSummaryBar,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    WorkspaceTaskFooter,
    detailWorkspaceStyles,
} from "@/components/business"
import { ReasonTextareaField } from "@/components/business/reason-textarea-field"
import {
    UnifiedMaterialViewer,
    isMaterialPreviewable,
    type MaterialFileItem,
} from "@/components/business/unified-material-viewer"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { useResubmissionReason } from "@/features/approval-workflow/hooks/use-resubmission-reason"
import { ApprovalActionBar } from "@/features/approval-workflow/components/approval-action-bar"
import { ApprovalReadonly } from "@/features/approval-workflow/components/approval-readonly"
import { ApprovalWithdrawDialog } from "@/features/approval-workflow/components/approval-withdraw-dialog"
import { SubmissionRouteConfirmation } from "@/features/approval-workflow/components/submission-route-confirmation"
import {
    mapDocumentApprovalViewDto,
    type ApprovalCommandView,
} from "@/features/approval-workflow/types"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { useProductUnitNames } from "@/hooks/use-product-unit-names"
import { getErrorMessage } from "@/lib/api"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    clampZeroFixed,
    compareDecimal,
    divideFixed,
    formatCurrencyFixed,
    minFixed,
    multiplyFixed,
    subtractFixed,
} from "@/lib/fixed-decimal"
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
import {
    ChevronRightIcon,
    FileCheck2Icon,
    FileTextIcon,
    Maximize2Icon,
    SearchIcon,
    XIcon,
} from "lucide-react"
import { cn } from "@/lib/utils"
import { isCommandOutcomeUnknown } from "@/lib/formal-command"
import { hasPermission } from "@/lib/permissions"
import { charLimitSchema } from "@/lib/validation/reason-length"
import {
    usePaymentMaterialsQuery,
    useRequestCommandMutation,
    useRequestDownloadMutation,
} from "../hooks/queries"
import { fetchMaterialPreview, revealPaymentRecipient } from "../api"
import { requestStatusLabel, requestStatusTone } from "../lib/display"
import {
    fulfillmentLabel,
    paymentReviewBasis,
    summarizePaymentReviewHistory,
} from "../lib/review"
import {
    buildPaymentSourceComparisonModel,
    formatInputTaxRate,
    salesStatusLabel,
    type PaymentPurchaseSourceEntry,
    type PaymentSalesSourceEntry,
} from "../lib/source-comparison"
import type {
    PaymentRejectionNoticeInfo,
    PaymentRequest,
    PaymentSourceInspectTarget,
    PaymentTaskContext,
    RequestCommand,
    RevealedPaymentRecipient,
} from "../types"
import { RequestDraftDialog } from "./request-draft-dialog"
import {
    PaymentSourcePaperDialog,
    RequestMaterials,
    type PaymentSourcePaperTarget,
} from "./request-materials"
import { RequestReviewHistory } from "./request-review-history"
import { RequestSubmissionHistory } from "./request-submission-history"
import { RequestPaymentExecution } from "./request-payment-execution"
import { RequestReworkWorkspace } from "./request-rework-workspace"
import {
    RequestDetailContent,
    RequestDetailWorkspaceContent,
} from "./request-detail-content"

type RequestDetailChrome = (slots: {
    tabs?: ReactNode
    secondaryActions?: ReactNode
    primaryAction?: ReactNode
}) => ReactNode

type DestructiveActionKind = "withdraw" | "close"

export function RequestDetail({
    request,
    task,
    onDecisionApplied,
    onTaskCompleted,
    renderChrome,
    onSelectFile,
    onOpenPaymentRecords,
    onInspectSource,
    locatePayableRequest,
    activeFileId,
    hideEmbeddedMaterials = false,
    hasExternalPrimaryAction = false,
    approvalRoundNo,
    renderResubmission,
    inlineRework = false,
    reworkCanAbandon = false,
    reworkRejection,
    onRequestReworkAbandon,
    renderReworkAbandonAction,
}: {
    request: PaymentRequest
    task?: PaymentTaskContext
    onDecisionApplied?: (view: ApprovalCommandView) => void
    onTaskCompleted?: () => void
    renderChrome?: RequestDetailChrome
    onSelectFile?: (fileId: string) => void
    onOpenPaymentRecords?: () => void
    onInspectSource?: (target: PaymentSourceInspectTarget) => void
    locatePayableRequest?: { payableAccountId: string; seq: number } | null
    activeFileId?: string
    hideEmbeddedMaterials?: boolean
    hasExternalPrimaryAction?: boolean
    approvalRoundNo?: number
    renderResubmission?: (request: PaymentRequest) => ReactNode
    inlineRework?: boolean
    reworkCanAbandon?: boolean
    reworkRejection?: PaymentRejectionNoticeInfo
    onRequestReworkAbandon?: () => void
    renderReworkAbandonAction?: (variant?: "outline" | "default") => ReactNode
}) {
    const [editOpen, setEditOpen] = useState(false)
    const [submitOpen, setSubmitOpen] = useState(false)
    const [submitUnknown, setSubmitUnknown] = useState(false)
    const [reasonAction, setReasonAction] =
        useState<DestructiveActionKind | null>(null)
    const [unknownReasonAction, setUnknownReasonAction] =
        useState<DestructiveActionKind | null>(null)
    const [revealedState, setRevealedState] = useState<{
        key: string
        recipient: RevealedPaymentRecipient
    } | null>(null)
    const command = useRequestCommandMutation()
    const profile = useAccountProfileQuery()
    const submitIdentity = useRef<RequestCommand | null>(null)
    const reasonIdentities = useRef<
        Partial<Record<DestructiveActionKind, RequestCommand>>
    >({})
    const approval = request.approval
        ? mapDocumentApprovalViewDto(request.approval)
        : undefined
    const actions = new Set(
        request.allowed_actions.map((action) => action.toUpperCase()),
    )
    const reviewId = `ppr-review-${toAutomationIdSegment(task?.workItemId ?? request.id)}`
    const isReworkTask = task?.workItemType === "APPROVAL_REWORK"
    const isApprovalTask =
        task?.workItemType === "DOCUMENT_APPROVAL" &&
        (task.allowedActions.includes("APPROVE") ||
            task.allowedActions.includes("REJECT"))
    const isPaymentTask =
        task?.workItemType === "SUPPLIER_PAYMENT_EXECUTION" &&
        task.allowedActions.includes("PROCESS")
    const scopedWorkItemId =
        isApprovalTask || isPaymentTask ? task?.workItemId : undefined
    const resubmission = useResubmissionReason({
        open: submitOpen,
        required: request.status === "rejected",
        id: "ppr-submit-resubmission-reason",
        disabled: command.isPending || submitUnknown,
    })
    const hasUnknownCommand = submitUnknown || unknownReasonAction !== null
    const submitUnsettled = command.isPending || hasUnknownCommand
    const closeLabel =
        request.status === "paid" ? "终止付款授权" : "关闭未付部分"
    const labelForAction = (kind: DestructiveActionKind) =>
        kind === "close" ? closeLabel : "撤回申请"

    if (isPaymentTask && task) {
        return (
            <RequestPaymentExecution
                key={request.id}
                request={request}
                task={task}
                onTaskCompleted={onTaskCompleted}
            />
        )
    }

    const canInlineRework =
        inlineRework &&
        isReworkTask &&
        Boolean(task) &&
        (request.status === "rejected" ||
            request.status === "draft" ||
            request.status === "withdrawn") &&
        (actions.has("EDIT") || actions.has("SUBMIT"))

    if (canInlineRework) {
        return (
            <RequestReworkWorkspace
                request={request}
                idPrefix={reviewId}
                onSelectFile={onSelectFile}
                onOpenPaymentRecords={onOpenPaymentRecords}
                hideEmbeddedMaterials={hideEmbeddedMaterials}
                onTaskCompleted={onTaskCompleted}
                canAbandon={reworkCanAbandon}
                rejection={reworkRejection}
                onRequestAbandon={onRequestReworkAbandon}
                renderAbandonAction={renderReworkAbandonAction}
            />
        )
    }

    const recipientKey = request.payment_recipient
        ? `${request.payment_recipient.bank_account_id}:${request.payment_recipient.version}`
        : ""
    const revealedRecipient =
        revealedState?.key === recipientKey ? revealedState.recipient : null
    const account =
        request.execution_method.type === "bank_transfer" &&
        request.payment_recipient?.bank_account_id &&
        request.payment_recipient.version > 0 &&
        isApprovalTask &&
        task &&
        hasPermission(
            profile.data?.permissions,
            "party_bank_account:reveal",
        ) ? (
            <SensitiveValue
                key={recipientKey}
                id={`${reviewId}-recipient-account`}
                label="收款账号"
                maskedValue={
                    request.payment_recipient?.account_number_masked ?? "—"
                }
                onReveal={async () => {
                    const revealed = await revealPaymentRecipient(request, task)
                    setRevealedState({ key: recipientKey, recipient: revealed })
                    return revealed.account_number
                }}
            />
        ) : (
            <span className="num">
                {request.payment_recipient?.account_number_masked ?? "—"}
            </span>
        )
    const approvalHistory = approval ? (
        <ApprovalReadonly
            approval={approval}
            id={`${reviewId}-approval-readonly`}
            presentation="history"
        />
    ) : null
    const secondaryActions = (
        <>
            {actions.has("EDIT") && (
                <Button
                    id="ppr-detail-edit"
                    type="button"
                    variant={renderChrome ? "ghost" : "outline"}
                    size={renderChrome ? "sm" : undefined}
                    className={
                        renderChrome
                            ? detailWorkspaceStyles.quietButton
                            : undefined
                    }
                    disabled={submitUnsettled}
                    onClick={() => setEditOpen(true)}
                >
                    修改申请
                </Button>
            )}
            {actions.has("WITHDRAW") && (
                <Button
                    id="ppr-detail-withdraw"
                    type="button"
                    variant={renderChrome ? "ghost" : "outline"}
                    size={renderChrome ? "sm" : undefined}
                    className={
                        renderChrome
                            ? detailWorkspaceStyles.quietDangerButton
                            : undefined
                    }
                    disabled={
                        command.isPending ||
                        (hasUnknownCommand &&
                            unknownReasonAction !== "withdraw")
                    }
                    onClick={() => setReasonAction("withdraw")}
                >
                    {unknownReasonAction === "withdraw"
                        ? "查询撤回结果"
                        : "撤回申请"}
                </Button>
            )}
            {actions.has("CLOSE") && (
                <Button
                    id="ppr-detail-close"
                    type="button"
                    variant={renderChrome ? "ghost" : "outline"}
                    size={renderChrome ? "sm" : undefined}
                    className={
                        renderChrome
                            ? detailWorkspaceStyles.quietDangerButton
                            : undefined
                    }
                    disabled={
                        command.isPending ||
                        (hasUnknownCommand && unknownReasonAction !== "close")
                    }
                    onClick={() => setReasonAction("close")}
                >
                    {unknownReasonAction === "close"
                        ? "查询关闭结果"
                        : closeLabel}
                </Button>
            )}
        </>
    )
    const primaryAction = (actions.has("SUBMIT") || submitUnknown) && (
        <Button
            id="ppr-detail-submit"
            type="button"
            variant={
                isApprovalTask || hasExternalPrimaryAction
                    ? "outline"
                    : "default"
            }
            size={renderChrome ? "sm" : undefined}
            className={renderChrome ? "px-3.5" : undefined}
            disabled={command.isPending || unknownReasonAction !== null}
            onClick={() => setSubmitOpen(true)}
        >
            {submitUnknown ? "查询本次提交结果" : "提交财务审核"}
        </Button>
    )
    const unknownAlerts =
        submitUnknown || unknownReasonAction ? (
            <div className="space-y-2.5">
                {submitUnknown ? (
                    <Alert variant="warning">
                        <AlertTitle>提交财务审核结果待确认</AlertTitle>
                        <AlertDescription className="flex flex-wrap items-center justify-between gap-3">
                            <span>
                                提交结果暂无法确认，请勿重复操作；点击右侧按钮使用原提交信息查询结果。
                            </span>
                            <Button
                                id="ppr-submit-query-result"
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={command.isPending}
                                onClick={() => setSubmitOpen(true)}
                            >
                                查询本次提交结果
                            </Button>
                        </AlertDescription>
                    </Alert>
                ) : null}
                {unknownReasonAction ? (
                    <Alert variant="warning">
                        <AlertTitle>
                            {labelForAction(unknownReasonAction)}结果待确认
                        </AlertTitle>
                        <AlertDescription className="flex flex-wrap items-center justify-between gap-3">
                            <span>
                                本次操作结果暂无法确认，请勿重复发起其他变更；点击右侧按钮查询原提交结果。
                            </span>
                            <Button
                                id={`ppr-${unknownReasonAction}-query-result`}
                                type="button"
                                variant="outline"
                                size="sm"
                                disabled={command.isPending}
                                onClick={() =>
                                    setReasonAction(unknownReasonAction)
                                }
                            >
                                查询本次提交结果
                            </Button>
                        </AlertDescription>
                    </Alert>
                ) : null}
            </div>
        ) : null

    const review = task ? buildPaymentReview(request) : undefined
    const content = renderChrome ? (
        <RequestDetailWorkspaceContent
            request={request}
            account={account}
            approval={approvalHistory}
            alerts={unknownAlerts}
            onSelectFile={onSelectFile}
            activeFileId={activeFileId}
            hideEmbeddedMaterials={hideEmbeddedMaterials}
            renderChrome={(tabs) =>
                renderChrome({ tabs, secondaryActions, primaryAction })
            }
        />
    ) : task && review ? (
        <PaymentRequestTaskReview
            request={request}
            account={account}
            revealedRecipient={revealedRecipient}
            approval={approvalHistory}
            idPrefix={reviewId}
            approvalRoundNo={approvalRoundNo}
            resubmission={renderResubmission?.(request)}
            review={review}
            workItemId={scopedWorkItemId}
            onSelectFile={onSelectFile}
            onOpenPaymentRecords={onOpenPaymentRecords}
            onInspectSource={onInspectSource}
            locatePayableRequest={locatePayableRequest}
            activeFileId={activeFileId}
            hideEmbeddedMaterials={hideEmbeddedMaterials}
        />
    ) : (
        <RequestDetailContent
            request={request}
            embedded={Boolean(task)}
            showHistory
            workItemId={scopedWorkItemId}
            account={account}
            approval={approvalHistory}
            onSelectFile={onSelectFile}
            activeFileId={activeFileId}
            hideEmbeddedMaterials={hideEmbeddedMaterials}
        />
    )
    const hasManageActions =
        actions.has("EDIT") ||
        actions.has("WITHDRAW") ||
        actions.has("CLOSE") ||
        actions.has("SUBMIT") ||
        submitUnknown
    const details = (
        <>
            {!renderChrome && unknownAlerts}
            {content}
            {isApprovalTask && task && approval && review && (
                <WorkspaceTaskFooter>
                    <ApprovalActionBar
                        id={`${reviewId}-actions`}
                        documentType="purchase_payment_request"
                        documentId={request.id}
                        allowedActions={task.allowedActions}
                        workItemId={task.workItemId}
                        expectedTaskVersion={task.taskVersion}
                        instance={approval.instance}
                        definition={approval.definition}
                        hiddenActions={[
                            "CANCEL",
                            "CANCEL_APPROVAL",
                            "OPEN_DOCUMENT",
                            "VIEW",
                        ]}
                        highRisk={review.risks.some(
                            (risk) => risk.confirmOnApprove,
                        )}
                        highRiskReasons={review.risks
                            .filter((risk) => risk.confirmOnApprove)
                            .map((risk) => risk.reason)}
                        dynamicRejectPhrases={review.risks.map(
                            (risk) => risk.rejectPhrase,
                        )}
                        decisionContext={{
                            documentLabel: `${request.supplier_name} · ${request.request_no}`,
                            amountLabel: formatCurrencyFixed(
                                request.total_amount,
                                {
                                    maxScale: 4,
                                    minimumFractionDigits: 2,
                                },
                            ),
                            currentNodeLabel:
                                approval.instance?.currentNodeName,
                            impactSummary:
                                "批准后交由指定出纳按本申请逐单金额付款；驳回结束本次审核并释放未付金额。",
                        }}
                        onDecisionApplied={onDecisionApplied}
                        presentation="workspace"
                    />
                </WorkspaceTaskFooter>
            )}
            {!renderChrome &&
                !isPaymentTask &&
                !isReworkTask &&
                hasManageActions && (
                    <WorkspaceTaskFooter>
                        <div className="flex flex-wrap justify-end gap-2">
                            {secondaryActions}
                            {primaryAction}
                        </div>
                    </WorkspaceTaskFooter>
                )}
            <RequestDraftDialog
                open={editOpen}
                onOpenChange={setEditOpen}
                request={request}
            />
            <FormalActionConfirmDialog
                idPrefix="ppr-submit-confirm"
                open={submitOpen}
                onOpenChange={setSubmitOpen}
                pending={command.isPending}
                title="提交付款申请审核"
                actionLabel="提交"
                confirmLabel={
                    submitUnknown ? "查询本次提交结果" : "确认提交财务审核"
                }
                cancelLabel={submitUnknown ? "暂时关闭" : "返回修改"}
                fromStatus={{
                    label: requestStatusLabel[request.status],
                    tone: requestStatusTone[request.status],
                }}
                toStatus={{ label: "待审核", tone: "info" }}
                summary={[
                    <span key="amount">
                        申请总额 <MoneyValue value={request.total_amount} />
                    </span>,
                    <span key="supplier">供应商：{request.supplier_name}</span>,
                    <span key="company">
                        我方付款主体：{request.our_company_name}
                    </span>,
                    <span key="date">
                        希望付款日：
                        <span className="num">
                            {request.desired_payment_date}
                        </span>
                    </span>,
                ]}
                confirmDisabled={!submitUnknown && !resubmission.valid}
                formContent={
                    <div className="space-y-4">
                        {resubmission.field}
                        <SubmissionRouteConfirmation
                            documentType="purchase_payment_request"
                            definition={approval?.definition}
                        />
                    </div>
                }
                effects={[
                    "提交后锁定本次申请金额及关联的采购、销售单据资料。",
                    "财务批准后由指定出纳登记实际付款。",
                ]}
                onConfirm={async () => {
                    submitIdentity.current ??= {
                        expected_version: request.version,
                        resubmission_reason: resubmission.reason,
                        idempotency_key: `ppr-submit:${crypto.randomUUID()}`,
                    }
                    try {
                        await command.mutateAsync({
                            id: request.id,
                            action: "submit",
                            command: submitIdentity.current,
                        })
                        submitIdentity.current = null
                        setSubmitUnknown(false)
                        setSubmitOpen(false)
                        toast.add({
                            title: "已提交财务审核",
                            description: `${request.request_no} 已进入财务审核流程。`,
                            type: "success",
                        })
                    } catch (error) {
                        const unknown = isCommandOutcomeUnknown(error)
                        setSubmitUnknown(unknown)
                        if (!unknown) submitIdentity.current = null
                        throw error
                    }
                }}
            />
            {reasonAction === "withdraw" && (
                <ApprovalWithdrawDialog
                    open
                    onOpenChange={(open) => {
                        if (!open && !command.isPending) setReasonAction(null)
                    }}
                    idPrefix="ppr-withdraw"
                    reasonId="ppr-withdraw-reason"
                    title="撤回申请"
                    description="撤回后可修改申请并重新提交财务审核，请填写撤回原因。"
                    actionLabel="撤回申请"
                    confirmLabel="确认撤回申请"
                    unknownConfirmLabel="查询本次提交结果"
                    cancelLabel="返回修改"
                    unknownCancelLabel="暂时关闭"
                    fromStatus={{
                        label: requestStatusLabel[request.status],
                        tone: requestStatusTone[request.status],
                    }}
                    toStatus={{ label: "已撤回", tone: "void" }}
                    summary={[
                        <span key="no" className="num">
                            申请单号：{request.request_no}
                        </span>,
                        <span key="supplier">
                            供应商：{request.supplier_name}
                        </span>,
                        <span key="unpaid">
                            本次释放未付金额：
                            <MoneyValue value={request.unpaid_amount} />
                        </span>,
                    ]}
                    irreversibleEffects={[
                        "立即结束本次财务审核并释放未付金额占用。",
                        "再次提交审核时将重新校验采购单余额与审核流程。",
                    ]}
                    reasonLabel="撤回原因"
                    reasonPlaceholder="请输入撤回原因"
                    initialReason={
                        reasonIdentities.current.withdraw?.reason ?? ""
                    }
                    pending={command.isPending}
                    unknown={unknownReasonAction === "withdraw"}
                    onUnknownChange={(isUnknown) => {
                        setUnknownReasonAction(isUnknown ? "withdraw" : null)
                    }}
                    allowCloseWhenUnknown
                    unknownHint="操作结果暂无法确认，可点击「查询本次提交结果」核对，或点击「暂时关闭」稍后在页面顶部继续查询。"
                    createIdempotencyKey={() =>
                        `ppr-withdraw:${crypto.randomUUID()}`
                    }
                    onSubmitWithdraw={async ({ reason, idempotencyKey }) => {
                        const identity: RequestCommand = reasonIdentities
                            .current.withdraw ?? {
                            expected_version: request.version,
                            reason,
                            idempotency_key: idempotencyKey,
                        }
                        reasonIdentities.current.withdraw = identity
                        await command.mutateAsync({
                            id: request.id,
                            action: "withdraw",
                            command: identity,
                        })
                        delete reasonIdentities.current.withdraw
                        setUnknownReasonAction(null)
                        toast.add({
                            title: "撤回申请已完成",
                            description: `${request.request_no} 状态已更新。`,
                            type: "success",
                        })
                    }}
                    onSubmitError={(_error, isUnknown) => {
                        if (!isUnknown) {
                            delete reasonIdentities.current.withdraw
                        }
                    }}
                />
            )}
            {reasonAction === "close" && (
                <DestructiveReasonConfirmDialog
                    key={reasonAction}
                    request={request}
                    action={reasonAction}
                    unknown={unknownReasonAction === reasonAction}
                    storedIdentity={reasonIdentities.current[reasonAction]}
                    onIdentityChange={(next) => {
                        if (next) reasonIdentities.current[reasonAction] = next
                        else delete reasonIdentities.current[reasonAction]
                    }}
                    onUnknownChange={(isUnknown) => {
                        setUnknownReasonAction(isUnknown ? reasonAction : null)
                    }}
                    onClose={() => setReasonAction(null)}
                />
            )}
        </>
    )
    return renderChrome ? (
        details
    ) : (
        <div className="min-w-0 space-y-6 bg-card">{details}</div>
    )
}

const DESTRUCTIVE_REASON_MAX_CHARS = 2000

function firstFieldError(errors: readonly unknown[]): string | undefined {
    for (const issue of errors) {
        if (typeof issue === "string" && issue.trim()) return issue
        if (
            issue &&
            typeof issue === "object" &&
            "message" in issue &&
            typeof issue.message === "string" &&
            issue.message.trim()
        ) {
            return issue.message
        }
    }
    return undefined
}

function DestructiveReasonConfirmDialog({
    request,
    action,
    unknown,
    storedIdentity,
    onIdentityChange,
    onUnknownChange,
    onClose,
}: {
    request: PaymentRequest
    action: DestructiveActionKind
    unknown: boolean
    storedIdentity?: RequestCommand
    onIdentityChange: (next: RequestCommand | null) => void
    onUnknownChange: (unknown: boolean) => void
    onClose: () => void
}) {
    const command = useRequestCommandMutation()
    const [confirmError, setConfirmError] = useState<string | null>(null)
    const terminatePaidAuthorization =
        action === "close" && request.status === "paid"
    const label =
        action === "close"
            ? terminatePaidAuthorization
                ? "终止付款授权"
                : "关闭未付部分"
            : "撤回申请"
    const form = useAppForm({
        defaultValues: { reason: storedIdentity?.reason ?? "" },
        validators: {
            onChange: z.object({
                reason: charLimitSchema({
                    maxChars: DESTRUCTIVE_REASON_MAX_CHARS,
                    required: true,
                    label: "操作原因",
                }),
            }),
        },
        onSubmit: async () => undefined,
    })
    const reason = useStore(form.store, (state) => state.values.reason)
    const trimmedReason = reason.trim()
    const reasonCharCount = Array.from(trimmedReason).length
    const reasonInvalid =
        !trimmedReason || reasonCharCount > DESTRUCTIVE_REASON_MAX_CHARS

    const summary: ReactNode[] = [
        <span key="no" className="num">
            申请单号：{request.request_no}
        </span>,
        <span key="supplier">供应商：{request.supplier_name}</span>,
        terminatePaidAuthorization ? (
            <span key="paid">
                申请金额：
                <MoneyValue value={request.total_amount} />
            </span>
        ) : (
            <span key="unpaid">
                本次释放未付金额：
                <MoneyValue value={request.unpaid_amount} />
            </span>
        ),
    ]

    const irreversibleEffects =
        action === "close"
            ? terminatePaidAuthorization
                ? [
                      "终止本申请的付款授权，已付记录和原审核记录继续保留。",
                      "后续即使发生付款冲正也不会恢复原付款授权，如需再次付款须重新申请并审核。",
                  ]
                : [
                      "释放本申请剩余待付金额并终止后续付款资格，已付记录和原审核记录继续保留。",
                      "后续付款冲正不恢复原付款授权，无法撤销本次关闭。",
                  ]
            : [
                  "立即结束本次财务审核并释放未付金额占用。",
                  "再次提交审核时将重新校验采购单余额与审核流程。",
              ]

    return (
        <FormalActionConfirmDialog
            idPrefix={`ppr-${action}`}
            open
            onOpenChange={(open) => {
                if (!open && !command.isPending) onClose()
            }}
            pending={command.isPending}
            title={label}
            description={
                action === "close"
                    ? terminatePaidAuthorization
                        ? "请核对影响并填写终止付款授权的原因。"
                        : "请核对释放金额与业务影响，填写关闭原因后确认。"
                    : "撤回后可修改申请并重新提交财务审核，请填写撤回原因。"
            }
            actionLabel={label}
            confirmLabel={unknown ? "查询本次提交结果" : `确认${label}`}
            cancelLabel={unknown ? "暂时关闭" : "返回修改"}
            actionVariant="destructive"
            fromStatus={{
                label: requestStatusLabel[request.status],
                tone: requestStatusTone[request.status],
            }}
            toStatus={
                action === "close"
                    ? { label: "已关闭", tone: "neutral" }
                    : { label: "已撤回", tone: "neutral" }
            }
            summary={summary}
            irreversibleEffects={irreversibleEffects}
            confirmDisabled={!unknown && reasonInvalid}
            onConfirm={async () => {
                setConfirmError(null)
                if (!unknown && reasonInvalid) {
                    throw new Error(
                        `请填写操作原因（最多 ${DESTRUCTIVE_REASON_MAX_CHARS} 字）`,
                    )
                }
                const identity: RequestCommand = storedIdentity ?? {
                    expected_version: request.version,
                    reason: trimmedReason,
                    idempotency_key: `ppr-${action}:${crypto.randomUUID()}`,
                }
                onIdentityChange(identity)
                try {
                    await command.mutateAsync({
                        id: request.id,
                        action,
                        command: identity,
                    })
                    onIdentityChange(null)
                    onUnknownChange(false)
                    toast.add({
                        title: `${label}已完成`,
                        description: `${request.request_no} 状态已更新。`,
                        type: "success",
                    })
                    onClose()
                } catch (error) {
                    const isUnknown = isCommandOutcomeUnknown(error)
                    onUnknownChange(isUnknown)
                    if (!isUnknown) onIdentityChange(null)
                    setConfirmError(
                        getErrorMessage(error, `${label}未完成，请核对后重试`),
                    )
                    throw error
                }
            }}
            onConfirmError={() => undefined}
            formContent={
                <div className="space-y-3">
                    <form.Field name="reason">
                        {(field) => {
                            const fieldError = firstFieldError(
                                field.state.meta.errors,
                            )
                            const overLimit =
                                Array.from(field.state.value).length >
                                DESTRUCTIVE_REASON_MAX_CHARS
                            const showError =
                                (field.state.meta.isTouched || overLimit) &&
                                Boolean(fieldError)
                            return (
                                <ReasonTextareaField
                                    id={`ppr-${action}-reason`}
                                    name="reason"
                                    mode="chars"
                                    max={DESTRUCTIVE_REASON_MAX_CHARS}
                                    label="操作原因"
                                    placeholder={`请填写${label}原因`}
                                    required
                                    rows={3}
                                    value={field.state.value}
                                    disabled={command.isPending || unknown}
                                    error={showError ? fieldError : undefined}
                                    onChange={(next) =>
                                        field.handleChange(next)
                                    }
                                    onBlur={field.handleBlur}
                                    onCtrlEnterSubmit={() => {
                                        if (
                                            !command.isPending &&
                                            (unknown || !reasonInvalid)
                                        ) {
                                            document
                                                .getElementById(
                                                    `ppr-${action}-confirm`,
                                                )
                                                ?.click()
                                        }
                                    }}
                                />
                            )
                        }}
                    </form.Field>
                    {unknown ? (
                        <Alert variant="warning">
                            <AlertDescription>
                                操作结果暂无法确认，可点击「查询本次提交结果」核对，或点击「暂时关闭」稍后在页面顶部继续查询。
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    {confirmError ? (
                        <Alert variant="destructive">
                            <AlertDescription>{confirmError}</AlertDescription>
                        </Alert>
                    ) : null}
                </div>
            }
        />
    )
}

const reviewMoney = {
    maxScale: 4,
    outputScale: 4,
    allowNegative: true,
} as const

type PaymentReviewRisk = {
    id: string
    label: string
    reason: string
    rejectPhrase: string
    target: "sources" | "sales" | "account" | "amount"
    severe?: boolean
    confirmOnApprove?: boolean
}

function buildPaymentReview(request: PaymentRequest, historical = false) {
    const basis = paymentReviewBasis(request, historical)
    const sourceModel = buildPaymentSourceComparisonModel(request)
    const purchaseByAccount = new Map(
        sourceModel.purchases.map((entry) => [entry.payableAccountId, entry]),
    )
    const rows = request.lines.map((line) => {
        const lineBasis = paymentReviewBasis(
            { ...request, lines: [line] },
            !basis.current,
        )
        const amount = basis.current
            ? line.unpaid_amount
            : line.requested_amount
        const over = compareDecimal(amount, lineBasis.available, 4) > 0
        const sourceEntry = purchaseByAccount.get(line.payable_account_id)
        const prepayment =
            sourceEntry?.prepayment ??
            Boolean(
                line.prepay_gate ??
                (line.payment_term_code?.startsWith("PREPAY_") ||
                    /^(?:预付|先款|款到)/.test(line.payment_term_name.trim())),
            )
        return {
            line,
            sourceEntry,
            total: lineBasis.total,
            paid: lineBasis.paid,
            available: lineBasis.available,
            amount,
            over,
            prepayment,
            unfulfilledNonPrepay: Boolean(sourceEntry?.unfulfilledNonPrepay),
            earlyBeforeDueDate: Boolean(sourceEntry?.earlyBeforeDueDate),
            uninvoiced: Boolean(sourceEntry?.uninvoiced),
            invertedLineCount: sourceEntry?.invertedLineCount ?? 0,
        }
    })
    const risks: PaymentReviewRisk[] = []
    if (basis.exceeds) {
        risks.push({
            id: "over",
            label: "超过可申请余额",
            reason: "部分采购单的申请金额超过可申请余额。",
            rejectPhrase: "申请金额超过采购单可申请余额，请调整后重新提交。",
            target: "sources",
            severe: true,
            confirmOnApprove: true,
        })
    }
    if (
        request.execution_method.type === "bank_transfer" &&
        (!request.payment_recipient?.bank_account_id ||
            !request.payment_recipient.version ||
            !request.payment_recipient.account_number_masked ||
            request.payment_recipient.account_number_masked === "未记录")
    ) {
        risks.push({
            id: "account",
            label: "缺少收款账号",
            reason: "银行付款申请缺少完整的收款账户。",
            rejectPhrase: "请补齐并核实供应商收款账户后重新提交。",
            target: "account",
            severe: true,
            confirmOnApprove: true,
        })
    }
    if (sourceModel.summary.invertedLineCount > 0) {
        risks.push({
            id: "margin",
            label: `采销单价倒挂 (${sourceModel.summary.invertedLineCount})`,
            reason: "部分采购商品含税单价高于对应销售成交单价，请核对采销毛利与定价依据。",
            rejectPhrase:
                "采购单价高于销售成交单价，请核实采购价格与毛利依据后重新提交。",
            target: "sources",
            severe: true,
            confirmOnApprove: true,
        })
    }
    if (rows.some((row) => row.unfulfilledNonPrepay)) {
        risks.push({
            id: "unfulfilled",
            label: "未履约提前请款",
            reason: "部分非先款条件的采购单尚未履约即发起付款申请，请核对提前付款依据。",
            rejectPhrase:
                "采购单约定非先款条件且尚未履约，请待履约验收或补充说明后再申请。",
            target: "sources",
        })
    }
    if (rows.some((row) => row.prepayment)) {
        risks.push({
            id: "prepayment",
            label: "先款门禁",
            reason: "部分采购单约定先行付款，请核对预付金额与履约依据。",
            rejectPhrase: "请补充预付比例、付款节点及履约依据后重新提交。",
            target: "sources",
            confirmOnApprove: true,
        })
    }
    if (rows.some((row) => row.earlyBeforeDueDate)) {
        risks.push({
            id: "early-due",
            label: "早于应付到期日",
            reason: "希望付款日早于部分采购单的应付到期日，请核对是否需要提前付款。",
            rejectPhrase:
                "希望付款日早于约定到期日，请核对付款时间后重新提交。",
            target: "sources",
        })
    }
    if (sourceModel.summary.uncollectedSalesCount > 0) {
        risks.push({
            id: "uncollected",
            label: "客户尚未回款",
            reason: "关联销售单客户尚未回款，本次付款可能产生资金垫资。",
            rejectPhrase:
                "关联销售单客户尚未回款，请核实回款进度与垫资安排后再申请。",
            target: "sales",
        })
    }
    if (sourceModel.summary.uninvoicedPurchaseCount > 0) {
        risks.push({
            id: "uninvoiced",
            label: "尚未收票",
            reason: "部分采购单尚未登记进项发票，请核对收票安排或发票附件。",
            rejectPhrase:
                "尚未收到供应商进项发票，请补充发票或说明收票时间后重新提交。",
            target: "sources",
        })
    }
    if (sourceModel.summary.noContractSalesCount > 0) {
        risks.push({
            id: "no-contract",
            label: "销售无合同",
            reason: "关联销售单缺少正式合同编号，请核对销售凭证附件。",
            rejectPhrase:
                "关联销售单缺少正式合同依据，请补充合同或凭证附件后重新提交。",
            target: "sales",
        })
    }
    if (compareDecimal(request.total_amount, "100000", 4) >= 0) {
        risks.push({
            id: "large",
            label: "大额付款",
            reason: "本次申请达到大额复核阈值（≥ ¥100,000.00）。",
            rejectPhrase: "请补充大额付款依据及金额拆分说明。",
            target: "amount",
            confirmOnApprove: true,
        })
    }
    if (rows.some(({ line }) => line.source_changed)) {
        risks.push({
            id: "source",
            label: "付款依据变更",
            reason: "采购或收款依据已发生变化，请逐项核对。",
            rejectPhrase: "付款依据已变化，请按最新采购及收款资料重新提交。",
            target: "sources",
            confirmOnApprove: true,
        })
    }
    return { basis, sourceModel, rows, risks }
}

const LOCATE_HIGHLIGHT_MS = 2200

export function PaymentRequestTaskReview({
    request,
    account,
    revealedRecipient,
    approval,
    idPrefix,
    submissionVersion,
    review = buildPaymentReview(request, submissionVersion != null),
    approvalRoundNo = request.approval?.instance?.current_round_no,
    resubmission,
    workItemId,
    onSelectFile,
    onOpenPaymentRecords,
    onInspectSource,
    locatePayableRequest,
    activeFileId,
    hideEmbeddedMaterials = false,
}: {
    request: PaymentRequest
    account: ReactNode
    revealedRecipient?: RevealedPaymentRecipient | null
    approval: ReactNode
    idPrefix: string
    review?: ReturnType<typeof buildPaymentReview>
    approvalRoundNo?: number
    resubmission?: ReactNode
    submissionVersion?: number
    workItemId?: string
    onSelectFile?: (fileId: string) => void
    onOpenPaymentRecords?: () => void
    onInspectSource?: (target: PaymentSourceInspectTarget) => void
    locatePayableRequest?: { payableAccountId: string; seq: number } | null
    activeFileId?: string
    hideEmbeddedMaterials?: boolean
}) {
    const { basis, sourceModel, rows, risks } = review
    const [riskOnly, setRiskOnly] = useState(false)
    const [search, setSearch] = useState("")
    const [page, setPage] = useState(1)
    const [pageSize, setPageSize] = useState(APPROVAL_TABLE_DEFAULT_PAGE_SIZE)
    const [openSourceId, setOpenSourceId] = useState<string>()
    const [locatedId, setLocatedId] = useState<string>()
    const [paperTarget, setPaperTarget] =
        useState<PaymentSourcePaperTarget | null>(null)
    const [historyOpen, setHistoryOpen] = useState(false)
    const [paymentHistoryOpen, setPaymentHistoryOpen] = useState(false)
    const locateTimerRef = useRef<number | null>(null)
    const scrollFrameRef = useRef<number | null>(null)
    const { names: unitNames } = useProductUnitNames(
        [],
        rows.some((row) => row.line.purchase_items.length > 0),
    )

    useEffect(() => {
        return () => {
            if (locateTimerRef.current !== null) {
                window.clearTimeout(locateTimerRef.current)
            }
            if (scrollFrameRef.current !== null) {
                window.cancelAnimationFrame(scrollFrameRef.current)
            }
        }
    }, [])

    const bank = request.execution_method.type === "bank_transfer"
    const recipientAccountName =
        request.payment_recipient?.account_name?.trim() || ""
    const recipientAccountNameMissing =
        !recipientAccountName || recipientAccountName === "未记录"
    const bankName =
        revealedRecipient?.bank_name?.trim() ||
        request.payment_recipient?.bank_name?.trim() ||
        ""
    const branchName =
        revealedRecipient?.bank_branch_name?.trim() ||
        request.payment_recipient?.bank_branch_name?.trim() ||
        ""
    const bankDisplay =
        bankName && bankName !== "未记录"
            ? branchName && branchName !== bankName
                ? `${bankName} · ${branchName}`
                : bankName
            : branchName || "未记录"
    const paymentTerms = [
        ...new Set(request.lines.map((line) => line.payment_term_name)),
    ].join("、")
    const paidRate =
        compareDecimal(basis.total, "0", 4) > 0
            ? divideFixed(
                  multiplyFixed(
                      clampZeroFixed(basis.paid, reviewMoney),
                      "100",
                      {
                          leftMaxScale: 4,
                          rightMaxScale: 0,
                          outputScale: 4,
                      },
                  ),
                  basis.total,
                  {
                      numeratorMaxScale: 4,
                      denominatorMaxScale: 4,
                      outputScale: 1,
                  },
              )
            : "0"
    const riskRows = rows.filter(
        ({
            over,
            prepayment,
            unfulfilledNonPrepay,
            earlyBeforeDueDate,
            uninvoiced,
            invertedLineCount,
            line,
        }) =>
            over ||
            prepayment ||
            unfulfilledNonPrepay ||
            earlyBeforeDueDate ||
            uninvoiced ||
            invertedLineCount > 0 ||
            line.source_changed,
    )
    const lineSearch = search.trim().toLowerCase()
    const filtered = (riskOnly ? riskRows : rows).filter(
        ({ line, sourceEntry }) =>
            [
                line.purchase_order_no,
                line.payment_term_name,
                ...line.purchase_items.map((item) => item.item_name),
                ...(sourceEntry?.linkedSales.flatMap((s) => [
                    s.salesOrderNo,
                    s.customerName,
                ]) ?? []),
            ].some((value) => value.toLowerCase().includes(lineSearch)),
    )
    const pageCount = Math.max(1, Math.ceil(filtered.length / pageSize))
    const resolvedPage = Math.min(page, pageCount)
    const visible = filtered.slice(
        (resolvedPage - 1) * pageSize,
        resolvedPage * pageSize,
    )
    const hasActiveFilter = riskOnly || Boolean(lineSearch)
    const sourceId = `${idPrefix}-sources`
    const salesSectionId = `${idPrefix}-sales`
    const hasSevereRisk = risks.some((risk) => risk.severe)
    const historySummary = summarizePaymentReviewHistory(request)

    const openPurchasePaper = (entry: PaymentPurchaseSourceEntry) => {
        setPaperTarget({
            kind: "purchase",
            number: entry.purchaseOrderNo,
            version: entry.version,
            snapshot: entry.snapshot,
            fulfillment: entry.line.current_fulfillment
                ? (fulfillmentLabel[entry.line.current_fulfillment] ??
                  entry.line.current_fulfillment)
                : null,
            invoicedTotal: entry.invoicedTotal,
            invoiceableTotal: entry.invoiceableTotal,
        })
    }

    const openSalesPaper = (entry: PaymentSalesSourceEntry) => {
        setPaperTarget({
            kind: "sales",
            snapshot: entry.snapshot,
            paymentTermName: entry.paymentTermName,
            receivedTotal: entry.receivedTotal,
            receivableGrossTotal: entry.receivableGrossTotal,
            salesInvoicedTotal: entry.salesInvoicedTotal,
        })
    }

    const inspectPurchase = (
        entry: PaymentPurchaseSourceEntry,
        openPaper = false,
    ) => {
        if (openPaper || !onInspectSource) {
            openPurchasePaper(entry)
            return
        }
        onInspectSource({
            mode: "purchase",
            purchaseOrderId: entry.purchaseOrderId,
        })
    }

    const inspectSales = (
        entry: PaymentSalesSourceEntry,
        mode: "sales" | "compare" = "sales",
        openPaper = false,
    ) => {
        if (openPaper || !onInspectSource) {
            openSalesPaper(entry)
            return
        }
        onInspectSource({
            mode,
            salesRevisionId: entry.revisionId,
        })
    }

    const scrollAndPulse = (focusId: string) => {
        setLocatedId(focusId)
        if (locateTimerRef.current !== null) {
            window.clearTimeout(locateTimerRef.current)
        }
        locateTimerRef.current = window.setTimeout(() => {
            locateTimerRef.current = null
            setLocatedId(undefined)
        }, LOCATE_HIGHLIGHT_MS)

        if (scrollFrameRef.current !== null) {
            window.cancelAnimationFrame(scrollFrameRef.current)
        }
        scrollFrameRef.current = window.requestAnimationFrame(() => {
            scrollFrameRef.current = window.requestAnimationFrame(() => {
                scrollFrameRef.current = null
                const element = document.getElementById(focusId)
                if (!element) return
                const reducedMotion = window.matchMedia(
                    "(prefers-reduced-motion: reduce)",
                ).matches
                element.scrollIntoView({
                    behavior: reducedMotion ? "auto" : "smooth",
                    block: "center",
                })
                element.focus({ preventScroll: true })
            })
        })
    }

    useEffect(() => {
        if (!locatePayableRequest) return
        const targetIndex = rows.findIndex(
            (row) =>
                row.line.payable_account_id ===
                locatePayableRequest.payableAccountId,
        )
        if (targetIndex < 0) return
        setSearch("")
        setRiskOnly(false)
        setPage(Math.floor(targetIndex / pageSize) + 1)
        setOpenSourceId(locatePayableRequest.payableAccountId)
        scrollAndPulse(
            `${sourceId}-${toAutomationIdSegment(locatePayableRequest.payableAccountId)}-toggle`,
        )
    }, [locatePayableRequest, pageSize, rows, sourceId])

    const focusTarget = (target: string, kind?: string) => {
        const matchedRisk =
            target === "sources"
                ? (riskRows.find(
                      ({
                          over,
                          prepayment,
                          unfulfilledNonPrepay,
                          earlyBeforeDueDate,
                          uninvoiced,
                          invertedLineCount,
                          line,
                      }) =>
                          (kind === "over" && over) ||
                          (kind === "prepayment" && prepayment) ||
                          (kind === "unfulfilled" && unfulfilledNonPrepay) ||
                          (kind === "early-due" && earlyBeforeDueDate) ||
                          (kind === "uninvoiced" && uninvoiced) ||
                          (kind === "margin" && invertedLineCount > 0) ||
                          (kind === "source" && line.source_changed),
                  ) ?? riskRows[0])
                : undefined
        const focusId =
            target === "sources"
                ? matchedRisk
                    ? `${sourceId}-${toAutomationIdSegment(matchedRisk.line.payable_account_id)}-toggle`
                    : sourceId
                : target === "sales"
                  ? salesSectionId
                  : `${idPrefix}-${target}`
        if (target === "sources") {
            setSearch("")
            if (riskRows.length > 0) {
                setRiskOnly(true)
            }
            const nextIndex = matchedRisk ? riskRows.indexOf(matchedRisk) : 0
            setPage(nextIndex >= 0 ? Math.floor(nextIndex / pageSize) + 1 : 1)
        }
        scrollAndPulse(focusId)
    }

    const riskActions = [
        ...(riskRows.length > 0
            ? [
                  {
                      id: "risk-all",
                      buttonId: `${idPrefix}-risk-all`,
                      label: "仅看风险项",
                      count: riskRows.length,
                      onClick: () => focusTarget("sources"),
                  },
              ]
            : []),
        ...(onInspectSource &&
        (sourceModel.purchases.length > 0 || sourceModel.sales.length > 0)
            ? [
                  {
                      id: "source-compare",
                      buttonId: `${idPrefix}-risk-source-compare`,
                      label: "采销对照",
                      onClick: () => onInspectSource({ mode: "compare" }),
                  },
              ]
            : []),
        ...(basis.exceeds && submissionVersion == null && onOpenPaymentRecords
            ? [
                  {
                      id: "payment-records",
                      buttonId: `${idPrefix}-risk-payment-records`,
                      label: "查看付款与占用",
                      count:
                          historySummary.totalCount > 0
                              ? historySummary.totalCount
                              : undefined,
                      onClick: onOpenPaymentRecords,
                  },
              ]
            : []),
    ]

    const routingNumber =
        revealedRecipient?.bank_routing_number?.trim() ||
        request.payment_recipient?.bank_routing_number?.trim() ||
        ""
    const showFinanceProgressKpi = Boolean(
        sourceModel.sales.length > 0 || sourceModel.summary.hasInvoiceData,
    )

    return (
        <div className="min-w-0 space-y-4 bg-card pb-4 pt-3">
            {Math.max(approvalRoundNo ?? 0, request.submission_version) >= 2
                ? resubmission
                : null}

            {risks.length > 0 && (
                <TaskRiskSummaryBar
                    aria-label="付款风险"
                    severity={hasSevereRisk ? "destructive" : "warning"}
                    leadLabel="付款风险"
                    items={risks.map((risk) => ({
                        id: risk.id,
                        buttonId: `${idPrefix}-risk-${risk.id}`,
                        label: risk.label,
                        onClick: () => focusTarget(risk.target, risk.id),
                    }))}
                    actions={riskActions.length > 0 ? riskActions : undefined}
                />
            )}

            <DecisionKpiBar
                columns={showFinanceProgressKpi ? 4 : 3}
                ariaLabel="付款申请关键指标"
            >
                <DecisionKpiCell
                    id={`${idPrefix}-amount`}
                    label="本次申请付款金额"
                    basis="含税"
                    emphasis="primary"
                    value={
                        <MoneyValue
                            value={request.total_amount}
                            size="section"
                            display="exact"
                        />
                    }
                    formulaTooltip="本次申请各采购单分配金额之和，按本次提交的申请口径展示。"
                    formulaTooltipId={`${idPrefix}-amount-formula`}
                    formulaTooltipLabel="本次申请付款金额计算口径"
                    footnote={
                        <>
                            含税 · <span className="num">{rows.length}</span>{" "}
                            张采购单
                            {sourceModel.sales.length > 0 ? (
                                <>
                                    {" "}
                                    ·{" "}
                                    <span className="num">
                                        {sourceModel.sales.length}
                                    </span>{" "}
                                    张销售单
                                </>
                            ) : null}
                        </>
                    }
                    className={cn(
                        "scroll-mt-16 rounded-md px-1.5 py-1 -mx-1.5 -my-1 transition-colors",
                        locatedId === `${idPrefix}-amount` &&
                            "bg-info-soft/40 ring-1 ring-info-border motion-safe:animate-pulse",
                    )}
                />
                <DecisionKpiCell
                    id={`${idPrefix}-available`}
                    label="可申请余额"
                    basis="采购未结 − 占用"
                    emphasis="secondary"
                    value={
                        <MoneyValue
                            value={basis.available}
                            size="compact"
                            display="exact"
                        />
                    }
                    formulaTooltip="采购未结余额减去其他申请占用。付款进度按采购已结算额除以采购总额计算。"
                    formulaTooltipId={`${idPrefix}-available-formula`}
                    formulaTooltipLabel="可申请余额计算口径"
                    extra={
                        <div
                            aria-hidden="true"
                            className="h-1.5 overflow-hidden rounded-full bg-muted"
                        >
                            <div
                                className="h-full rounded-full bg-primary"
                                style={{
                                    width: `${minFixed(paidRate, "100", { maxScale: 1, outputScale: 1 })}%`,
                                }}
                            />
                        </div>
                    }
                    footnote={
                        <>
                            <span>
                                {basis.current ? "当前" : "提交时"} · 采购总额{" "}
                                <MoneyValue
                                    value={basis.total}
                                    display="exact"
                                />{" "}
                                · 已结算{" "}
                                <RateValue
                                    value={paidRate}
                                    precision={1}
                                    className="text-muted-foreground"
                                />
                            </span>
                            {hideEmbeddedMaterials &&
                            submissionVersion == null &&
                            onOpenPaymentRecords &&
                            (basis.exceeds || historySummary.totalCount > 0) ? (
                                <button
                                    id={`${idPrefix}-available-open-records`}
                                    type="button"
                                    className="cursor-pointer font-medium text-primary underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                    onClick={onOpenPaymentRecords}
                                >
                                    付款与占用
                                    {historySummary.totalCount > 0
                                        ? ` (${historySummary.totalCount})`
                                        : ""}
                                </button>
                            ) : null}
                        </>
                    }
                />
                <DecisionKpiCell
                    id={`${idPrefix}-unpaid`}
                    label="本申请剩余待付"
                    basis="申请 − 已结"
                    emphasis="secondary"
                    fillThreeColMidRow={!showFinanceProgressKpi}
                    value={
                        <MoneyValue
                            value={request.unpaid_amount}
                            size="compact"
                            display="exact"
                        />
                    }
                    formulaTooltip="申请金额减去已结算金额与已关闭金额。"
                    formulaTooltipId={`${idPrefix}-unpaid-formula`}
                    formulaTooltipLabel="本申请剩余待付计算口径"
                    footnote={
                        <>
                            已结算{" "}
                            <MoneyValue
                                value={request.paid_amount}
                                display="exact"
                            />
                            {compareDecimal(request.closed_amount, "0", 4) >
                                0 && (
                                <>
                                    {" "}
                                    · 已关闭{" "}
                                    <MoneyValue
                                        value={request.closed_amount}
                                        display="exact"
                                    />
                                </>
                            )}
                        </>
                    }
                />
                {showFinanceProgressKpi ? (
                    <DecisionKpiCell
                        id={`${idPrefix}-sales-invoice`}
                        label="回款与进项收票"
                        basis="客户回款 / 进项收票"
                        emphasis="secondary"
                        value={
                            sourceModel.summary.hasReceivableData ? (
                                <MoneyValue
                                    value={
                                        sourceModel.summary
                                            .totalCustomerReceived
                                    }
                                    size="compact"
                                    display="exact"
                                />
                            ) : sourceModel.summary.totalSalesGross != null ? (
                                <MoneyValue
                                    value={sourceModel.summary.totalSalesGross}
                                    size="compact"
                                    display="exact"
                                />
                            ) : (
                                <MoneyValue
                                    value={sourceModel.summary.totalInvoiced}
                                    size="compact"
                                    display="exact"
                                />
                            )
                        }
                        formulaTooltip="主值展示关联销售单客户已回款额（未生成应收时展示销售含税总额）；下方并列展示客户回款率与采购进项收票进度。"
                        formulaTooltipId={`${idPrefix}-sales-invoice-formula`}
                        formulaTooltipLabel="回款与进项收票计算口径"
                        extra={
                            sourceModel.summary.hasReceivableData ? (
                                <div
                                    aria-hidden="true"
                                    className="h-1.5 overflow-hidden rounded-full bg-muted"
                                >
                                    <div
                                        className={cn(
                                            "h-full rounded-full",
                                            sourceModel.summary
                                                .uncollectedSalesCount > 0
                                                ? "bg-warning"
                                                : "bg-success",
                                        )}
                                        style={{
                                            width: `${minFixed(sourceModel.summary.customerReceivedRatePercent ?? "0", "100", { maxScale: 1, outputScale: 1 })}%`,
                                        }}
                                    />
                                </div>
                            ) : undefined
                        }
                        footnote={
                            <>
                                <span>
                                    {sourceModel.summary.hasReceivableData ? (
                                        <>
                                            回款{" "}
                                            <RateValue
                                                value={
                                                    sourceModel.summary
                                                        .customerReceivedRatePercent ??
                                                    "0"
                                                }
                                                precision={1}
                                                className={
                                                    sourceModel.summary
                                                        .uncollectedSalesCount >
                                                    0
                                                        ? "font-medium text-warning-soft-foreground"
                                                        : "text-muted-foreground"
                                                }
                                            />
                                        </>
                                    ) : sourceModel.summary.totalSalesGross !=
                                      null ? (
                                        "销售总额 · 未建应收"
                                    ) : null}
                                    {sourceModel.summary.hasInvoiceData ? (
                                        <>
                                            {sourceModel.summary
                                                .hasReceivableData ||
                                            sourceModel.summary
                                                .totalSalesGross != null
                                                ? " · "
                                                : ""}
                                            已收票{" "}
                                            <MoneyValue
                                                value={
                                                    sourceModel.summary
                                                        .totalInvoiced
                                                }
                                                display="exact"
                                            />
                                        </>
                                    ) : null}
                                </span>
                                {onInspectSource ? (
                                    <button
                                        id={`${idPrefix}-kpi-open-sources`}
                                        type="button"
                                        className="cursor-pointer font-medium text-primary underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                        onClick={() =>
                                            onInspectSource({
                                                mode: "compare",
                                            })
                                        }
                                    >
                                        采销对照
                                    </button>
                                ) : null}
                            </>
                        }
                    />
                ) : null}
            </DecisionKpiBar>

            <WorkspaceFactGroup
                id={`${idPrefix}-account`}
                highlighted={locatedId === `${idPrefix}-account`}
                title={bank ? "付款与收款账户" : "付款与预存款账户"}
            >
                <WorkspaceFactGrid
                    columns={bank ? 3 : 2}
                    ariaLabel={bank ? "付款与收款账户" : "付款与预存款账户"}
                >
                    <WorkspaceFactItem
                        label="我方付款主体"
                        value={request.our_company_name}
                    />
                    <WorkspaceFactItem
                        label="付款方式"
                        value={bank ? "银行付款" : "供应商预存款"}
                    />
                    <WorkspaceFactItem
                        label="希望付款日"
                        value={request.desired_payment_date}
                        numeric
                        selectable
                    />
                    {bank ? (
                        <>
                            <WorkspaceFactItem
                                label="收款户名"
                                value={recipientAccountName || "未记录"}
                                tone={
                                    recipientAccountNameMissing
                                        ? "destructive"
                                        : "default"
                                }
                            />
                            <WorkspaceFactItem
                                label="开户行"
                                tone={
                                    bankDisplay === "未记录"
                                        ? "destructive"
                                        : "default"
                                }
                            >
                                <div className="space-y-0.5">
                                    <div>{bankDisplay}</div>
                                    {routingNumber || revealedRecipient ? (
                                        <p
                                            className={cn(
                                                "num text-xs font-normal",
                                                routingNumber
                                                    ? "select-all text-muted-foreground"
                                                    : "font-medium text-warning-soft-foreground",
                                            )}
                                        >
                                            联行号：{routingNumber || "未填写"}
                                        </p>
                                    ) : null}
                                </div>
                            </WorkspaceFactItem>
                            <WorkspaceFactItem label="收款账号" numeric>
                                {account}
                            </WorkspaceFactItem>
                        </>
                    ) : (
                        <WorkspaceFactItem
                            label="预存款账户"
                            numeric
                            value={
                                request.deposit_account?.identity
                                    .external_account_ref
                                    ? `人民币预存款 · ****${request.deposit_account.identity.external_account_ref.slice(-4)}`
                                    : "账户已冻结"
                            }
                        />
                    )}
                </WorkspaceFactGrid>
            </WorkspaceFactGroup>

            <WorkspaceFactGroup divider title="申请信息">
                <WorkspaceFactGrid columns={3} ariaLabel="申请信息">
                    <WorkspaceFactItem
                        label="供应商"
                        value={request.supplier_name}
                    />
                    <WorkspaceFactItem
                        label="申请人"
                        value={request.applicant_name}
                    />
                    <WorkspaceFactItem
                        label="付款条件"
                        value={paymentTerms || "未标注付款条件"}
                        tone={paymentTerms ? "default" : "muted"}
                    />
                    <WorkspaceFactItem
                        label="申请说明"
                        value={request.description}
                        span="full"
                    />
                    {request.status === "closed" && request.close_reason ? (
                        <WorkspaceFactItem
                            label="关闭原因"
                            value={request.close_reason}
                            span="full"
                        />
                    ) : null}
                    {request.status === "withdrawn" &&
                    request.withdraw_reason ? (
                        <WorkspaceFactItem
                            label="撤回原因"
                            value={request.withdraw_reason}
                            span="full"
                        />
                    ) : null}
                </WorkspaceFactGrid>
            </WorkspaceFactGroup>

            {sourceModel.sales.length > 0 ? (
                <WorkspaceFactGroup
                    id={salesSectionId}
                    divider
                    highlighted={locatedId === salesSectionId}
                    ariaLabel="关联销售单"
                    title={
                        <span className="inline-flex flex-wrap items-baseline gap-2">
                            <span>关联销售单</span>
                            <span className="num text-xs font-normal text-muted-foreground">
                                共 {sourceModel.sales.length} 笔
                            </span>
                        </span>
                    }
                >
                    <ul className="divide-y divide-border/50 text-body-compact font-normal">
                        {sourceModel.sales.map((sales) => {
                            const sSeg = toAutomationIdSegment(sales.revisionId)
                            const statusText = salesStatusLabel(sales.status)
                            return (
                                <li
                                    key={sales.revisionId}
                                    className="flex flex-col gap-2 py-2.5 first:pt-0 last:pb-0 @[640px]/payment-request:flex-row @[640px]/payment-request:items-start @[640px]/payment-request:justify-between @[640px]/payment-request:gap-4"
                                >
                                    <div className="min-w-0 flex-1 space-y-1">
                                        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                                            <span className="num select-all text-body-compact font-semibold text-foreground">
                                                {sales.salesOrderNo}
                                            </span>
                                            <span className="num text-xs text-muted-foreground">
                                                V{sales.revisionNo}
                                            </span>
                                            <span
                                                aria-hidden="true"
                                                className="text-xs text-muted-foreground/60"
                                            >
                                                ·
                                            </span>
                                            <span className="text-body-compact font-medium text-foreground">
                                                {sales.customerName}
                                            </span>
                                            {sales.contractNo ? (
                                                <span className="num inline-flex items-center gap-1 text-xs text-muted-foreground">
                                                    <FileCheck2Icon
                                                        aria-hidden="true"
                                                        className="size-3 shrink-0"
                                                    />
                                                    {sales.contractNo}
                                                </span>
                                            ) : (
                                                <Badge variant="neutral">
                                                    无合同
                                                </Badge>
                                            )}
                                            {statusText ? (
                                                <StatusBadge
                                                    tone="neutral"
                                                    label={statusText}
                                                />
                                            ) : null}
                                            {sales.uncollected ? (
                                                <StatusBadge
                                                    tone="warning"
                                                    label="客户未回款"
                                                />
                                            ) : null}
                                        </div>
                                        <div className="num flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
                                            <span>
                                                销售含税{" "}
                                                <MoneyValue
                                                    display="exact"
                                                    value={sales.totals.gross}
                                                />
                                            </span>
                                            {sales.paymentTermName ? (
                                                <>
                                                    <span aria-hidden="true">
                                                        ·
                                                    </span>
                                                    <span>
                                                        客户条件{" "}
                                                        {sales.paymentTermName}
                                                    </span>
                                                </>
                                            ) : null}
                                            {sales.hasReceivableAccounts &&
                                            sales.receivedTotal != null ? (
                                                <>
                                                    <span aria-hidden="true">
                                                        ·
                                                    </span>
                                                    <span
                                                        className={cn(
                                                            sales.uncollected &&
                                                                "font-medium text-warning-soft-foreground",
                                                        )}
                                                    >
                                                        已回款{" "}
                                                        <MoneyValue
                                                            display="exact"
                                                            value={
                                                                sales.receivedTotal
                                                            }
                                                            inheritColor
                                                        />
                                                        {sales.receivedRatePercent !=
                                                        null
                                                            ? ` (${sales.receivedRatePercent}%)`
                                                            : ""}
                                                    </span>
                                                </>
                                            ) : null}
                                            {sales.salesInvoicedTotal !=
                                            null ? (
                                                <>
                                                    <span aria-hidden="true">
                                                        ·
                                                    </span>
                                                    <span>
                                                        销项开票{" "}
                                                        <MoneyValue
                                                            display="exact"
                                                            value={
                                                                sales.salesInvoicedTotal
                                                            }
                                                        />
                                                    </span>
                                                </>
                                            ) : null}
                                            {sales.linkedPurchaseOrderIds
                                                .length > 0 ? (
                                                <>
                                                    <span aria-hidden="true">
                                                        ·
                                                    </span>
                                                    <span>
                                                        关联本申请{" "}
                                                        {
                                                            sales
                                                                .linkedPurchaseOrderIds
                                                                .length
                                                        }{" "}
                                                        张采购
                                                    </span>
                                                </>
                                            ) : null}
                                        </div>
                                    </div>
                                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                        {onInspectSource ? (
                                            <Button
                                                id={`${idPrefix}-sales-compare-${sSeg}`}
                                                type="button"
                                                variant="ghost"
                                                size="xs"
                                                className={
                                                    detailWorkspaceStyles.inlineLinkButton
                                                }
                                                onClick={() =>
                                                    inspectSales(
                                                        sales,
                                                        "compare",
                                                    )
                                                }
                                            >
                                                采销对照
                                            </Button>
                                        ) : null}
                                        <Button
                                            id={`${idPrefix}-sales-view-${sSeg}`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            className={
                                                detailWorkspaceStyles.subtleButton
                                            }
                                            onClick={() =>
                                                inspectSales(sales, "sales")
                                            }
                                        >
                                            <FileTextIcon aria-hidden="true" />
                                            查看销售单
                                        </Button>
                                        {onInspectSource ? (
                                            <Button
                                                id={`${idPrefix}-sales-paper-${sSeg}`}
                                                type="button"
                                                variant="ghost"
                                                size="xs"
                                                aria-label={`纸质预览销售单 ${sales.salesOrderNo}`}
                                                className={
                                                    detailWorkspaceStyles.quietButton
                                                }
                                                onClick={() =>
                                                    inspectSales(
                                                        sales,
                                                        "sales",
                                                        true,
                                                    )
                                                }
                                            >
                                                <Maximize2Icon aria-hidden="true" />
                                            </Button>
                                        ) : null}
                                    </div>
                                </li>
                            )
                        })}
                    </ul>
                </WorkspaceFactGroup>
            ) : null}

            <WorkspaceFactGroup
                id={sourceId}
                divider
                highlighted={locatedId === sourceId}
                ariaLabel="来源采购与应付依据"
                title={
                    <span className="inline-flex flex-wrap items-baseline gap-2">
                        <span>来源采购与应付依据</span>
                        <span className="num text-xs font-normal text-muted-foreground">
                            共 {rows.length} 项
                        </span>
                    </span>
                }
            >
                <ApprovalLineFilterBar
                    idPrefix={sourceId}
                    totalCount={rows.length}
                    filteredCount={filtered.length}
                    riskCount={riskRows.length}
                    hasHighRisk={riskRows.some(
                        (row) => row.over || row.invertedLineCount > 0,
                    )}
                    riskOnly={riskOnly}
                    onRiskOnlyChange={(next) => {
                        setRiskOnly(next)
                        setPage(1)
                    }}
                    search={search}
                    onSearchChange={(next) => {
                        setSearch(next)
                        setPage(1)
                    }}
                    onClearFilters={() => {
                        setSearch("")
                        setRiskOnly(false)
                        setPage(1)
                    }}
                    searchPlaceholder="搜索采购单号、销售单号、客户或商品"
                    ariaLabel="来源采购筛选"
                />
                <Table
                    data-density="comfortable"
                    aria-label="来源采购与应付依据"
                >
                    <TableHeader className="bg-surface-sunken [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                        <TableRow>
                            <TableHead scope="col" className="min-w-52">
                                采购单与履约
                            </TableHead>
                            <TableHead scope="col" className="w-36">
                                付款条件 / 到期日
                            </TableHead>
                            <TableHead
                                scope="col"
                                data-align="end"
                                className="w-40"
                            >
                                采购总额 / 已结 / 收票
                            </TableHead>
                            <TableHead
                                scope="col"
                                data-align="end"
                                className="w-28"
                            >
                                可申请余额
                            </TableHead>
                            <TableHead
                                scope="col"
                                data-align="end"
                                className="w-28"
                            >
                                {basis.current ? "申请未付" : "本次申请"}
                            </TableHead>
                        </TableRow>
                    </TableHeader>
                    <TableBody className="[&_tr]:border-border/60 [&_tr:last-child]:border-0">
                        {visible.map(
                            ({
                                line,
                                sourceEntry,
                                total,
                                paid,
                                available,
                                amount,
                                over,
                                prepayment,
                                unfulfilledNonPrepay,
                                earlyBeforeDueDate,
                                uninvoiced,
                                invertedLineCount,
                            }) => {
                                const lineId = `${sourceId}-${toAutomationIdSegment(line.payable_account_id)}`
                                const isOpen =
                                    openSourceId === line.payable_account_id
                                const hasSevereRowRisk =
                                    over || invertedLineCount > 0
                                const hasRisk =
                                    hasSevereRowRisk ||
                                    prepayment ||
                                    unfulfilledNonPrepay ||
                                    earlyBeforeDueDate ||
                                    uninvoiced ||
                                    line.source_changed
                                const isRowLocated =
                                    locatedId === `${lineId}-toggle`
                                const primarySales = sourceEntry?.linkedSales[0]
                                const matchedSalesEntry = primarySales
                                    ? sourceModel.sales.find(
                                          (s) =>
                                              s.revisionId ===
                                              primarySales.salesRevisionId,
                                      )
                                    : undefined
                                return (
                                    <Fragment key={line.payable_account_id}>
                                        <TableRow
                                            className={cn(
                                                (hasRisk || isOpen) &&
                                                    "border-b-0",
                                                isRowLocated &&
                                                    "bg-info-soft/25 ring-1 ring-inset ring-info-border motion-safe:animate-pulse",
                                            )}
                                        >
                                            <TableCell className="whitespace-normal">
                                                <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
                                                    <Button
                                                        id={`${lineId}-toggle`}
                                                        type="button"
                                                        variant="ghost"
                                                        size="xs"
                                                        className="-ml-1.5 h-auto max-w-full justify-start gap-1.5 scroll-mt-16 px-1.5 py-0.5 text-left text-body-compact font-medium text-foreground whitespace-normal wrap-anywhere data-[located=true]:bg-info-soft/50 data-[located=true]:ring-1 data-[located=true]:ring-info-border"
                                                        aria-expanded={isOpen}
                                                        aria-controls={lineId}
                                                        data-located={
                                                            isRowLocated
                                                                ? "true"
                                                                : undefined
                                                        }
                                                        onClick={() =>
                                                            setOpenSourceId(
                                                                isOpen
                                                                    ? undefined
                                                                    : line.payable_account_id,
                                                            )
                                                        }
                                                    >
                                                        <ChevronRightIcon
                                                            aria-hidden="true"
                                                            className={cn(
                                                                "size-3.5 shrink-0 text-muted-foreground transition-transform",
                                                                isOpen &&
                                                                    "rotate-90",
                                                            )}
                                                        />
                                                        <span className="num">
                                                            {
                                                                line.purchase_order_no
                                                            }
                                                        </span>
                                                    </Button>
                                                    {sourceEntry ? (
                                                        <Button
                                                            id={`${lineId}-view-po`}
                                                            type="button"
                                                            variant="ghost"
                                                            size="xs"
                                                            className={
                                                                detailWorkspaceStyles.inlineLinkButton
                                                            }
                                                            onClick={() =>
                                                                inspectPurchase(
                                                                    sourceEntry,
                                                                )
                                                            }
                                                        >
                                                            查看采购单
                                                        </Button>
                                                    ) : null}
                                                </div>
                                                <p className="num mt-0.5 pl-5 text-xs text-muted-foreground">
                                                    V{line.purchase_version}
                                                    {line.current_fulfillment ? (
                                                        <span
                                                            className={cn(
                                                                unfulfilledNonPrepay &&
                                                                    "font-medium text-warning-soft-foreground",
                                                            )}
                                                        >
                                                            {" "}
                                                            ·{" "}
                                                            {fulfillmentLabel[
                                                                line
                                                                    .current_fulfillment
                                                            ] ?? "履约待核对"}
                                                        </span>
                                                    ) : null}
                                                    {line.purchase_items
                                                        .length > 0
                                                        ? ` · ${line.purchase_items.length} 项商品`
                                                        : null}
                                                </p>
                                                {primarySales ? (
                                                    <p className="num mt-0.5 pl-5 text-xs text-muted-foreground">
                                                        关联{" "}
                                                        {matchedSalesEntry ? (
                                                            <button
                                                                id={`${lineId}-view-so`}
                                                                type="button"
                                                                onClick={() =>
                                                                    inspectSales(
                                                                        matchedSalesEntry,
                                                                        "sales",
                                                                    )
                                                                }
                                                                className="cursor-pointer font-medium text-primary underline-offset-2 hover:underline focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                                            >
                                                                {
                                                                    primarySales.salesOrderNo
                                                                }
                                                            </button>
                                                        ) : (
                                                            primarySales.salesOrderNo
                                                        )}
                                                        {primarySales.customerName
                                                            ? ` · ${primarySales.customerName}`
                                                            : null}
                                                    </p>
                                                ) : null}
                                            </TableCell>
                                            <TableCell className="whitespace-normal text-foreground/85">
                                                <div>
                                                    {line.payment_term_name ||
                                                        "—"}
                                                </div>
                                                {sourceEntry?.earliestDueDate ? (
                                                    <p
                                                        className={cn(
                                                            "num mt-0.5 text-xs",
                                                            earlyBeforeDueDate
                                                                ? "font-medium text-warning-soft-foreground"
                                                                : "text-muted-foreground",
                                                        )}
                                                    >
                                                        到期{" "}
                                                        {
                                                            sourceEntry.earliestDueDate
                                                        }
                                                    </p>
                                                ) : null}
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="whitespace-normal"
                                            >
                                                <MoneyValue
                                                    display="exact"
                                                    value={total}
                                                />
                                                <p className="num mt-0.5 text-xs text-muted-foreground">
                                                    已结{" "}
                                                    <MoneyValue
                                                        display="exact"
                                                        value={paid}
                                                    />
                                                    {sourceEntry?.invoicedTotal !=
                                                    null ? (
                                                        <span
                                                            className={cn(
                                                                uninvoiced &&
                                                                    "text-warning-soft-foreground",
                                                            )}
                                                        >
                                                            {" "}
                                                            · 收票{" "}
                                                            <MoneyValue
                                                                display="exact"
                                                                value={
                                                                    sourceEntry.invoicedTotal
                                                                }
                                                                inheritColor
                                                            />
                                                        </span>
                                                    ) : null}
                                                </p>
                                            </TableCell>
                                            <TableCell data-align="end">
                                                <MoneyValue
                                                    display="exact"
                                                    value={available}
                                                />
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="font-semibold"
                                            >
                                                <MoneyValue
                                                    display="exact"
                                                    value={amount}
                                                />
                                            </TableCell>
                                        </TableRow>
                                        {hasRisk && (
                                            <TableRow
                                                className={cn(
                                                    "hover:bg-transparent",
                                                    isOpen && "border-b-0",
                                                )}
                                            >
                                                <TableCell
                                                    colSpan={5}
                                                    className="pt-0 pb-2.5 whitespace-normal"
                                                >
                                                    <div
                                                        className={cn(
                                                            "flex flex-wrap items-center justify-between gap-x-3 gap-y-1 rounded-r-md border-l-2 px-2.5 py-1.5 text-xs",
                                                            hasSevereRowRisk
                                                                ? "border-l-destructive bg-destructive-soft/65 text-destructive-soft-foreground"
                                                                : "border-l-warning bg-warning-soft/75 text-warning-soft-foreground",
                                                        )}
                                                    >
                                                        <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                                                            {over && (
                                                                <span>
                                                                    超出可申请余额{" "}
                                                                    <MoneyValue
                                                                        display="exact"
                                                                        value={subtractFixed(
                                                                            amount,
                                                                            available,
                                                                            reviewMoney,
                                                                        )}
                                                                        inheritColor
                                                                    />
                                                                </span>
                                                            )}
                                                            {invertedLineCount >
                                                                0 && (
                                                                <span>
                                                                    {
                                                                        invertedLineCount
                                                                    }{" "}
                                                                    项商品采购单价高于销售价
                                                                </span>
                                                            )}
                                                            {unfulfilledNonPrepay && (
                                                                <span>
                                                                    非先款条件且尚未履约提前请款
                                                                </span>
                                                            )}
                                                            {prepayment && (
                                                                <span>
                                                                    先款门禁 ·{" "}
                                                                    {
                                                                        line.payment_term_name
                                                                    }
                                                                </span>
                                                            )}
                                                            {earlyBeforeDueDate &&
                                                                sourceEntry?.earliestDueDate && (
                                                                    <span>
                                                                        早于到期日（
                                                                        {
                                                                            sourceEntry.earliestDueDate
                                                                        }
                                                                        ）
                                                                    </span>
                                                                )}
                                                            {uninvoiced && (
                                                                <span>
                                                                    尚未登记进项发票
                                                                </span>
                                                            )}
                                                            {line.source_changed && (
                                                                <span>
                                                                    付款依据已变更
                                                                </span>
                                                            )}
                                                        </div>
                                                        {onInspectSource &&
                                                        sourceEntry ? (
                                                            <button
                                                                id={`${lineId}-risk-compare`}
                                                                type="button"
                                                                className="cursor-pointer font-medium underline underline-offset-2 focus-visible:rounded-sm focus-visible:outline-2 focus-visible:outline-ring"
                                                                onClick={() =>
                                                                    onInspectSource(
                                                                        {
                                                                            mode: "compare",
                                                                            purchaseOrderId:
                                                                                sourceEntry.purchaseOrderId,
                                                                        },
                                                                    )
                                                                }
                                                            >
                                                                采销对照
                                                            </button>
                                                        ) : null}
                                                    </div>
                                                </TableCell>
                                            </TableRow>
                                        )}
                                        {isOpen && (
                                            <TableRow
                                                id={lineId}
                                                className="hover:bg-transparent"
                                            >
                                                <TableCell
                                                    colSpan={5}
                                                    className="pt-0 pb-3 pl-9 whitespace-normal"
                                                >
                                                    {line.purchase_items
                                                        .length === 0 ? (
                                                        <p className="text-xs text-muted-foreground">
                                                            暂无商品明细。
                                                        </p>
                                                    ) : (
                                                        <ul className="divide-y divide-border/50 border-t border-border/50">
                                                            {(
                                                                sourceEntry?.lineComparisons ??
                                                                line.purchase_items.map(
                                                                    (item) => ({
                                                                        item,
                                                                        matchedSalesLine:
                                                                            null,
                                                                        unitPriceDelta:
                                                                            null,
                                                                        unitPriceInverted: false,
                                                                    }),
                                                                )
                                                            ).map(
                                                                ({
                                                                    item,
                                                                    matchedSalesLine,
                                                                    unitPriceInverted,
                                                                }) => {
                                                                    const taxLabel =
                                                                        formatInputTaxRate(
                                                                            item.input_tax_rate,
                                                                        )
                                                                    const unitLabel =
                                                                        unitNames.get(
                                                                            item.unit?.trim() ??
                                                                                "",
                                                                        ) ??
                                                                        item.unit ??
                                                                        ""
                                                                    return (
                                                                        <li
                                                                            key={
                                                                                item.id
                                                                            }
                                                                            className="grid grid-cols-[minmax(0,1fr)_auto] items-baseline gap-3 py-1.5 text-xs"
                                                                        >
                                                                            <div className="min-w-0">
                                                                                <span className="text-body-compact wrap-anywhere text-foreground">
                                                                                    {
                                                                                        item.item_name
                                                                                    }
                                                                                    {item.spec && (
                                                                                        <span className="ml-2 text-xs text-muted-foreground">
                                                                                            {
                                                                                                item.spec
                                                                                            }
                                                                                        </span>
                                                                                    )}
                                                                                </span>
                                                                                {taxLabel ||
                                                                                item.expected_delivery_date ||
                                                                                matchedSalesLine ? (
                                                                                    <p className="num mt-0.5 text-tiny text-muted-foreground">
                                                                                        {[
                                                                                            taxLabel
                                                                                                ? `进项 ${taxLabel}`
                                                                                                : null,
                                                                                            item.expected_delivery_date
                                                                                                ? `交期 ${item.expected_delivery_date}`
                                                                                                : null,
                                                                                        ]
                                                                                            .filter(
                                                                                                Boolean,
                                                                                            )
                                                                                            .join(
                                                                                                " · ",
                                                                                            )}
                                                                                        {matchedSalesLine ? (
                                                                                            <span
                                                                                                className={cn(
                                                                                                    (taxLabel ||
                                                                                                        item.expected_delivery_date) &&
                                                                                                        "ml-2",
                                                                                                    unitPriceInverted &&
                                                                                                        "font-medium text-destructive-soft-foreground",
                                                                                                )}
                                                                                            >
                                                                                                {unitPriceInverted
                                                                                                    ? "高于销售单价 "
                                                                                                    : "销售单价 "}
                                                                                                <MoneyValue
                                                                                                    display="exact"
                                                                                                    value={
                                                                                                        matchedSalesLine.unitPriceGross
                                                                                                    }
                                                                                                    inheritColor
                                                                                                />
                                                                                            </span>
                                                                                        ) : null}
                                                                                    </p>
                                                                                ) : null}
                                                                            </div>
                                                                            <span className="num inline-flex flex-wrap items-baseline justify-end gap-1 text-right text-muted-foreground">
                                                                                <QuantityValue
                                                                                    value={
                                                                                        item.quantity
                                                                                    }
                                                                                    unit={
                                                                                        unitLabel
                                                                                    }
                                                                                />
                                                                                <span>
                                                                                    ×
                                                                                </span>
                                                                                <MoneyValue
                                                                                    display="exact"
                                                                                    value={
                                                                                        item.unit_price
                                                                                    }
                                                                                />
                                                                                <span>
                                                                                    ·
                                                                                </span>
                                                                                <span className="text-body-compact font-medium text-foreground">
                                                                                    <MoneyValue
                                                                                        display="exact"
                                                                                        value={
                                                                                            item.amount
                                                                                        }
                                                                                    />
                                                                                </span>
                                                                            </span>
                                                                        </li>
                                                                    )
                                                                },
                                                            )}
                                                        </ul>
                                                    )}
                                                </TableCell>
                                            </TableRow>
                                        )}
                                    </Fragment>
                                )
                            },
                        )}
                        {visible.length === 0 && (
                            <TableRow className="hover:bg-transparent">
                                <TableCell
                                    colSpan={5}
                                    className="py-6 text-center text-xs whitespace-normal text-muted-foreground"
                                >
                                    没有匹配的采购单。
                                </TableCell>
                            </TableRow>
                        )}
                    </TableBody>
                    <TableFooter className="border-t-0 bg-surface-sunken [&_td:first-child]:rounded-l-md [&_td:last-child]:rounded-r-md">
                        <TableRow className="hover:bg-transparent">
                            <TableCell
                                colSpan={2}
                                className="text-xs font-medium text-muted-foreground whitespace-normal"
                            >
                                整单合计
                                {(hasActiveFilter || pageCount > 1) && (
                                    <span className="num ml-1.5 font-normal">
                                        （当前显示 {visible.length}{" "}
                                        项，合计按整单）
                                    </span>
                                )}
                            </TableCell>
                            <TableCell
                                data-align="end"
                                className="whitespace-normal"
                            >
                                <MoneyValue
                                    display="exact"
                                    value={basis.total}
                                />
                                <p className="num mt-0.5 text-xs font-normal text-muted-foreground">
                                    已结{" "}
                                    <MoneyValue
                                        display="exact"
                                        value={basis.paid}
                                    />
                                </p>
                            </TableCell>
                            <TableCell data-align="end">
                                <MoneyValue
                                    display="exact"
                                    value={basis.available}
                                />
                            </TableCell>
                            <TableCell
                                data-align="end"
                                className="font-semibold"
                            >
                                <MoneyValue
                                    display="exact"
                                    value={
                                        basis.current
                                            ? request.unpaid_amount
                                            : request.total_amount
                                    }
                                />
                            </TableCell>
                        </TableRow>
                    </TableFooter>
                </Table>
                <ApprovalLinePagination
                    idPrefix={sourceId}
                    filteredCount={filtered.length}
                    page={resolvedPage}
                    pageSize={pageSize}
                    onPageChange={setPage}
                    onPageSizeChange={(next) => {
                        setPageSize(next)
                        setPage(1)
                    }}
                    ariaLabel="来源采购分页"
                />
            </WorkspaceFactGroup>

            <PaymentEvidenceTable
                request={request}
                idPrefix={`${idPrefix}-evidence`}
                workItemId={workItemId}
                submissionVersion={submissionVersion}
                onSelectFile={onSelectFile}
            />
            {submissionVersion == null && !hideEmbeddedMaterials && (
                <section className="border-t border-border/60 pt-3">
                    <Button
                        id={`${idPrefix}-payment-history-toggle`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        aria-expanded={paymentHistoryOpen}
                        aria-controls={`${idPrefix}-payment-history`}
                        onClick={() =>
                            setPaymentHistoryOpen(!paymentHistoryOpen)
                        }
                    >
                        <ChevronRightIcon
                            aria-hidden="true"
                            className={cn(paymentHistoryOpen && "rotate-90")}
                        />
                        付款核销与其他申请占用
                        {historySummary.totalCount > 0 && (
                            <span className="num text-muted-foreground">
                                （{historySummary.totalCount} 条）
                            </span>
                        )}
                    </Button>
                    <div
                        id={`${idPrefix}-payment-history`}
                        hidden={!paymentHistoryOpen}
                    >
                        {paymentHistoryOpen && (
                            <RequestReviewHistory
                                request={request}
                                workItemId={workItemId}
                            />
                        )}
                    </div>
                </section>
            )}
            {!hideEmbeddedMaterials && (
                <RequestMaterials
                    request={request}
                    workItemId={workItemId}
                    submissionVersion={submissionVersion}
                    idPrefix={`${idPrefix}-materials`}
                    concise
                    onSelectFile={onSelectFile}
                    activeFileId={activeFileId}
                />
            )}
            {approval && !hideEmbeddedMaterials && (
                <section className="border-t border-border/60 pt-3">
                    <Button
                        id={`${idPrefix}-history-toggle`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        aria-expanded={historyOpen}
                        aria-controls={`${idPrefix}-history`}
                        onClick={() => setHistoryOpen(!historyOpen)}
                    >
                        <ChevronRightIcon
                            aria-hidden="true"
                            className={cn(historyOpen && "rotate-90")}
                        />
                        审批与历次提交
                    </Button>
                    <div
                        id={`${idPrefix}-history`}
                        hidden={!historyOpen}
                        className="space-y-3"
                    >
                        {historyOpen && (
                            <>
                                {approval}
                                <RequestSubmissionHistory request={request} />
                            </>
                        )}
                    </div>
                </section>
            )}
            <PaymentSourcePaperDialog
                target={paperTarget}
                payer={request.our_company_name}
                idPrefix={`${idPrefix}-source`}
                onOpenChange={(open) => {
                    if (!open) setPaperTarget(null)
                }}
            />
        </div>
    )
}

/** 发票材料沿用申请附件授权，实际付款回单沿用付款记录授权。 */
function PaymentEvidenceTable({
    request,
    idPrefix,
    workItemId,
    submissionVersion,
    onSelectFile,
}: {
    request: PaymentRequest
    idPrefix: string
    workItemId?: string
    submissionVersion?: number
    onSelectFile?: (fileId: string) => void
}) {
    const {
        mutateAsync: download,
        isPending,
        error,
    } = useRequestDownloadMutation()
    const [selected, setSelected] = useState<string>()
    const [search, setSearch] = useState("")
    const [page, setPage] = useState(1)
    const [pageSize, setPageSize] = useState(APPROVAL_TABLE_DEFAULT_PAGE_SIZE)
    const materials = usePaymentMaterialsQuery(
        request.id,
        workItemId,
        submissionVersion,
    )
    const sourceSales = materials.data?.sales
    const evidence = useMemo(() => {
        const items = new Map(
            [
                ...request.attachments,
                ...(sourceSales?.flatMap((source) => source.materials) ?? []),
            ]
                .filter((file) => /发票|invoice/i.test(file.file_name))
                .map((file) => [
                    file.file_asset_id,
                    { file, label: "发票附件" },
                ]),
        )
        for (const payment of request.payments) {
            if (payment.receipt) {
                items.set(payment.receipt.file_asset_id, {
                    file: payment.receipt,
                    label: `付款回单 · ${payment.payment_no}`,
                })
            }
        }
        return Array.from(items.values())
    }, [request.attachments, request.payments, sourceSales])
    const files = useMemo<readonly MaterialFileItem[]>(
        () =>
            evidence.map(({ file }) => ({
                id: file.file_asset_id,
                name: file.file_name,
                mimeType: file.content_type,
                loadPreview: () =>
                    fetchMaterialPreview(
                        request.id,
                        file,
                        workItemId,
                        submissionVersion,
                    ),
                onDownload: () =>
                    download({
                        requestId: request.id,
                        attachment: file,
                        workItemId,
                        submissionVersion,
                    }),
            })),
        [download, evidence, request.id, submissionVersion, workItemId],
    )
    if (!evidence.length) return null

    const term = search.trim().toLowerCase()
    const filtered = evidence.filter(({ file, label }) =>
        `${label} ${file.file_name}`.toLowerCase().includes(term),
    )
    const pageCount = Math.max(1, Math.ceil(filtered.length / pageSize))
    const resolvedPage = Math.min(page, pageCount)
    const visible = filtered.slice(
        (resolvedPage - 1) * pageSize,
        resolvedPage * pageSize,
    )
    return (
        <WorkspaceFactGroup
            divider
            ariaLabel="发票附件与付款回单"
            title={
                <span className="inline-flex flex-wrap items-baseline gap-2">
                    <span>发票附件与付款回单</span>
                    <span className="num text-xs font-normal text-muted-foreground">
                        {term
                            ? `命中 ${filtered.length} / ${evidence.length} 份`
                            : `共 ${evidence.length} 份`}
                    </span>
                </span>
            }
            actions={
                evidence.length > 8 || Boolean(search) ? (
                    <div className="relative w-full @[560px]/payment-request:w-56">
                        <SearchIcon
                            aria-hidden="true"
                            className="pointer-events-none absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground"
                        />
                        <Input
                            id={`${idPrefix}-search`}
                            size="sm"
                            value={search}
                            placeholder="搜索凭据或付款单号"
                            aria-label="搜索凭据"
                            className="pr-8 pl-8 text-xs"
                            onChange={(event) => {
                                setSearch(event.target.value)
                                setPage(1)
                            }}
                        />
                        {search ? (
                            <Button
                                id={`${idPrefix}-search-clear`}
                                type="button"
                                variant="ghost"
                                size="icon-xs"
                                aria-label="清除凭据搜索"
                                className="absolute top-1/2 right-0.5 -translate-y-1/2"
                                onClick={() => {
                                    setSearch("")
                                    setPage(1)
                                }}
                            >
                                <XIcon aria-hidden="true" />
                            </Button>
                        ) : null}
                    </div>
                ) : undefined
            }
        >
            <Table data-density="comfortable" aria-label="发票附件与付款回单">
                <TableHeader className="bg-surface-sunken [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                    <TableRow>
                        <TableHead scope="col">凭据</TableHead>
                        <TableHead
                            scope="col"
                            data-align="end"
                            className="w-32"
                        >
                            操作
                        </TableHead>
                    </TableRow>
                </TableHeader>
                <TableBody className="[&_tr]:border-border/60 [&_tr:last-child]:border-0">
                    {visible.map(({ file, label }) => {
                        const fileId = `${idPrefix}-${toAutomationIdSegment(file.file_asset_id)}`
                        const previewable = isMaterialPreviewable({
                            name: file.file_name,
                            mimeType: file.content_type,
                        })
                        return (
                            <TableRow key={file.file_asset_id}>
                                <TableCell className="whitespace-normal">
                                    <span className="block font-medium wrap-anywhere text-foreground">
                                        {file.file_name}
                                    </span>
                                    <span className="num mt-0.5 block text-xs text-muted-foreground">
                                        {label}
                                    </span>
                                </TableCell>
                                <TableCell data-align="end">
                                    <div className="inline-flex items-center justify-end gap-1">
                                        {previewable && (
                                            <Button
                                                id={`${fileId}-preview`}
                                                type="button"
                                                variant="ghost"
                                                size="xs"
                                                className={
                                                    detailWorkspaceStyles.quietButton
                                                }
                                                onClick={() =>
                                                    (
                                                        onSelectFile ??
                                                        setSelected
                                                    )(file.file_asset_id)
                                                }
                                            >
                                                预览
                                            </Button>
                                        )}
                                        <Button
                                            id={`${fileId}-download`}
                                            type="button"
                                            variant="ghost"
                                            size="xs"
                                            className={
                                                detailWorkspaceStyles.quietButton
                                            }
                                            disabled={isPending}
                                            onClick={() =>
                                                void download({
                                                    requestId: request.id,
                                                    attachment: file,
                                                    workItemId,
                                                    submissionVersion,
                                                }).catch(() => undefined)
                                            }
                                        >
                                            下载
                                        </Button>
                                    </div>
                                </TableCell>
                            </TableRow>
                        )
                    })}
                    {!visible.length && (
                        <TableRow className="hover:bg-transparent">
                            <TableCell
                                colSpan={2}
                                className="py-6 text-center text-xs whitespace-normal text-muted-foreground"
                            >
                                没有匹配的凭据。
                            </TableCell>
                        </TableRow>
                    )}
                </TableBody>
            </Table>
            <ApprovalLinePagination
                idPrefix={idPrefix}
                filteredCount={filtered.length}
                page={resolvedPage}
                pageSize={pageSize}
                onPageChange={setPage}
                onPageSizeChange={(next) => {
                    setPageSize(next)
                    setPage(1)
                }}
                ariaLabel="凭据分页"
            />
            {error && (
                <p role="alert" className="text-xs text-destructive">
                    {getErrorMessage(error, "凭据下载失败，请稍后重试。")}
                </p>
            )}
            {!onSelectFile && (
                <UnifiedMaterialViewer
                    idPrefix={`${idPrefix}-viewer`}
                    mode="dialog"
                    files={files}
                    activeFileId={selected}
                    open={Boolean(selected)}
                    onOpenChange={(open) => {
                        if (!open) setSelected(undefined)
                    }}
                    onActiveFileChange={setSelected}
                />
            )}
        </WorkspaceFactGroup>
    )
}
