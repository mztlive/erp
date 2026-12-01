"use client"

import {
    useState,
    type ComponentProps,
    type FormEventHandler,
    type ReactNode,
} from "react"
import { z } from "zod"

import { DetailFormGrid, MoneyValue } from "@/components/business"
import { useAppForm } from "@/components/form"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { LoadingButton } from "@/components/ui/loading-button"
import { toast } from "@/components/ui/toast"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
} from "@/lib/formal-command"
import { salesReturnActionText } from "@/lib/ui-text"
import type {
    ConfirmSalesReturnCreditInput,
    ProcurementReturnSalesReturnCaseInput,
    SalesReturnCaseRow,
    WaiveSupplierRecoveryInput,
} from "../api/sales-return-cases"
import {
    useConfirmSalesReturnCreditMutation,
    useKeepSalesReturnInWarehouseMutation,
    useProcurementReturnSalesReturnCaseMutation,
    useWaiveSupplierRecoveryMutation,
} from "../hooks/use-sales-return-cases"

const ADJUSTMENT_REASON_LIMIT = 500
const DISPOSITION_NOTE_LIMIT = 512

type DispositionDialogProps = {
    target: SalesReturnCaseRow | null
    idPrefix?: string
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}

type DispositionFormProps = Omit<DispositionDialogProps, "target"> & {
    target: SalesReturnCaseRow
}

type CreditPayload = Omit<ConfirmSalesReturnCreditInput, "idempotencyKey">

function validateCreditAmount(
    raw: string,
    approvedAmount: string,
    defaultAmount?: string,
): string | undefined {
    const amount = raw.trim()
    if (!amount) {
        return defaultAmount == null ? "请填写核定冲减金额。" : undefined
    }
    try {
        parseDecimal(amount, { maxScale: 2 })
    } catch {
        return "请输入大于零且最多两位小数的金额。"
    }
    if (
        compareDecimal(amount, "0", 2) <= 0 ||
        compareDecimal(amount, approvedAmount, 2) > 0
    ) {
        return "核定金额须大于零且不超过已审批金额。"
    }
}

export function SalesReturnConfirmCreditDialog({
    target,
    ...props
}: DispositionDialogProps) {
    const [ledger] = useState(() => new FormalCommandKeyLedger())
    return target ? (
        <SalesReturnConfirmCreditForm
            key={target.id}
            target={target}
            ledger={ledger}
            {...props}
        />
    ) : null
}

