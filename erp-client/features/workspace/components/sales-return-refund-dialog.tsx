"use client"

import { useRef, useState } from "react"
import { z } from "zod"

import { ReasonTextareaField } from "@/components/business/reason-textarea-field"
import { MoneyValue } from "@/components/business/values"
import { toFieldErrors, useAppForm } from "@/components/form"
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
import { reverseFact } from "@/features/customer-receivables/api"
import type { ReceiptRow } from "@/features/customer-receivables/types"
import { getErrorMessage } from "@/lib/api"
import {
    compareDecimal,
    minFixed,
    normalizeFixed,
} from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
    type FormalCommandIdentity,
} from "@/lib/formal-command"
import { bpmReasonSchema } from "@/lib/validation/reason-length"
import type { SalesReturnSubmitFeedback } from "./sales-return-red-invoice-dialog"

type SalesReturnRefundPayload = {
    sourceFactId: string
    salesReturnCaseId: string
    amount: string
    reason: string
}

const currencyScale = { maxScale: 2, outputScale: 2 }

function resolveDefaultAmount(maxAmount: string, suggestedAmount: string) {
    try {
        if (
            compareDecimal(suggestedAmount, "0", 2) > 0 &&
            compareDecimal(suggestedAmount, maxAmount, 2) <= 0
        ) {
            return normalizeFixed(suggestedAmount, currencyScale)
        }
        return normalizeFixed(maxAmount, currencyScale)
    } catch {
        return maxAmount
    }
}

