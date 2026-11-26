"use client"

import * as React from "react"
import { SubmissionResultUnknownError } from "@/lib/submission-result"

import type { ResultState } from "@/components/business/feedback"
import type { ReverseRequest } from "@/features/customer-receivables/components/customer-account-detail-preview"
import {
    useReverseFactMutation,
    useSubmitCustomerRefundMutation,
    useSubmitReceiptReversalMutation,
} from "@/features/customer-receivables/hooks/queries"
import {
    slotForCustomerRefundIntent,
    type CustomerRefundIdempotencySlot,
} from "@/features/customer-receivables/lib/customer-refund-approval"
import {
    slotForReceiptReversalIntent,
    type ReceiptReversalIdempotencySlot,
} from "@/features/customer-receivables/lib/receipt-reversal-approval"
import type {
    CustomerRefundRow,
    ReceiptReversalRow,
    ReverseFactInput,
} from "@/features/customer-receivables/types"
import { FormalCommandKeyLedger } from "@/lib/formal-command"

type RefundSubmitPayload = {
    refundId: string
    expectedVersion: number
    resubmissionReason?: string
}
type ReversalSubmitPayload = {
    reversalId: string
    expectedVersion: number
    resubmissionReason?: string
}

/**
 * 反向记录（冲正/退款/红票）确认流程。
 *
 * 红票一次提交；客户退款与回款冲正在本地确认后一次创建并启动审批。
 */