function SalesReturnConfirmCreditForm({
    target,
    idPrefix = "sales-return-confirm-credit",
    onClose,
    onSucceeded,
    ledger,
}: DispositionFormProps & { ledger: FormalCommandKeyLedger }) {
    const mutation = useConfirmSalesReturnCreditMutation()
    const [previousAttempt] = useState(() =>
        ledger.peek<CreditPayload>(target.id),
    )
    const [retrying, setRetrying] = useState(Boolean(previousAttempt))
    const approvedAmount = target.creditAmount ?? "0"
    const defaultAmount = target.defaultCreditAmount
    const canAdjust = compareDecimal(approvedAmount, "0", 2) > 0
    const formId = `${idPrefix}-${toAutomationIdSegment(target.id)}`

    const schema = z
        .object({
            creditAmount: z.string(),
            adjustmentReason: z
                .string()
                .trim()
                .refine(
                    (value) =>
                        Array.from(value).length <= ADJUSTMENT_REASON_LIMIT,
                    `金额调整说明不能超过 ${ADJUSTMENT_REASON_LIMIT} 个字符。`,
                ),
        })
        .superRefine(({ creditAmount, adjustmentReason }, context) => {
            const message = validateCreditAmount(
                creditAmount,
                approvedAmount,
                defaultAmount,
            )
            if (message) {
                context.addIssue({
                    code: "custom",
                    path: ["creditAmount"],
                    message,
                })
            } else if (
                creditAmount.trim() &&
                !adjustmentReason &&
                (defaultAmount == null ||
                    compareDecimal(creditAmount, defaultAmount, 2) !== 0)
            ) {
                context.addIssue({
                    code: "custom",
                    path: ["adjustmentReason"],
                    message: "请说明调整红字冲减金额的原因。",
                })
            }
        })

    const form = useAppForm({
        defaultValues: {
            creditAmount: previousAttempt?.payload.creditAmount ?? "",
            adjustmentReason: previousAttempt?.payload.adjustmentReason ?? "",
        },
        validators: { onSubmit: schema },
        onSubmit: async ({ value }) => {
            const identity = ledger.acquire<CreditPayload>(
                target.id,
                "sales-return-credit",
                {
                    caseId: target.id,
                    creditAmount: value.creditAmount.trim() || undefined,
                    adjustmentReason:
                        value.adjustmentReason.trim() || undefined,
                },
            )
            let row: SalesReturnCaseRow
            try {
                row = await mutation.mutateAsync({
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                })
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                ledger.settle(target.id, unknown ? "unknown" : "failed")
                setRetrying(unknown)
                if (!unknown) throw error
                return
            }
            ledger.settle(target.id, "succeeded")
            toast.add({
                type: "success",
                title: "红字冲减已确认",
                description: row.returnNo,
            })
            onSucceeded?.(row)
            onClose()
        },
    })

    return (
        <DispositionDialog
            id={formId}
            title={salesReturnActionText.confirmCredit}
            description={`${target.returnNo} 已完成仓储验收。确认后按核定金额冲减客户应收。`}
            submitLabel={retrying ? "重试原操作" : "确认过账"}
            pending={mutation.isPending}
            onClose={onClose}
            onSubmit={(event) => {
                event.preventDefault()
                void form.handleSubmit().catch(() => undefined)
            }}
        >
            <dl className="grid grid-cols-2 gap-3">
                <div>
                    <dt className="text-xs text-muted-foreground">
                        已审批金额上限
                    </dt>
                    <dd>
                        <MoneyValue value={approvedAmount} display="exact" />
                    </dd>
                </div>
                {defaultAmount != null ? (
                    <div>
                        <dt className="text-xs text-muted-foreground">
                            按实收计算的冲减金额
                        </dt>
                        <dd>
                            <MoneyValue value={defaultAmount} display="exact" />
                        </dd>
                    </div>
                ) : null}
            </dl>
            {canAdjust ? (
                <DetailFormGrid layout="stack">
                    <form.AppField name="creditAmount">
                        {(field) => (
                            <field.MoneyField
                                id={`${formId}-amount`}
                                label="核定冲减金额"
                                description={
                                    defaultAmount == null
                                        ? "参考单价不全，请填写核定金额及说明。"
                                        : "留空时使用按实收计算的金额。"
                                }
                                required={defaultAmount == null}
                                disabled={mutation.isPending || retrying}
                                showPrefix
                            />
                        )}
                    </form.AppField>
                    <form.AppField name="adjustmentReason">
                        {(field) => (
                            <field.TextareaField
                                id={`${formId}-reason`}
                                label="金额调整说明"
                                description={
                                    defaultAmount == null
                                        ? undefined
                                        : "核定金额与按实收计算的金额不一致时必填。"
                                }
                                counterMode="chars"
                                counterMax={ADJUSTMENT_REASON_LIMIT}
                                rows={3}
                                required={defaultAmount == null}
                                disabled={mutation.isPending || retrying}
                            />
                        )}
                    </form.AppField>
                </DetailFormGrid>
            ) : null}
            {retrying ? (
                <p
                    role="status"
                    className="text-body-compact text-warning-soft-foreground"
                >
                    暂未收到过账结果。重试会沿用本次核定金额及说明。
                </p>
            ) : (
                <form.AppForm>
                    <form.FormError />
                </form.AppForm>
            )}
        </DispositionDialog>
    )
}

export function SalesReturnKeepInWarehouseDialog({
    target,
    ...props
}: DispositionDialogProps) {
    return target ? (
        <SalesReturnKeepInWarehouseForm
            key={target.id}
            target={target}
            {...props}
        />
    ) : null
}

function SalesReturnKeepInWarehouseForm({
    target,
    idPrefix = "sales-return-keep-in-warehouse",
    onClose,
    onSucceeded,
}: DispositionFormProps) {
    const mutation = useKeepSalesReturnInWarehouseMutation()
    const retrying = isCommandOutcomeUnknown(mutation.error)
    const formId = `${idPrefix}-${toAutomationIdSegment(target.id)}`
    const noteSchema = z
        .string()
        .trim()
        .refine(
            (value) => Array.from(value).length <= DISPOSITION_NOTE_LIMIT,
            `留仓备注不能超过 ${DISPOSITION_NOTE_LIMIT} 个字符。`,
        )

    const form = useAppForm({
        defaultValues: { note: "" },
        validators: { onSubmit: z.object({ note: noteSchema }) },
        onSubmit: async ({ value }) => {
            const row = await mutation.mutateAsync({
                caseId: target.id,
                note: value.note,
            })
            toast.add({
                type: "success",
                title: "已确认留仓自售",
                description: row.returnNo,
            })
            onSucceeded?.(row)
            onClose()
        },
    })

    return (
        <DispositionDialog
            id={formId}
            title={salesReturnActionText.keepInWarehouse}
            description={`${target.returnNo} 的已验收商品将留在公司仓，关联的采购退货安排将办结。`}
            submitLabel={
                retrying ? "重试原操作" : salesReturnActionText.keepInWarehouse
            }
            pending={mutation.isPending}
            onClose={onClose}
            onSubmit={(event) => {
                event.preventDefault()
                void form.handleSubmit().catch(() => undefined)
            }}
        >
            <form.AppField name="note">
                {(field) => (
                    <field.TextareaField
                        id={`${formId}-note`}
                        label="留仓备注"
                        counterMode="chars"
                        counterMax={DISPOSITION_NOTE_LIMIT}
                        rows={3}
                        disabled={mutation.isPending || retrying}
                    />
                )}
            </form.AppField>
            {retrying ? (
                <p
                    role="status"
                    className="text-body-compact text-warning-soft-foreground"
                >
                    暂未收到留仓确认结果。重试会沿用本次留仓备注。
                </p>
            ) : (
                <form.AppForm>
                    <form.FormError />
                </form.AppForm>
            )}
        </DispositionDialog>
    )
}

