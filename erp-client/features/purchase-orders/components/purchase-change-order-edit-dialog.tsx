"use client"

import * as React from "react"
import { CheckCircle2Icon, CircleAlertIcon } from "lucide-react"

import {
    ReworkRejectionEcho,
    rejectionContextFromApprovalView,
    type ReworkRejectionContext,
} from "@/features/approval-workflow/components/rework-rejection-echo"
import { useResubmissionReason } from "@/features/approval-workflow/hooks/use-resubmission-reason"
import { useAppForm } from "@/components/form"
import {
    BusinessFailureState,
    DetailWorkspaceMeta,
    detailWorkspaceStyles,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { Skeleton } from "@/components/ui/skeleton"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { SubmissionRouteConfirmation } from "@/features/approval-workflow/components/submission-route-confirmation"
import type { DocumentApprovalView } from "@/features/approval-workflow/types"
import type { PurchaseChangeDraft } from "../api/purchase-change-draft"
import type { SubmitPurchaseChangeInput } from "../api/purchase-order-commands"
import {
    usePurchaseDeliveryOptionsQuery,
    useSubmitPurchaseChangeMutation,
    usePurchaseOrderCenterQuery,
} from "../hooks/queries"
import {
    usePurchaseChangeDraftQuery,
    useSavePurchaseChangeDraftMutation,
    usePurchaseChangeSubmissionQuery,
} from "../hooks/use-purchase-change-draft"
import type { PurchaseOrderDetailResult } from "../hooks/use-purchase-order-detail-command-state"
import { purchaseChangeDraftSchema } from "../lib/purchase-change-draft-schema"
import {
    purchaseChangeDraftValues,
    purchaseChangeTargetLines,
    type PurchaseChangeDeliveryOptions,
} from "../lib/purchase-change-draft"
import {
    PurchaseChangeBlockers,
    PurchaseChangeDraftFields,
    PurchaseChangeTotalSummary,
} from "./purchase-change-draft-fields"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    FormalCommandKeyLedger,
    classifyFormalCommandError,
} from "@/lib/formal-command"

type EditPayload = Omit<SubmitPurchaseChangeInput, "idempotencyKey">

const PURCHASE_CHANGE_RESUBMISSION_PHRASES = [
    "已按审批意见调整采购变更明细及单价交期，请复核",
    "已核对付款条件及改单原因，请复核",
    "已按审批意见修改完善，请复核",
] as const