/** 销售退货客户退款原地发起弹窗（自动关联当前售后单并提交审批）。 */
export function SalesReturnRefundDialog({
    idPrefix,
    receipt,
    salesReturnCaseId,
    returnNo,
    maxAmount,
    suggestedAmount,
    refreshing,
    onRefresh,
    onClose,
    onResult,
    onSucceeded,
}: {
    idPrefix: string
    receipt: ReceiptRow
    salesReturnCaseId: string
    returnNo: string
    maxAmount: string
    suggestedAmount: string
    refreshing: boolean
    onRefresh: () => void
    onClose: () => void
    onResult: (result: SalesReturnSubmitFeedback) => void
    onSucceeded: () => Promise<void>
}) {
    const [ledger] = useState(() => new FormalCommandKeyLedger())
    const commandSlot = `${receipt.receiptId}:${salesReturnCaseId}`
    const submitting = useRef(false)
    const [pending, setPending] = useState(false)
    const [feedback, setFeedback] = useState<SalesReturnSubmitFeedback | null>(
        null,
    )
    const unknown = feedback?.status === "unknown"
    const locked = unknown || pending
    const canFill = compareDecimal(maxAmount, "0", 2) > 0
    const defaultAmount = resolveDefaultAmount(maxAmount, suggestedAmount)
    const showSuggestedButton =
        compareDecimal(suggestedAmount, "0", 2) > 0 &&
        compareDecimal(suggestedAmount, maxAmount, 2) < 0
    const suggestedLimit = showSuggestedButton
        ? minFixed(suggestedAmount, maxAmount, currencyScale)
        : null

    const schema = z.object({
        amount: z.string().refine((value) => {
            try {
                return (
                    compareDecimal(value, "0", 2) > 0 &&
                    compareDecimal(value, maxAmount, 2) <= 0
                )
            } catch {
                return false
            }
        }, "退款金额须大于零且不超过可退上限，最多两位小数"),
        reason: bpmReasonSchema({ required: true, label: "退款原因" }),
    })

    async function submit(
        identity: FormalCommandIdentity<SalesReturnRefundPayload>,
    ) {
        if (submitting.current) return
        submitting.current = true
        setPending(true)
        try {
            let outcome: SalesReturnSubmitFeedback
            try {
                const res = await reverseFact({
                    kind: "refund",
                    sourceFactId: identity.payload.sourceFactId,
                    salesReturnCaseId: identity.payload.salesReturnCaseId,
                    amount: identity.payload.amount,
                    reason: identity.payload.reason,
                    idempotencyKey: identity.idempotencyKey,
                })
                if (res.status === "succeeded") {
                    outcome = {
                        status: "succeeded",
                        title: "客户退款审批已提交",
                        description: res.message,
                        reference: res.reverseFactNo,
                    }
                } else if (res.status === "unknown") {
                    outcome = {
                        status: "unknown",
                        title: "退款提交结果待确认",
                        description: res.message,
                    }
                } else {
                    outcome = {
                        status: "failed",
                        title: "退款提交未完成",
                        description: res.message,
                    }
                }
            } catch (cause) {
                const isUnknown = isCommandOutcomeUnknown(cause)
                outcome = {
                    status: isUnknown ? "unknown" : "failed",
                    title: isUnknown ? "退款提交结果待确认" : "退款提交未完成",
                    description: getErrorMessage(
                        cause,
                        isUnknown
                            ? "未收到提交结果，请保持原退款参数核对提交结果。"
                            : "提交失败，请核对后重试。",
                    ),
                }
            }

            ledger.settle(commandSlot, outcome.status)
            setFeedback(outcome)
            onResult(outcome)

            if (outcome.status === "succeeded") {
                onClose()
                await onSucceeded()
            }
        } finally {
            setPending(false)
            submitting.current = false
        }
    }

    const form = useAppForm({
        defaultValues: {
            amount: defaultAmount,
            reason: `售后退货（${returnNo}），退回客户已付货款`,
        },
        validators: { onChange: schema, onSubmit: schema },
        onSubmit: async ({ value }) => {
            if (refreshing || locked || ledger.peek(commandSlot)) return
            let identity: FormalCommandIdentity<SalesReturnRefundPayload>
            try {
                identity = ledger.acquire<SalesReturnRefundPayload>(
                    commandSlot,
                    "sales-return-customer-refund",
                    {
                        sourceFactId: receipt.receiptId,
                        salesReturnCaseId,
                        amount: normalizeFixed(value.amount, currencyScale),
                        reason: value.reason.trim(),
                    },
                )
            } catch (cause) {
                const outcome: SalesReturnSubmitFeedback = {
                    status: "failed",
                    title: "退款提交未完成",
                    description: getErrorMessage(
                        cause,
                        "当前浏览器环境受限，请刷新后重试。",
                    ),
                }
                setFeedback(outcome)
                onResult(outcome)
                return
            }
            await submit(identity)
        },
    })

    function close() {
        if (!locked && !submitting.current) onClose()
    }

    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open) close()
            }}
        >
            <DialogContent
                size="md"
                scroll="body"
                className="min-w-0 bg-card"
                closeButtonId={`${idPrefix}-close`}
                showCloseButton={!locked}
            >
                <DialogHeader>
                    <DialogTitle>发起客户退款审批</DialogTitle>
                    <DialogDescription className="wrap-anywhere">
                        来源回款{" "}
                        <span className="num select-all">
                            {receipt.receiptNo}
                        </span>
                        （回款总额{" "}
                        <MoneyValue
                            value={receipt.amount}
                            display="exact"
                            inheritColor
                        />
                        ），自动关联售后单{" "}
                        <span className="num select-all">{returnNo}</span>
                        。审批通过过账后将回写退货退款进度。
                    </DialogDescription>
                </DialogHeader>
                <form
                    className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody className="min-w-0 space-y-4 overflow-x-hidden">
                        {feedback && (
                            <div
                                role={unknown ? "status" : "alert"}
                                className={
                                    unknown
                                        ? "space-y-1 rounded-r-md border-l-2 border-l-warning bg-warning-soft px-3 py-2 text-xs text-warning-soft-foreground"
                                        : "space-y-1 rounded-r-md border-l-2 border-l-destructive bg-destructive-soft px-3 py-2 text-xs text-destructive-soft-foreground"
                                }
                            >
                                <p className="font-medium">{feedback.title}</p>
                                <p className="wrap-anywhere">
                                    {feedback.description}
                                </p>
                                {unknown ? (
                                    <p>
                                        请保持当前退款金额与原因不变，点击下方「核对提交结果」。
                                    </p>
                                ) : (
                                    <Button
                                        id={`${idPrefix}-refresh`}
                                        type="button"
                                        variant="ghost"
                                        size="xs"
                                        disabled={refreshing}
                                        onClick={onRefresh}
                                    >
                                        刷新最新数据
                                    </Button>
                                )}
                            </div>
                        )}
                        <div className="min-w-0 space-y-1.5">
                            <form.AppField name="amount">
                                {(field) => (
                                    <>
                                        <field.TextField
                                            money
                                            id={`${idPrefix}-amount`}
                                            label="本次退款金额"
                                            inputMode="decimal"
                                            required
                                            disabled={locked}
                                            aria-describedby={`${idPrefix}-limit`}
                                            inputClassName="num border-0 bg-surface-sunken text-body-compact"
                                        />
                                        <div className="flex flex-wrap items-center justify-between gap-2">
                                            <p
                                                id={`${idPrefix}-limit`}
                                                className="text-xs text-muted-foreground"
                                            >
                                                本回款可退上限{" "}
                                                <MoneyValue
                                                    value={maxAmount}
                                                    display="exact"
                                                />
                                            </p>
                                            <div className="flex flex-wrap items-center gap-1">
                                                {suggestedLimit ? (
                                                    <Button
                                                        id={`${idPrefix}-fill-suggested`}
                                                        type="button"
                                                        variant="ghost"
                                                        size="xs"
                                                        disabled={
                                                            locked ||
                                                            refreshing ||
                                                            !canFill
                                                        }
                                                        onClick={() =>
                                                            field.handleChange(
                                                                suggestedLimit,
                                                            )
                                                        }
                                                    >
                                                        填应退金额
                                                    </Button>
                                                ) : null}
                                                <Button
                                                    id={`${idPrefix}-fill-max`}
                                                    type="button"
                                                    variant="ghost"
                                                    size="xs"
                                                    disabled={
                                                        locked ||
                                                        refreshing ||
                                                        !canFill
                                                    }
                                                    onClick={() =>
                                                        field.handleChange(
                                                            maxAmount,
                                                        )
                                                    }
                                                >
                                                    填最大可退额
                                                </Button>
                                            </div>
                                        </div>
                                    </>
                                )}
                            </form.AppField>
                        </div>
                        <form.AppField name="reason">
                            {(field) => (
                                <ReasonTextareaField
                                    id={`${idPrefix}-reason`}
                                    name={field.name}
                                    mode="utf8-bytes"
                                    label="退款原因"
                                    required
                                    value={field.state.value}
                                    error={
                                        field.state.meta.isTouched
                                            ? toFieldErrors(
                                                  field.state.meta.errors,
                                              )[0]?.message
                                            : undefined
                                    }
                                    disabled={locked}
                                    onChange={field.handleChange}
                                    onBlur={field.handleBlur}
                                    textareaClassName="min-w-0 border-0 bg-surface-sunken"
                                />
                            )}
                        </form.AppField>
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id={`${idPrefix}-cancel`}
                            type="button"
                            variant="outline"
                            disabled={locked}
                            onClick={close}
                        >
                            取消
                        </Button>
                        {unknown ? (
                            <Button
                                id={`${idPrefix}-recover`}
                                type="button"
                                variant="default"
                                disabled={pending}
                                onClick={() => {
                                    const identity =
                                        ledger.peek<SalesReturnRefundPayload>(
                                            commandSlot,
                                        )
                                    if (identity) void submit(identity)
                                }}
                            >
                                {pending ? "正在核对…" : "核对提交结果"}
                            </Button>
                        ) : (
                            <form.AppForm>
                                <form.SubmitButton
                                    id={`${idPrefix}-submit`}
                                    label="提交退款审批"
                                    loading={pending}
                                    disabled={refreshing || !canFill}
                                />
                            </form.AppForm>
                        )}
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}