type WaiveRecoveryPayload = Omit<WaiveSupplierRecoveryInput, "idempotencyKey">

export function SalesReturnWaiveSupplierRecoveryDialog({
    target,
    ...props
}: DispositionDialogProps) {
    const [ledger] = useState(() => new FormalCommandKeyLedger())
    return target ? (
        <SalesReturnWaiveSupplierRecoveryForm
            key={target.id}
            target={target}
            ledger={ledger}
            {...props}
        />
    ) : null
}

function SalesReturnWaiveSupplierRecoveryForm({
    target,
    idPrefix = "sales-return-waive-supplier-recovery",
    onClose,
    onSucceeded,
    ledger,
}: DispositionFormProps & { ledger: FormalCommandKeyLedger }) {
    const mutation = useWaiveSupplierRecoveryMutation()
    const [previousAttempt] = useState(() =>
        ledger.peek<WaiveRecoveryPayload>(target.id),
    )
    const [retrying, setRetrying] = useState(Boolean(previousAttempt))
    const formId = `${idPrefix}-${toAutomationIdSegment(target.id)}`

    const noteSchema = z
        .string()
        .trim()
        .refine(
            (value) => Array.from(value).length <= DISPOSITION_NOTE_LIMIT,
            `免追偿说明不能超过 ${DISPOSITION_NOTE_LIMIT} 个字符。`,
        )

    const form = useAppForm({
        defaultValues: {
            note: previousAttempt?.payload.note ?? "",
        },
        validators: { onSubmit: z.object({ note: noteSchema }) },
        onSubmit: async ({ value }) => {
            const identity = ledger.acquire<WaiveRecoveryPayload>(
                target.id,
                "sales-return-waive-recovery",
                {
                    caseId: target.id,
                    expectedVersion: target.version,
                    note: value.note.trim() || undefined,
                },
            )
            let row: SalesReturnCaseRow
            try {
                row = await mutation.mutateAsync({
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                })
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                ledger.settle(target.id, unknown ? "unknown" : "failed")
                setRetrying(unknown)
                if (!unknown) throw error
                return
            }
            ledger.settle(target.id, "succeeded")
            toast.add({
                type: "success",
                title: "已确认无需向供应商追偿",
                description: row.returnNo,
            })
            onSucceeded?.(row)
            onClose()
        },
    })

    return (
        <DispositionDialog
            id={formId}
            title={salesReturnActionText.waiveSupplierRecovery}
            description={`${target.returnNo} 将按内部承担处理、不再向供应商追偿，并关闭对应采购退货安排待办。`}
            submitLabel={
                retrying
                    ? "重试原操作"
                    : salesReturnActionText.waiveSupplierRecovery
            }
            pending={mutation.isPending}
            onClose={onClose}
            onSubmit={(event) => {
                event.preventDefault()
                void form.handleSubmit().catch(() => undefined)
            }}
        >
            <form.AppField name="note">
                {(field) => (
                    <field.TextareaField
                        id={`${formId}-note`}
                        label="免追偿说明"
                        description="选填；记录内部承担原因或与供应商的沟通结论。"
                        counterMode="chars"
                        counterMax={DISPOSITION_NOTE_LIMIT}
                        rows={3}
                        disabled={mutation.isPending || retrying}
                    />
                )}
            </form.AppField>
            {retrying ? (
                <p
                    role="status"
                    className="text-body-compact text-warning-soft-foreground"
                >
                    暂未收到免追偿确认结果。重试会沿用本次填写的说明。
                </p>
            ) : (
                <form.AppForm>
                    <form.FormError />
                </form.AppForm>
            )}
        </DispositionDialog>
    )
}

type ProcurementReturnPayload = Omit<
    ProcurementReturnSalesReturnCaseInput,
    "idempotencyKey"
>

export function SalesReturnProcurementReturnDialog({
    target,
    ...props
}: DispositionDialogProps) {
    const [ledger] = useState(() => new FormalCommandKeyLedger())
    return target ? (
        <SalesReturnProcurementReturnForm
            key={target.id}
            target={target}
            ledger={ledger}
            {...props}
        />
    ) : null
}