/** 采购改单：修改原变更单的目标内容后提交审批；生效前采购单按当前版本执行。 */
export function PurchaseChangeOrderEditDialog({
    open,
    changeOrderId,
    purchaseOrderId,
    approval,
    rejectionContext,
    requireResubmissionReason = false,
    paidAmount,
    onOpenChange,
    onResult,
}: {
    open: boolean
    changeOrderId: string
    purchaseOrderId: string
    approval?: DocumentApprovalView
    rejectionContext?: ReworkRejectionContext
    requireResubmissionReason?: boolean
    /** 已付款金额；改后总额不得低于此金额。 */
    paidAmount?: string
    onOpenChange: (open: boolean) => void
    onResult?: (result: PurchaseOrderDetailResult) => void
}) {
    const query = usePurchaseChangeDraftQuery(changeOrderId, open)
    const optionsQuery = usePurchaseDeliveryOptionsQuery(purchaseOrderId, open)
    const centerQuery = usePurchaseOrderCenterQuery(open ? purchaseOrderId : "")
    const options = React.useMemo<PurchaseChangeDeliveryOptions>(
        () =>
            new Map(
                (optionsQuery.data ?? []).map((option) => [
                    option.salesOrderLineId,
                    option,
                ]),
            ),
        [optionsQuery.data],
    )
    const [busy, setBusy] = React.useState(false)
    const busyRef = React.useRef(false)
    const changeBusy = React.useCallback((next: boolean) => {
        busyRef.current = next
        setBusy(next)
    }, [])
    const id = `purchase-change-edit-${toAutomationIdSegment(changeOrderId)}`
    const draft = query.data
    const complete = Boolean(
        draft &&
        draft.lines.length > 0 &&
        draft.line_keys?.length === draft.lines.length &&
        draft.line_keys.every((key) => key.trim().length > 0) &&
        new Set(draft.line_keys).size === draft.lines.length,
    )
    const loadError = query.isError
        ? query.error
        : optionsQuery.isError
          ? optionsQuery.error
          : null
    const purchaseNo = centerQuery.data?.identity.purchaseNo
    const revisionNo = centerQuery.data?.identity.revisionNo
    const supplierName = centerQuery.data?.header.supplierSnapshot

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (!busyRef.current) onOpenChange(next)
            }}
        >
            <DialogContent
                size="xl"
                scroll="body"
                showCloseButton={!busy}
                closeButtonId={`${id}-close`}
            >
                <DialogHeader className="text-left">
                    <DialogTitle>采购改单</DialogTitle>
                    <DetailWorkspaceMeta
                        items={[
                            supplierName,
                            purchaseNo ? (
                                <span key="no" className="num">
                                    采购单 {purchaseNo}
                                </span>
                            ) : null,
                            revisionNo != null ? (
                                <span key="rev" className="num">
                                    当前 v{revisionNo}
                                </span>
                            ) : null,
                        ]}
                    />
                    <DialogDescription>
                        审批通过前仍按当前采购版本执行，已有入库、发货与付款记录保留；关闭不会放弃本次改单，未保存内容请先点「保存修改」。
                    </DialogDescription>
                </DialogHeader>
                {query.isPending || optionsQuery.isPending ? (
                    <DialogBody className="space-y-4">
                        <span role="status" className="sr-only">
                            正在读取原单…
                        </span>
                        <div className="space-y-2.5">
                            <Skeleton className="h-5 w-32" />
                            <Skeleton className="h-9 w-full" />
                            <Skeleton className="h-16 w-full" />
                        </div>
                        <div className="grid grid-cols-1 gap-6 border-t border-border/60 pt-4 sm:grid-cols-[17rem_minmax(0,1fr)]">
                            <Skeleton className="h-16 w-full" />
                            <Skeleton className="h-16 w-full" />
                        </div>
                    </DialogBody>
                ) : loadError || !complete || !draft ? (
                    <DialogBody className="space-y-3">
                        <p
                            role="alert"
                            className="text-body-compact text-destructive"
                        >
                            {loadError
                                ? getErrorMessage(loadError)
                                : "改单明细暂无法完整读取，请重新读取后再提交。"}
                        </p>
                        <Button
                            id={`${id}-retry-load`}
                            type="button"
                            variant="outline"
                            onClick={() => {
                                void query.refetch()
                                void optionsQuery.refetch()
                            }}
                        >
                            重新读取
                        </Button>
                    </DialogBody>
                ) : (
                    <PurchaseChangeEditForm
                        key={changeOrderId}
                        draft={draft}
                        options={options}
                        centerQuery={centerQuery}
                        id={id}
                        purchaseOrderId={purchaseOrderId}
                        changeOrderId={changeOrderId}
                        approval={approval}
                        rejectionContext={rejectionContext}
                        requireResubmissionReason={requireResubmissionReason}
                        paidAmount={paidAmount}
                        onBusyChange={changeBusy}
                        onClose={() => onOpenChange(false)}
                        onResult={onResult}
                    />
                )}
            </DialogContent>
        </Dialog>
    )
}

