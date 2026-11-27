"use client"

import { useRef, useState } from "react"
import { z } from "zod"

import { InvoiceFilesField } from "@/components/business/invoice-files-field"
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
import type { SalesInvoiceRow } from "@/features/customer-receivables/types"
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
import { invoiceFilesError } from "@/lib/invoice-files"
import { bpmReasonSchema } from "@/lib/validation/reason-length"

export type SalesReturnSubmitFeedback = Readonly<{
    status: "succeeded" | "failed" | "unknown"
    title: string
    description: string
    reference?: string
}>

type SalesReturnRedInvoicePayload = {
    sourceFactId: string
    receivableAccountId?: string
    salesReturnCaseId: string
    invoiceNo?: string
    amount: string
    reason: string
    files: readonly File[]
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

/** 销售退货红票原地登记弹窗（支持附件上传、可选红票号、部分红冲与幂等恢复）。 */
export function SalesReturnRedInvoiceDialog({
    idPrefix,
    invoice,
    receivableAccountId,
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
    invoice: SalesInvoiceRow
    receivableAccountId?: string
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
    const commandSlot = `${invoice.invoiceId}:${receivableAccountId ?? salesReturnCaseId}`
    const submitting = useRef(false)
    const [pending, setPending] = useState(false)
    const [feedback, setFeedback] = useState<SalesReturnSubmitFeedback | null>(
        null,
    )
    const unknown = feedback?.status === "unknown"
    const locked = unknown || pending
    const canFill = compareDecimal(maxAmount, "0", 2) > 0
    const isEvidenceBlue =
        invoice.invoiceNo === "附件登记" ||
        invoice.netAmount === null ||
        invoice.taxAmount === null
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
        }, "红冲金额须大于零且不超过可冲上限，最多两位小数"),
        invoiceNo: z
            .string()
            .trim()
            .max(32, "红票号码最多 32 个字符"),
        files: z.array(z.custom<File>()).superRefine((files, ctx) => {
            const message = invoiceFilesError(files, "红字发票附件")
            if (message) {
                ctx.addIssue({
                    code: "custom",
                    message,
                })
            }
        }),
        reason: bpmReasonSchema({ required: true, label: "红冲原因" }),
    })

    async function submit(
        identity: FormalCommandIdentity<SalesReturnRedInvoicePayload>,
    ) {
        if (submitting.current) return
        submitting.current = true
        setPending(true)
        try {
            let outcome: SalesReturnSubmitFeedback
            try {
                const res = await reverseFact({
                    kind: "red_invoice",
                    sourceFactId: identity.payload.sourceFactId,
                    receivableAccountId: identity.payload.receivableAccountId,
                    salesReturnCaseId: identity.payload.salesReturnCaseId,
                    invoiceNo: identity.payload.invoiceNo,
                    amount: identity.payload.amount,
                    reason: identity.payload.reason,
                    files: identity.payload.files,
                    idempotencyKey: identity.idempotencyKey,
                })
                if (res.status === "succeeded") {
                    outcome = {
                        status: "succeeded",
                        title: "销项红字发票已登记",
                        description: res.message,
                        reference: res.reverseFactNo,
                    }
                } else if (res.status === "unknown") {
                    outcome = {
                        status: "unknown",
                        title: "红票登记结果待确认",
                        description: res.message,
                    }
                } else {
                    outcome = {
                        status: "failed",
                        title: "红票登记未完成",
                        description: res.message,
                    }
                }
            } catch (cause) {
                const isUnknown = isCommandOutcomeUnknown(cause)
                outcome = {
                    status: isUnknown ? "unknown" : "failed",
                    title: isUnknown ? "红票登记结果待确认" : "红票登记未完成",
                    description: getErrorMessage(
                        cause,
                        isUnknown
                            ? "未收到登记结果，请保持原红冲参数核对提交结果。"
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
            invoiceNo: "",
            files: [] as File[],
            reason: `售后退货（${returnNo}），办理销项红字发票冲红`,
        },
        validators: { onChange: schema, onSubmit: schema },
        onSubmit: async ({ value }) => {
            if (refreshing || locked || ledger.peek(commandSlot)) return
            let identity: FormalCommandIdentity<SalesReturnRedInvoicePayload>
            try {
                identity = ledger.acquire<SalesReturnRedInvoicePayload>(
                    commandSlot,
                    "sales-return-red-invoice",
                    {
                        sourceFactId: invoice.invoiceId,
                        receivableAccountId,
                        salesReturnCaseId,
                        invoiceNo: value.invoiceNo.trim() || undefined,
                        amount: normalizeFixed(value.amount, currencyScale),
                        reason: value.reason.trim(),
                        files: value.files,
                    },
                )
            } catch (cause) {
                const outcome: SalesReturnSubmitFeedback = {
                    status: "failed",
                    title: "红票登记未完成",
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
                    <DialogTitle>登记销项红字发票</DialogTitle>
                    <DialogDescription className="wrap-anywhere">
                        原蓝票{" "}
                        <span className="num select-all">
                            {invoice.invoiceNo}
                        </span>
                        （含税{" "}
                        <MoneyValue
                            value={invoice.grossAmount}
                            display="exact"
                            inheritColor
                        />
                        ），关联售后单{" "}
                        <span className="num select-all">{returnNo}</span>
                        。红冲后将冲减本销售单已开票金额。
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
                                        请保持当前红冲金额、附件与原因不变，点击下方「核对提交结果」。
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
                                            label="本次红冲含税金额"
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
                                                本单可冲上限{" "}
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
                                                        填建议红冲额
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
                                                    填最大可冲额
                                                </Button>
                                            </div>
                                        </div>
                                    </>
                                )}
                            </form.AppField>
                        </div>
                        <form.AppField name="files">
                            {(field) => (
                                <InvoiceFilesField
                                    idPrefix={`${idPrefix}-files`}
                                    label="红字发票附件（选填）"
                                    uploadLabel="上传红字发票附件"
                                    fileKind="红字发票附件"
                                    density="compact"
                                    files={field.state.value}
                                    onChange={field.handleChange}
                                    disabled={locked}
                                    errors={
                                        field.state.meta.isTouched
                                            ? toFieldErrors(
                                                  field.state.meta.errors,
                                              )
                                            : []
                                    }
                                    description={
                                        isEvidenceBlue
                                            ? "原蓝票为附件登记，建议上传红字发票 PDF 或图片留档。"
                                            : "可同步上传红字发票 PDF 或票面图片留档。"
                                    }
                                />
                            )}
                        </form.AppField>
                        <form.AppField name="invoiceNo">
                            {(field) => (
                                <field.TextField
                                    id={`${idPrefix}-number`}
                                    label="红票号码（选填）"
                                    disabled={locked}
                                    placeholder={
                                        isEvidenceBlue
                                            ? "如有红字发票号码可填写，留空按附件登记"
                                            : "留空则按提交标识生成稳定红票号"
                                    }
                                    inputClassName="num border-0 bg-surface-sunken text-body-compact"
                                />
                            )}
                        </form.AppField>
                        <form.AppField name="reason">
                            {(field) => (
                                <ReasonTextareaField
                                    id={`${idPrefix}-reason`}
                                    name={field.name}
                                    mode="utf8-bytes"
                                    label="红冲原因"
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
                                        ledger.peek<SalesReturnRedInvoicePayload>(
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
                                    label="确认登记红票"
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