export function useReverseFlow(args: {
    closePreview: () => void
    openRefundPreview: (refundId: string) => void
    openReversalPreview: (reversalId: string) => void
    setLastResult: React.Dispatch<React.SetStateAction<ResultState>>
    setActionError: React.Dispatch<React.SetStateAction<string | null>>
    onChanged?: () => void
}): {
    reverseConfirm: ReverseRequest | null
    setReverseConfirm: React.Dispatch<
        React.SetStateAction<ReverseRequest | null>
    >
    reverseReason: string
    setReverseReason: React.Dispatch<React.SetStateAction<string>>
    reverseAmount: string
    setReverseAmount: React.Dispatch<React.SetStateAction<string>>
    reverseSalesReturnCaseId: string
    setReverseSalesReturnCaseId: React.Dispatch<React.SetStateAction<string>>
    confirmReverse: () => Promise<void>
    prepareRefundDraft: (
        reason: string,
        amount?: string,
        salesReturnCaseId?: string,
    ) => Promise<void>
    confirmRefundSubmit: (resubmissionReason?: string) => Promise<void>
    beginRefundSubmit: (row: CustomerRefundRow) => void
    refundDraft: CustomerRefundRow | null
    refundSubmitOpen: boolean
    refundSubmitUnknown: boolean
    endRefundRecovery: () => void
    refundSubmitReason?: string
    setRefundSubmitOpen: React.Dispatch<React.SetStateAction<boolean>>
    prepareReversalDraft: (reason: string) => Promise<void>
    confirmReversalSubmit: (resubmissionReason?: string) => Promise<void>
    beginReversalSubmit: (row: ReceiptReversalRow) => void
    reversalDraft: ReceiptReversalRow | null
    reversalSubmitOpen: boolean
    reversalSubmitUnknown: boolean
    endReversalRecovery: () => void
    reversalSubmitReason?: string
    setReversalSubmitOpen: React.Dispatch<React.SetStateAction<boolean>>
    reverseMutation: ReturnType<typeof useReverseFactMutation>
    refundDraftPending: boolean
    refundSubmitPending: boolean
    reversalDraftPending: boolean
    reversalSubmitPending: boolean
} {
    const {
        closePreview,
        openRefundPreview,
        openReversalPreview,
        setLastResult,
        setActionError,
        onChanged,
    } = args
    const reverseMutation = useReverseFactMutation()
    const submitRefundMutation = useSubmitCustomerRefundMutation()
    const submitReversalMutation = useSubmitReceiptReversalMutation()
    const redInvoiceLedgerRef = React.useRef(new FormalCommandKeyLedger())

    const [reverseConfirm, setReverseConfirm] =
        React.useState<ReverseRequest | null>(null)
    const [reverseReason, setReverseReason] = React.useState("")
    const [reverseAmount, setReverseAmount] = React.useState("")
    const [reverseSalesReturnCaseId, setReverseSalesReturnCaseId] =
        React.useState("")
    const [refundDraft, setRefundDraft] =
        React.useState<CustomerRefundRow | null>(null)
    const [pendingRefund, setPendingRefund] = React.useState<{
        sourceFactId: string
        amount?: string
        reason: string
        salesReturnCaseId?: string
    } | null>(null)
    const [refundSubmitOpen, setRefundSubmitOpen] = React.useState(false)
    const [refundSubmitUnknown, setRefundSubmitUnknown] = React.useState(false)
    const refundSubmitLedger = React.useRef(new FormalCommandKeyLedger())
    const refundSlotRef = React.useRef<CustomerRefundIdempotencySlot | null>(
        null,
    )
    const [reversalDraft, setReversalDraft] =
        React.useState<ReceiptReversalRow | null>(null)
    const [pendingReversal, setPendingReversal] = React.useState<{
        sourceFactId: string
        amount?: string
        reason: string
    } | null>(null)
    const [reversalSubmitOpen, setReversalSubmitOpen] = React.useState(false)
    const [reversalSubmitUnknown, setReversalSubmitUnknown] =
        React.useState(false)
    const reversalSubmitLedger = React.useRef(new FormalCommandKeyLedger())
    const reversalSlotRef = React.useRef<ReceiptReversalIdempotencySlot | null>(
        null,
    )

    /**
     * 按当前意图绑定退款幂等槽。
     *
     * @param scopeId 原回款 ID 或已有退款单 ID。
     * @param reason 退款原因。
     * @param amount 本次退款金额。
     * @param salesReturnCaseId 关联销售售后单 ID（选填）。
     */
    function bindRefundSlot(
        scopeId: string,
        reason: string,
        amount?: string,
        salesReturnCaseId?: string,
    ): CustomerRefundIdempotencySlot {
        const current = refundSlotRef.current
        const next = slotForCustomerRefundIntent(
            current,
            scopeId,
            reason,
            amount,
            salesReturnCaseId,
        )
        refundSlotRef.current = next
        return next
    }

    /**
     * 从原因与金额表单提交退款，保持同一意图的重试标识。
     *
     * @param reason 非空退款原因。
     * @param amount 本次退款金额（支持部分退款）。
     * @param salesReturnCaseId 关联销售售后单 ID（选填）。
     */
    async function prepareRefundDraft(
        reason: string,
        amount?: string,
        salesReturnCaseId?: string,
    ) {
        if (refundSubmitUnknown) {
            throw new Error("请先核对上一笔退款提交结果，再开始新的办理。")
        }
        if (!reverseConfirm || reverseConfirm.kind !== "refund") return
        const resolvedAmount = amount?.trim() || reverseConfirm.amount
        const resolvedCaseId = salesReturnCaseId?.trim() || undefined
        const slot = bindRefundSlot(
            reverseConfirm.sourceFactId,
            reason,
            resolvedAmount,
            resolvedCaseId,
        )
        const intent = {
            sourceFactId: reverseConfirm.sourceFactId,
            amount: resolvedAmount,
            reason,
            salesReturnCaseId: resolvedCaseId,
        }
        setPendingRefund(intent)
        refundSlotRef.current = slot
        setRefundDraft(null)
        setReverseReason(reason)
        if (resolvedAmount) setReverseAmount(resolvedAmount)
        setReverseSalesReturnCaseId(resolvedCaseId ?? "")
        await confirmRefundSubmit(undefined, intent)
    }

    /**
     * 对已存在的退款草稿打开提交确认。
     *
     * @param row 当前退款草稿投影。
     */
    function beginRefundSubmit(row: CustomerRefundRow) {
        if (refundSubmitUnknown) {
            if (row.refundId !== refundDraft?.refundId) {
                setActionError("请先核对上一笔退款提交结果，再提交其他单据。")
                return
            }
            setRefundSubmitOpen(true)
            return
        }
        setPendingRefund(null)
        setRefundDraft(row)
        const current = refundSlotRef.current
        if (current?.refundId === row.refundId) {
            setRefundSubmitOpen(true)
            return
        }
        const slot = bindRefundSlot(
            row.refundId,
            row.reasonText,
            row.amount,
            row.salesReturnCaseId,
        )
        refundSlotRef.current = {
            ...slot,
            refundId: row.refundId,
        }
        setRefundSubmitOpen(true)
    }

    /**
     * 按当前意图绑定冲正幂等槽。
     *
     * @param scopeId 原回款 ID 或已有冲正单 ID。
     * @param reason 冲正原因。
     */
    function bindReversalSlot(
        scopeId: string,
        reason: string,
    ): ReceiptReversalIdempotencySlot {
        const current = reversalSlotRef.current
        const next = slotForReceiptReversalIntent(current, scopeId, reason)
        reversalSlotRef.current = next
        return next
    }

    /**
     * 从原因表单提交回款冲正，保持同一意图的重试标识。
     *
     * @param reason 非空冲正原因。
     */
    async function prepareReversalDraft(reason: string) {
        if (reversalSubmitUnknown) {
            throw new Error("请先核对上一笔冲正提交结果，再开始新的办理。")
        }
        if (!reverseConfirm || reverseConfirm.kind !== "receipt_reverse") return
        const slot = bindReversalSlot(reverseConfirm.sourceFactId, reason)
        const intent = {
            sourceFactId: reverseConfirm.sourceFactId,
            amount: reverseConfirm.amount,
            reason,
        }
        setPendingReversal(intent)
        reversalSlotRef.current = slot
        setReversalDraft(null)
        setReverseReason(reason)
        await confirmReversalSubmit(undefined, intent)
    }

    /**
     * 对已存在的冲正草稿打开提交确认。
     *
     * @param row 当前冲正草稿投影。
     */
    function beginReversalSubmit(row: ReceiptReversalRow) {
        if (reversalSubmitUnknown) {
            if (row.reversalId !== reversalDraft?.reversalId) {
                setActionError("请先核对上一笔冲正提交结果，再提交其他单据。")
                return
            }
            setReversalSubmitOpen(true)
            return
        }
        setPendingReversal(null)
        setReversalDraft(row)
        const current = reversalSlotRef.current
        if (current?.reversalId === row.reversalId) {
            setReversalSubmitOpen(true)
            return
        }
        const slot = bindReversalSlot(row.reversalId, row.reasonText)
        reversalSlotRef.current = {
            ...slot,
            reversalId: row.reversalId,
        }
        setReversalSubmitOpen(true)
    }

    /**
     * 按冻结路线提交回款冲正审批。
     */
    async function confirmReversalSubmit(
        resubmissionReason?: string,
        intent?: NonNullable<typeof pendingReversal>,
    ) {
        const submitted = intent ?? pendingReversal
        const slot = reversalSlotRef.current
        if (!slot || (!submitted && !reversalDraft)) return
        if (submitted) {
            const committed = await reverseMutation.mutateAsync({
                kind: "receipt_reverse",
                ...submitted,
                idempotencyKey: slot.key,
            })
            if (committed.status === "unknown") {
                setLastResult({
                    status: "unknown",
                    title: "冲正结果待确认",
                    description: committed.message,
                })
                setReversalSubmitOpen(false)
                if (intent)
                    throw new SubmissionResultUnknownError(committed.message)
                return
            }
            if (committed.status === "failed") {
                setActionError(committed.message)
                setReversalSubmitOpen(false)
                if (intent) throw new Error(committed.message)
                return
            }
            setLastResult({
                status: "succeeded",
                title: "冲正已提交审批",
                description: committed.message,
                reference: committed.reverseFactNo,
                facts: [{ label: "冲正单号", value: committed.reverseFactNo }],
            })
            reversalSlotRef.current = null
            setPendingReversal(null)
            setReversalDraft(null)
            setReversalSubmitOpen(false)
            setReverseReason("")
            setReverseAmount("")
            setReverseConfirm(null)
            openReversalPreview(committed.reverseFactId)
            onChanged?.()
            return
        }
        const command =
            reversalSubmitLedger.current.acquire<ReversalSubmitPayload>(
                "submit",
                "reversal-resubmit",
                {
                    reversalId: reversalDraft!.reversalId,
                    expectedVersion: reversalDraft!.baselineVersion,
                    resubmissionReason,
                },
            )
        const res = await submitReversalMutation.mutateAsync({
            ...command.payload,
            idempotencyKey: command.idempotencyKey,
        })
        const remainsUnknown =
            res.status !== "succeeded" &&
            (reversalSubmitUnknown || res.status === "unknown")
        reversalSubmitLedger.current.settle(
            "submit",
            remainsUnknown ? "unknown" : res.status,
        )
        setReversalSubmitUnknown(remainsUnknown)
        if (
            res.status === "unknown" ||
            (res.status === "failed" && remainsUnknown)
        ) {
            setLastResult({
                status: "unknown",
                title: "冲正结果待确认",
                description: res.message,
            })
            throw new SubmissionResultUnknownError(res.message)
        }
        if (res.status === "failed") {
            setActionError(res.message)
            throw new Error(res.message)
        }
        setLastResult({
            status: "succeeded",
            title: "冲正已提交审批",
            description: "已提交审批，审批通过后生效。",
            reference: res.reversal.reversalNo,
            facts: [
                { label: "冲正单号", value: res.reversal.reversalNo },
                { label: "当前状态", value: res.reversal.statusLabel },
            ],
        })
        reversalSlotRef.current = null
        setReversalDraft(res.reversal)
        setReversalSubmitOpen(false)
        setReverseReason("")
        setReverseAmount("")
        openReversalPreview(res.reversal.reversalId)
        onChanged?.()
    }

    /**
     * 按冻结路线提交客户退款审批。
     */
    async function confirmRefundSubmit(
        resubmissionReason?: string,
        intent?: NonNullable<typeof pendingRefund>,
    ) {
        const submitted = intent ?? pendingRefund
        const slot = refundSlotRef.current
        if (!slot || (!submitted && !refundDraft)) return
        if (submitted) {
            const committed = await reverseMutation.mutateAsync({
                kind: "refund",
                ...submitted,
                idempotencyKey: slot.key,
            })
            if (committed.status === "unknown") {
                setLastResult({
                    status: "unknown",
                    title: "退款结果待确认",
                    description: committed.message,
                })
                setRefundSubmitOpen(false)
                if (intent)
                    throw new SubmissionResultUnknownError(committed.message)
                return
            }
            if (committed.status === "failed") {
                setActionError(committed.message)
                setRefundSubmitOpen(false)
                if (intent) throw new Error(committed.message)
                return
            }
            setLastResult({
                status: "succeeded",
                title: "退款已提交审批",
                description: committed.message,
                reference: committed.reverseFactNo,
                facts: [{ label: "退款单号", value: committed.reverseFactNo }],
            })
            refundSlotRef.current = null
            setPendingRefund(null)
            setRefundDraft(null)
            setRefundSubmitOpen(false)
            setReverseReason("")
            setReverseAmount("")
            setReverseSalesReturnCaseId("")
            setReverseConfirm(null)
            openRefundPreview(committed.reverseFactId)
            onChanged?.()
            return
        }
        const command = refundSubmitLedger.current.acquire<RefundSubmitPayload>(
            "submit",
            "refund-resubmit",
            {
                refundId: refundDraft!.refundId,
                expectedVersion: refundDraft!.baselineVersion,
                resubmissionReason,
            },
        )
        const res = await submitRefundMutation.mutateAsync({
            ...command.payload,
            idempotencyKey: command.idempotencyKey,
        })
        const remainsUnknown =
            res.status !== "succeeded" &&
            (refundSubmitUnknown || res.status === "unknown")
        refundSubmitLedger.current.settle(
            "submit",
            remainsUnknown ? "unknown" : res.status,
        )
        setRefundSubmitUnknown(remainsUnknown)
        if (
            res.status === "unknown" ||
            (res.status === "failed" && remainsUnknown)
        ) {
            setLastResult({
                status: "unknown",
                title: "退款结果待确认",
                description: res.message,
            })
            throw new SubmissionResultUnknownError(res.message)
        }
        if (res.status === "failed") {
            setActionError(res.message)
            throw new Error(res.message)
        }
        setLastResult({
            status: "succeeded",
            title: "退款已提交审批",
            description: "已提交审批，审批通过后生效。",
            reference: res.refund.refundNo,
            facts: [
                { label: "退款单号", value: res.refund.refundNo },
                { label: "当前状态", value: res.refund.statusLabel },
            ],
        })
        refundSlotRef.current = null
        setRefundDraft(res.refund)
        setRefundSubmitOpen(false)
        setReverseReason("")
        setReverseAmount("")
        setReverseSalesReturnCaseId("")
        openRefundPreview(res.refund.refundId)
        onChanged?.()
    }

    async function confirmReverse() {
        if (!reverseConfirm) return
        if (reverseConfirm.kind === "refund") {
            await prepareRefundDraft(
                reverseReason || "纠错",
                reverseAmount || reverseConfirm.amount,
                reverseSalesReturnCaseId || undefined,
            )
            return
        }
        if (reverseConfirm.kind === "receipt_reverse") {
            await prepareReversalDraft(reverseReason || "纠错")
            return
        }
        const commandSlot = `red-invoice:${reverseConfirm.sourceFactId}`
        const payload: Omit<ReverseFactInput, "idempotencyKey"> = {
            kind: "red_invoice",
            sourceFactId: reverseConfirm.sourceFactId,
            amount: reverseAmount,
            reason: reverseReason || "纠错",
        }
        const command = redInvoiceLedgerRef.current.acquire(
            commandSlot,
            "w11-red-invoice",
            payload,
        )
        const res = await reverseMutation.mutateAsync({
            ...command.payload,
            idempotencyKey: command.idempotencyKey,
        })
        redInvoiceLedgerRef.current.settle(commandSlot, res.status)
        if (res.status === "succeeded") {
            setLastResult({
                status: "succeeded",
                title: "冲销/红票记录已登记",
                description: res.message,
                reference: res.reverseFactNo,
                facts: [
                    { label: "冲正/红票单号", value: res.reverseFactNo },
                    { label: "原记录", value: reverseConfirm.label },
                ],
            })
            setReverseConfirm(null)
            setReverseReason("")
            setReverseAmount("")
            closePreview()
            onChanged?.()
            return
        }
        if (res.status === "unknown") {
            setLastResult({
                status: "unknown",
                title: "纠错结果不确定",
                description: res.message,
            })
            setReverseConfirm(null)
            return
        }
        setActionError(res.message)
        setReverseConfirm(null)
    }

    return {
        reverseConfirm,
        setReverseConfirm,
        reverseReason,
        setReverseReason,
        reverseAmount,
        setReverseAmount,
        reverseSalesReturnCaseId,
        setReverseSalesReturnCaseId,
        confirmReverse,
        prepareRefundDraft,
        confirmRefundSubmit,
        beginRefundSubmit,
        refundDraft,
        refundSubmitOpen,
        refundSubmitUnknown,
        endRefundRecovery: () => {
            refundSubmitLedger.current = new FormalCommandKeyLedger()
            setRefundSubmitUnknown(false)
            setRefundSubmitOpen(false)
            refundSlotRef.current = null
            setLastResult(null)
            if (refundDraft) openRefundPreview(refundDraft.refundId)
            setRefundDraft(null)
        },
        refundSubmitReason:
            refundSubmitLedger.current.peek<RefundSubmitPayload>("submit")
                ?.payload.resubmissionReason,
        setRefundSubmitOpen,
        prepareReversalDraft,
        confirmReversalSubmit,
        beginReversalSubmit,
        reversalDraft,
        reversalSubmitOpen,
        reversalSubmitUnknown,
        endReversalRecovery: () => {
            reversalSubmitLedger.current = new FormalCommandKeyLedger()
            setReversalSubmitUnknown(false)
            setReversalSubmitOpen(false)
            reversalSlotRef.current = null
            setLastResult(null)
            if (reversalDraft) openReversalPreview(reversalDraft.reversalId)
            setReversalDraft(null)
        },
        reversalSubmitReason:
            reversalSubmitLedger.current.peek<ReversalSubmitPayload>("submit")
                ?.payload.resubmissionReason,
        setReversalSubmitOpen,
        reverseMutation,
        refundDraftPending: false,
        refundSubmitPending:
            reverseMutation.isPending || submitRefundMutation.isPending,
        reversalDraftPending: false,
        reversalSubmitPending:
            reverseMutation.isPending || submitReversalMutation.isPending,
    }
}
