import { RequiredMark } from "@/components/ui/required-mark"
import { PlusIcon } from "lucide-react"

import { DetailFormGrid, MoneyValue } from "@/components/business"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import { MoneyInput } from "@/components/form/money-input"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import { Textarea } from "@/components/ui/textarea"
import type { ReverseRequest } from "@/features/customer-receivables/components/customer-account-detail-preview"
import { ReceivableCounterpartySearchCombobox } from "@/features/customer-receivables/components/receivable-counterparty-search-combobox"
import type { AllocationMode } from "@/features/customer-receivables/types"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"

type ReceivableActionDialogsProps = Readonly<{
    partyPickerOpen: boolean
    partyPickerMode: AllocationMode
    selectedPartyId: string
    createPending: boolean
    onPartyPickerOpenChange: (open: boolean) => void
    onSelectedPartyIdChange: (partyId: string) => void
    onStartSession: (mode: AllocationMode, partyId: string) => void
    reverseRequest: ReverseRequest | null
    reverseReason: string
    reverseAmount: string
    reverseSalesReturnCaseId?: string
    reversePending: boolean
    onReverseOpenChange: (open: boolean) => void
    onReverseReasonChange: (reason: string) => void
    onReverseAmountChange: (amount: string) => void
    onReverseSalesReturnCaseIdChange?: (caseId: string) => void
    onCancelReverse: () => void
    onConfirmReverse: () => void
}>