function PurchaseChangeEditForm({
    draft,
    options,
    centerQuery,
    id,
    purchaseOrderId,
    changeOrderId,
    approval,
    rejectionContext,
    requireResubmissionReason,
    paidAmount,
    onBusyChange,
    onClose,
    onResult,
}: {
    draft: PurchaseChangeDraft
    options: PurchaseChangeDeliveryOptions
    centerQuery: ReturnType<typeof usePurchaseOrderCenterQuery>
    id: string
    purchaseOrderId: string
    changeOrderId: string
    approval?: DocumentApprovalView
    rejectionContext?: ReworkRejectionContext
    requireResubmissionReason: boolean
    paidAmount?: string
    onBusyChange: (busy: boolean) => void
    onClose: () => void
    onResult?: (result: PurchaseOrderDetailResult) => void
}) {
    const mutation = useSubmitPurchaseChangeMutation()
    const saveMutation = useSavePurchaseChangeDraftMutation(changeOrderId)
    const shouldSubmit = React.useRef(true)
    const [unknownOperation, setUnknownOperation] = React.useState<
        "save" | "submit"
    >("submit")
    const [saved, setSaved] = React.useState(false)
    const submissionState = usePurchaseChangeSubmissionQuery(changeOrderId)
    const expenseStateUnavailable = centerQuery.isError || !centerQuery.data
    const occurredExpenseIds = React.useMemo(
        () =>
            new Set(
                (centerQuery.data?.currentContent.lines ?? []).flatMap(
                    (line) =>
                        line.expense && line.expenseOccurrence
                            ? [line.expense.expenseLineId]
                            : [],
                ),
            ),
        [centerQuery.data],
    )
    const [unknown, setUnknown] = React.useState(false)
    const [error, setError] = React.useState<string | null>(null)
    const inFlight = React.useRef(false)
    const ledger = React.useMemo(() => new FormalCommandKeyLedger(), [])
    const slot = `edit-purchase-change:${changeOrderId}`
    const schema = React.useMemo(
        () => purchaseChangeDraftSchema(options),
        [options],
    )

    const submit = async (payload?: EditPayload) => {
        if (inFlight.current) return
        if (payload && expenseStateUnavailable) return
        const wasUnknown = unknown
        setUnknownOperation("submit")
        setSaved(false)
        const command =
            ledger.peek<EditPayload>(slot) ??
            (payload
                ? ledger.acquire(
                      slot,
                      `purchase-change:${changeOrderId}:edit`,
                      payload,
                  )
                : undefined)
        if (!command) return
        inFlight.current = true
        onBusyChange(true)
        setError(null)
        let remainsUnknown = wasUnknown
        try {
            const response = await mutation.mutateAsync({
                ...command.payload,
                idempotencyKey: command.idempotencyKey,
            })
            remainsUnknown =
                response.status === "unknown" ||
                (wasUnknown && response.status !== "succeeded")
            ledger.settle(slot, remainsUnknown ? "unknown" : response.status)
            setUnknown(remainsUnknown)
            if (response.status === "succeeded") {
                onResult?.({
                    status: "succeeded",
                    title: "改单已提交审批",
                    description:
                        "审批通过后生成新采购版本；生效前采购单仍按当前版本执行。",
                })
                onClose()
            } else setError(response.message)
        } catch (cause) {
            const status = classifyFormalCommandError(cause)
            remainsUnknown = wasUnknown || status === "unknown"
            ledger.settle(slot, remainsUnknown ? "unknown" : status)
            setUnknown(remainsUnknown)
            setError(getErrorMessage(cause))
        } finally {
            inFlight.current = false
            onBusyChange(remainsUnknown)
        }
    }

    const save = async (payload?: EditPayload) => {
        if (inFlight.current) return
        const command =
            ledger.peek<EditPayload>(`${slot}:save`) ??
            (payload
                ? ledger.acquire(
                      `${slot}:save`,
                      `purchase-change:${changeOrderId}:save`,
                      payload,
                  )
                : undefined)
        if (!command) return
        const wasUnknown = unknown
        setUnknownOperation("save")
        setSaved(false)
        inFlight.current = true
        onBusyChange(true)
        setError(null)
        try {
            await saveMutation.mutateAsync({
                ...command.payload,
                idempotencyKey: command.idempotencyKey,
            })
            ledger.settle(`${slot}:save`, "succeeded")
            setUnknown(false)
            setSaved(true)
        } catch (cause) {
            const result = classifyFormalCommandError(cause)
            const remainsUnknown = wasUnknown || result === "unknown"
            ledger.settle(`${slot}:save`, remainsUnknown ? "unknown" : result)
            setUnknown(remainsUnknown)
            setError(getErrorMessage(cause, "修改未保存，请重试"))
        } finally {
            inFlight.current = false
        }
    }

    const resolve = async () => {
        const command = ledger.peek<EditPayload>(slot)
        if (!command || inFlight.current) return
        inFlight.current = true
        onBusyChange(true)
        setError(null)
        try {
            const result = await submissionState.query.refetch()
            if (result.isError) throw result.error
            const current = result.data
            if (
                current?.id === changeOrderId &&
                current.purchase_order_id === purchaseOrderId &&
                current.version > command.payload.expectedLockVersion &&
                current.current_submission_id &&
                (current.status === "IN_APPROVAL" ||
                    current.status === "EFFECTIVE")
            ) {
                await submissionState.confirm()
                ledger.settle(slot, "succeeded")
                setUnknown(false)
                onResult?.({
                    status: "succeeded",
                    title: "改单已提交审批",
                    description: "原变更单已进入审批，请查阅最新状态。",
                })
                onClose()
            } else
                setError("改单尚未确认进入审批，请保留本次内容并重试原操作。")
        } catch (cause) {
            setError(getErrorMessage(cause, "暂时无法查询改单状态，请重试。"))
        } finally {
            inFlight.current = false
        }
    }

    const resolvedRejection =
        rejectionContext ?? rejectionContextFromApprovalView(approval)
    const rework = useResubmissionReason({
        open: true,
        required: Boolean(
            requireResubmissionReason ||
            approval?.instance?.status === "REJECTED",
        ),
        id: `${id}-resubmission-reason`,
        disabled: mutation.isPending || saveMutation.isPending || unknown,
        quickPhrases: PURCHASE_CHANGE_RESUBMISSION_PHRASES,
    })
    const form = useAppForm({
        defaultValues: purchaseChangeDraftValues(draft, options),
        validators: { onChange: schema },
        onSubmit: async ({ value }) => {
            if (
                unknown ||
                mutation.isPending ||
                saveMutation.isPending ||
                expenseStateUnavailable ||
                (shouldSubmit.current && !rework.valid)
            )
                return
            const payload: EditPayload = {
                purchaseChangeOrderId: changeOrderId,
                resubmissionReason: rework.reason,
                purchaseOrderId,
                expectedLockVersion: draft.version,
                paymentTermCode: value.paymentTermCode,
                reason: value.reason.trim(),
                lines: purchaseChangeTargetLines(value),
            }
            if (shouldSubmit.current) await submit(payload)
            else await save(payload)
        },
    })
    React.useEffect(() => {
        onBusyChange(
            mutation.isPending ||
                saveMutation.isPending ||
                submissionState.query.isFetching ||
                unknown,
        )
    }, [
        mutation.isPending,
        saveMutation.isPending,
        submissionState.query.isFetching,
        onBusyChange,
        unknown,
    ])
    const disabled =
        mutation.isPending ||
        saveMutation.isPending ||
        unknown ||
        expenseStateUnavailable
    const appliedVersion = React.useRef(draft.version)
    React.useEffect(() => {
        if (!disabled && appliedVersion.current !== draft.version) {
            form.reset(purchaseChangeDraftValues(draft, options))
            appliedVersion.current = draft.version
        }
    }, [draft, disabled, form, options])

    return (
        <form
            id={`${id}-form`}
            className="flex min-h-0 flex-1 flex-col overflow-hidden"
            onSubmit={(event) => {
                event.preventDefault()
                event.stopPropagation()
                shouldSubmit.current = true
                void form.handleSubmit()
            }}
        >
            <DialogBody className="space-y-4">
                <ReworkRejectionEcho rejection={resolvedRejection} />
                {centerQuery.isError ||
                (!centerQuery.isPending && !centerQuery.data) ? (
                    <BusinessFailureState
                        id={`${id}-expense-state-failure`}
                        title="费用发生情况读取失败，暂不能修改或提交"
                        error={centerQuery.error ?? undefined}
                        description="未能找到原采购单，请重新读取后核对。"
                        onRetry={() => void centerQuery.refetch()}
                    />
                ) : !centerQuery.data ? (
                    <p role="status" className="text-xs text-muted-foreground">
                        正在读取费用发生情况，请稍候…
                    </p>
                ) : null}

                <PurchaseChangeDraftFields
                    form={form}
                    id={id}
                    draft={draft}
                    options={options}
                    disabled={disabled}
                    occurredExpenseIds={occurredExpenseIds}
                    paidAmount={paidAmount}
                />

                {rework.field ? (
                    <div className="border-t border-border/60 pt-4">
                        {rework.field}
                    </div>
                ) : null}

                <div className="border-t border-border/60 pt-3">
                    <SubmissionRouteConfirmation
                        definition={approval?.definition}
                        compact
                    />
                </div>

                {saved ? (
                    <div
                        role="status"
                        className="flex items-center gap-2 border-l-2 border-l-success bg-success-soft/45 px-3 py-1.5 text-xs text-success-soft-foreground"
                    >
                        <CheckCircle2Icon
                            aria-hidden="true"
                            className="size-3.5 shrink-0"
                        />
                        <span>修改已保存，尚未重新提交审批。</span>
                    </div>
                ) : null}

                {error ? (
                    <Alert variant="destructive">
                        <CircleAlertIcon aria-hidden="true" />
                        <AlertDescription>{error}</AlertDescription>
                    </Alert>
                ) : null}

                {unknown ? (
                    <Alert variant="warning">
                        <AlertTitle>
                            {unknownOperation === "save"
                                ? "保存结果待确认"
                                : "提交结果待确认"}
                        </AlertTitle>
                        <AlertDescription>
                            {unknownOperation === "save"
                                ? "当前修改已保留，请使用本次保存重试，确认前不能修改或关闭。"
                                : "当前改单内容已保留。请查询改单状态或使用本次操作重试，确认前不能修改或关闭。"}
                        </AlertDescription>
                    </Alert>
                ) : null}
            </DialogBody>

            <DialogFooter className="flex-col sm:flex-row sm:items-center sm:justify-between">
                <PurchaseChangeTotalSummary
                    form={form}
                    baseAmount={draft.base_gross_amount ?? ""}
                    paidAmount={paidAmount}
                />
                <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:gap-3">
                    {unknown ? null : (
                        <PurchaseChangeBlockers form={form} id={id} />
                    )}
                    <div className="flex flex-col-reverse gap-2 sm:flex-row">
                        <Button
                            id={`${id}-cancel`}
                            type="button"
                            variant="ghost"
                            className={detailWorkspaceStyles.quietButton}
                            disabled={
                                mutation.isPending ||
                                saveMutation.isPending ||
                                unknown
                            }
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        {!unknown ? (
                            <LoadingButton
                                id={`${id}-save`}
                                type="button"
                                variant="outline"
                                disabled={disabled}
                                loading={saveMutation.isPending}
                                onClick={() => {
                                    shouldSubmit.current = false
                                    void form.handleSubmit()
                                }}
                            >
                                保存修改
                            </LoadingButton>
                        ) : null}
                        {unknown && unknownOperation === "save" ? (
                            <LoadingButton
                                id={`${id}-retry-save`}
                                type="button"
                                loading={saveMutation.isPending}
                                disabled={saveMutation.isPending}
                                onClick={() => void save()}
                            >
                                使用本次保存重试
                            </LoadingButton>
                        ) : unknown ? (
                            <>
                                <LoadingButton
                                    id={`${id}-resolve-submit`}
                                    type="button"
                                    variant="outline"
                                    loading={submissionState.query.isFetching}
                                    disabled={
                                        mutation.isPending ||
                                        submissionState.query.isFetching
                                    }
                                    onClick={() => void resolve()}
                                >
                                    查询改单状态
                                </LoadingButton>
                                <LoadingButton
                                    id={`${id}-retry-submit`}
                                    type="button"
                                    disabled={
                                        mutation.isPending ||
                                        submissionState.query.isFetching
                                    }
                                    loading={mutation.isPending}
                                    onClick={() => void submit()}
                                >
                                    使用本次操作重试
                                </LoadingButton>
                            </>
                        ) : (
                            <form.AppForm>
                                <form.SubmitButton
                                    id={`${id}-submit`}
                                    label="提交改单"
                                    pendingLabel="正在提交…"
                                    disabled={disabled || !rework.valid}
                                />
                            </form.AppForm>
                        )}
                    </div>
                </div>
            </DialogFooter>
        </form>
    )
}