function SalesReturnProcurementReturnForm({
    target,
    idPrefix = "sales-return-procurement-return",
    onClose,
    onSucceeded,
    ledger,
}: DispositionFormProps & { ledger: FormalCommandKeyLedger }) {
    const mutation = useProcurementReturnSalesReturnCaseMutation()
    const [previousAttempt] = useState(() =>
        ledger.peek<ProcurementReturnPayload>(target.id),
    )
    const [retrying, setRetrying] = useState(Boolean(previousAttempt))
    const formId = `${idPrefix}-${toAutomationIdSegment(target.id)}`

    const reasonSchema = z
        .string()
        .trim()
        .refine(
            (value) => Array.from(value).length >= 1,
            "请填写异常退回原因。",
        )
        .refine(
            (value) => Array.from(value).length <= DISPOSITION_NOTE_LIMIT,
            `异常退回原因不能超过 ${DISPOSITION_NOTE_LIMIT} 个字符。`,
        )

    const form = useAppForm({
        defaultValues: {
            reason: previousAttempt?.payload.reason ?? "",
        },
        validators: { onSubmit: z.object({ reason: reasonSchema }) },
        onSubmit: async ({ value }) => {
            const identity = ledger.acquire<ProcurementReturnPayload>(
                target.id,
                "sales-return-procurement-return",
                {
                    caseId: target.id,
                    expectedVersion: target.version,
                    reason: value.reason.trim(),
                },
            )
            let row: SalesReturnCaseRow
            try {
                row = await mutation.mutateAsync({
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                })
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                ledger.settle(target.id, unknown ? "unknown" : "failed")
                setRetrying(unknown)
                if (!unknown) throw error
                return
            }
            ledger.settle(target.id, "succeeded")
            toast.add({
                type: "success",
                title: "已退回给销售处理",
                description: row.returnNo,
            })
            onSucceeded?.(row)
            onClose()
        },
    })

    return (
        <DispositionDialog
            id={formId}
            title={salesReturnActionText.procurementReturn}
            description={`${target.returnNo} 将退回给销售修改或作废，并释放当前占用的待处理数量。`}
            submitLabel={
                retrying
                    ? "重试原操作"
                    : salesReturnActionText.procurementReturn
            }
            submitVariant="destructive"
            pending={mutation.isPending}
            onClose={onClose}
            onSubmit={(event) => {
                event.preventDefault()
                void form.handleSubmit().catch(() => undefined)
            }}
        >
            <p className="rounded-md border border-warning-border bg-warning-soft/75 px-3 py-2 text-body-compact text-warning-soft-foreground">
                退回后将关闭当前采购执行待办并通知原提交人；若需继续处理，须由销售修改后重新送审。
            </p>
            <form.AppField name="reason">
                {(field) => (
                    <field.TextareaField
                        id={`${formId}-reason`}
                        label="退回原因"
                        description="必填；说明采购无法按原方案执行的具体原因。"
                        counterMode="chars"
                        counterMax={DISPOSITION_NOTE_LIMIT}
                        rows={3}
                        required
                        disabled={mutation.isPending || retrying}
                    />
                )}
            </form.AppField>
            {retrying ? (
                <p
                    role="status"
                    className="text-body-compact text-warning-soft-foreground"
                >
                    暂未收到异常退回结果。重试会沿用本次退回原因。
                </p>
            ) : (
                <form.AppForm>
                    <form.FormError />
                </form.AppForm>
            )}
        </DispositionDialog>
    )
}

function DispositionDialog({
    id,
    title,
    description,
    submitLabel,
    submitVariant = "default",
    pending,
    onClose,
    onSubmit,
    children,
}: {
    id: string
    title: string
    description: string
    submitLabel: string
    submitVariant?: ComponentProps<typeof LoadingButton>["variant"]
    pending: boolean
    onClose: () => void
    onSubmit: FormEventHandler<HTMLFormElement>
    children: ReactNode
}) {
    return (
        <Dialog
            open
            onOpenChange={(open) => {
                if (!open && !pending) onClose()
            }}
        >
            <DialogContent
                size="sm"
                closeButtonId={`${id}-close`}
                showCloseButton={!pending}
            >
                <DialogHeader>
                    <DialogTitle>{title}</DialogTitle>
                    <DialogDescription>{description}</DialogDescription>
                </DialogHeader>
                <form
                    id={`${id}-form`}
                    className="grid gap-4"
                    onSubmit={onSubmit}
                >
                    {children}
                    <DialogFooter>
                        <Button
                            id={`${id}-cancel`}
                            type="button"
                            variant="outline"
                            disabled={pending}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id={`${id}-submit`}
                            type="submit"
                            variant={submitVariant}
                            loading={pending}
                        >
                            {submitLabel}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}