export function ReceivableActionDialogs({
    partyPickerOpen,
    partyPickerMode,
    selectedPartyId,
    createPending,
    onPartyPickerOpenChange,
    onSelectedPartyIdChange,
    onStartSession,
    reverseRequest,
    reverseReason,
    reverseAmount,
    reverseSalesReturnCaseId,
    reversePending,
    onReverseOpenChange,
    onReverseReasonChange,
    onReverseAmountChange,
    onReverseSalesReturnCaseIdChange,
    onCancelReverse,
    onConfirmReverse,
}: ReceivableActionDialogsProps) {
    const editableAmount =
        reverseRequest?.kind === "red_invoice" ||
        reverseRequest?.kind === "refund"
    const reverseAmountValid = (() => {
        if (!editableAmount) return true
        const raw = (reverseAmount || "").trim()
        if (!raw || !reverseRequest?.amount) return false
        try {
            parseDecimal(raw, { maxScale: 2 })
            return (
                compareDecimal(raw, "0", 2) > 0 &&
                compareDecimal(raw, reverseRequest.amount, 2) <= 0
            )
        } catch {
            return false
        }
    })()

    return (
        <>
            <Dialog
                open={partyPickerOpen}
                onOpenChange={(next) => {
                    if (!next && createPending) return
                    onPartyPickerOpenChange(next)
                }}
            >
                <DialogContent
                    scroll="body"
                    closeButtonId="customer-receivables-party-picker-dialog-close"
                    showCloseButton={!createPending}
                >
                    <DialogHeader>
                        <DialogTitle>
                            {partyPickerMode === "receipt"
                                ? "登记回款 — 选择往来主体"
                                : "登记销项发票 — 选择往来主体"}
                        </DialogTitle>
                        <DialogDescription>
                            创建后不可更换结算主体；经营客户与结算主体可能不同。
                        </DialogDescription>
                    </DialogHeader>
                    <DialogBody>
                        <DetailFormGrid layout="stack">
                            <div className="space-y-2">
                                <Label htmlFor="customer-receivables-party-picker-input">
                                    往来主体
                                </Label>
                                <ReceivableCounterpartySearchCombobox
                                    id="customer-receivables-party-picker-input"
                                    value={selectedPartyId || undefined}
                                    onValueChange={(partyId) =>
                                        onSelectedPartyIdChange(partyId ?? "")
                                    }
                                    purpose="form"
                                    className="w-full"
                                    aria-label="往来主体"
                                    placeholder="请选择往来主体"
                                />
                            </div>
                        </DetailFormGrid>
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="customer-receivables-party-picker-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={createPending}
                            onClick={() => onPartyPickerOpenChange(false)}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="customer-receivables-party-picker-confirm"
                            type="button"
                            size="sm"
                            loading={createPending}
                            disabled={!selectedPartyId || createPending}
                            onClick={() =>
                                onStartSession(partyPickerMode, selectedPartyId)
                            }
                        >
                            {!createPending ? (
                                <PlusIcon
                                    data-icon="inline-start"
                                    aria-hidden="true"
                                />
                            ) : null}
                            {createPending
                                ? "创建中…"
                                : partyPickerMode === "receipt"
                                  ? "登记回款"
                                  : "登记销项发票"}
                        </LoadingButton>
                    </DialogFooter>
                </DialogContent>
            </Dialog>

            <Dialog
                open={reverseRequest != null}
                onOpenChange={(next) => {
                    if (!next && reversePending) return
                    onReverseOpenChange(next)
                }}
            >
                <DialogContent
                    scroll="body"
                    closeButtonId="customer-receivables-reverse-dialog-close"
                    showCloseButton={!reversePending}
                >
                    <DialogHeader>
                        <DialogTitle>
                            {reverseRequest?.kind === "red_invoice"
                                ? "发起销项红票"
                                : reverseRequest?.kind === "refund"
                                  ? "发起客户退款"
                                  : "发起回款冲正"}
                        </DialogTitle>
                        <DialogDescription>
                            原单 {reverseRequest?.label} 将保留；
                            {reverseRequest?.kind === "receipt_reverse"
                                ? "冲正用于撤销本次回款记录。"
                                : reverseRequest?.kind === "refund"
                                  ? "退款用于向客户退回资金，支持部分退款。"
                                  : "红票用于冲减原发票的核销金额。"}
                        </DialogDescription>
                    </DialogHeader>
                    <DialogBody>
                        <DetailFormGrid layout="stack">
                            {editableAmount ? (
                                <Field>
                                    <FieldLabel htmlFor="customer-receivables-reverse-amount">
                                        {reverseRequest?.kind === "refund"
                                            ? "退款金额"
                                            : "红票金额"}
                                        <RequiredMark />
                                    </FieldLabel>
                                    <MoneyInput
                                        id="customer-receivables-reverse-amount"
                                        className="num"
                                        inputMode="decimal"
                                        disabled={reversePending}
                                        value={reverseAmount}
                                        onChange={(event) =>
                                            onReverseAmountChange(
                                                event.target.value,
                                            )
                                        }
                                        placeholder={`不超过 ${reverseRequest?.amount ?? ""}`}
                                    />
                                    <FieldDescription>
                                        {reverseRequest?.kind === "refund"
                                            ? "默认按可退金额上限填入；可输入部分退款金额（最多两位小数）。"
                                            : "默认按原票有效净已分配全额；可输入部分金额。"}
                                    </FieldDescription>
                                </Field>
                            ) : (
                                <p className="rounded-lg bg-muted/50 px-3 py-2 text-xs text-muted-foreground">
                                    按原单全额处理
                                    {reverseRequest?.amount ? (
                                        <>
                                            （
                                            <MoneyValue
                                                value={reverseRequest.amount}
                                            />
                                            ）
                                        </>
                                    ) : (
                                        ""
                                    )}
                                    。
                                </p>
                            )}
                            {reverseRequest?.kind === "refund" &&
                            onReverseSalesReturnCaseIdChange ? (
                                <Field>
                                    <FieldLabel htmlFor="customer-receivables-reverse-sales-return-case">
                                        关联销售售后单（选填）
                                    </FieldLabel>
                                    <Input
                                        id="customer-receivables-reverse-sales-return-case"
                                        disabled={reversePending}
                                        value={reverseSalesReturnCaseId ?? ""}
                                        onChange={(event) =>
                                            onReverseSalesReturnCaseIdChange(
                                                event.target.value,
                                            )
                                        }
                                        placeholder="如由售后退货引发，可关联对应售后单"
                                    />
                                </Field>
                            ) : null}
                            <Field>
                                <FieldLabel htmlFor="customer-receivables-reverse-reason">
                                    原因说明
                                    <RequiredMark />
                                </FieldLabel>
                                <Textarea
                                    id="customer-receivables-reverse-reason"
                                    disabled={reversePending}
                                    value={reverseReason}
                                    onChange={(event) =>
                                        onReverseReasonChange(
                                            event.target.value,
                                        )
                                    }
                                    placeholder="业务依据与说明"
                                />
                            </Field>
                        </DetailFormGrid>
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="customer-receivables-reverse-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={reversePending}
                            onClick={onCancelReverse}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="customer-receivables-reverse-confirm"
                            type="button"
                            size="sm"
                            loading={reversePending}
                            disabled={
                                reversePending ||
                                !reverseReason.trim() ||
                                !reverseAmountValid
                            }
                            onClick={onConfirmReverse}
                        >
                            {reversePending
                                ? "提交中…"
                                : reverseRequest?.kind === "red_invoice"
                                  ? "提交红票"
                                  : reverseRequest?.kind === "refund"
                                    ? "提交退款"
                                    : "提交冲正"}
                        </LoadingButton>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        </>
    )
}
