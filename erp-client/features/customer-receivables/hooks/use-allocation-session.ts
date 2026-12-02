"use client"

import * as React from "react"
import {
    readReceiptSession,
    writeReceiptSession,
    removeReceiptSession,
} from "../lib/receipt-session-storage"

import { useStore } from "@tanstack/react-form"

import { type ResultState } from "@/components/business/feedback"
import { type ValidationIssue } from "@/components/business"
import { useAppForm } from "@/components/form"
import { getErrorMessage } from "@/lib/api/errors"
import { resultText } from "@/lib/ui-text"
import {
    factDefaultValues,
    factFormSchema,
    factFromValues,
} from "@/features/customer-receivables/lib/fact-form"
import { invoiceFileReference, invoiceFilesError } from "@/lib/invoice-files"
import {
    amountOrZero,
    compareAmounts,
    minAmount,
    money,
    subtractAmounts,
    sumAmounts,
} from "@/features/customer-receivables/lib/allocation-math"
import { normalizeFixed, splitGrossByPercentRate } from "@/lib/fixed-decimal"
import { useWorkspaceFormGuard } from "@/lib/workspace-form-guard"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    usePostAllocationMutation,
    useResolvePostUnknownMutation,
    useSaveAllocationDraftMutation,
} from "@/features/customer-receivables/hooks/queries"
import type { DocumentApprovalView } from "@/features/approval-workflow/types"
import { useCustomerReceiptFiles } from "@/features/file-assets/hooks/business-finance-files"
import type {
    AllocationDraftLine,
    AllocationSessionView,
    AllocationTarget,
    PostAllocationInput,
    PostAllocationResult,
} from "@/features/customer-receivables/types"

/**
 * 核销工作区控制器：草稿分配行、记录表单、校验问题、保存/提交/结果回填。
 * 组件层只消费返回值渲染，不持有业务状态。
 * 发票模式不读取、不回填审批绑定，也不创建回款草稿。
 */
export function useAllocationSession({
    session,
    onClose,
    onPosted,
    canOperate = true,
    permissionReason,
    workItemId,
    expectedTaskVersion,
    taskReceivableAccountId,
}: {
    session: AllocationSessionView
    onClose: () => void
    onPosted: (
        result: Extract<PostAllocationResult, { status: "succeeded" }>,
    ) => void
    canOperate?: boolean
    permissionReason?: string
    workItemId?: string
    expectedTaskVersion?: string
    taskReceivableAccountId?: string
}) {
    const saveMutation = useSaveAllocationDraftMutation()
    const postMutation = usePostAllocationMutation()
    const resolveMutation = useResolvePostUnknownMutation()

    const [allocations, setAllocations] = React.useState<AllocationDraftLine[]>(
        () => session.allocations.map((a) => ({ ...a })),
    )
    const [editVersion, setEditVersion] = React.useState(session.editVersion)
    const [confirmOpen, setConfirmOpen] = React.useState(false)
    const [result, setResult] = React.useState<ResultState>(() =>
        session.recoveryPending
            ? {
                  status: "unknown",
                  title:
                      session.recoveryPending === "save"
                          ? "草稿保存结果待确认"
                          : resultText.unknown,
                  description: "上次操作尚未确认，请核对结果后继续。",
                  pendingKey: session.draftSessionId,
              }
            : null,
    )
    const [temporarySaved, setTemporarySaved] = React.useState(false)
    const [actionError, setActionError] = React.useState<string | null>(null)
    const [draftSavedAt, setDraftSavedAt] = React.useState(session.savedAt)
    const [postedLocally, setPostedLocally] = React.useState(false)
    const [leaveConfirmOpen, setLeaveConfirmOpen] = React.useState(false)
    const [removedLine, setRemovedLine] = React.useState<{
        line: AllocationDraftLine
        index: number
    } | null>(null)
    React.useEffect(() => {
        if (!removedLine) return
        const timer = setTimeout(() => setRemovedLine(null), 8000)
        return () => clearTimeout(timer)
    }, [removedLine])
    const idempotencyRef = React.useRef<string | null>(null)
    const lastPostInputRef = React.useRef<PostAllocationInput | null>(null)
    const baselineRef = React.useRef("")
    const discardedRef = React.useRef(false)
    const [leaving, setLeaving] = React.useState(false)
    const [receiptApproval, setReceiptApproval] = React.useState<
        DocumentApprovalView | undefined
    >(() => (session.mode === "receipt" ? session.approval : undefined))

    const isReceipt = session.mode === "receipt"
    const existing = Boolean(session.existingFactId)
    const savedReceiptFiles = useCustomerReceiptFiles(
        isReceipt && session.status === "draft"
            ? session.existingFactId
            : undefined,
        true,
    ).query

    const form = useAppForm({
        defaultValues: factDefaultValues(session.fact, isReceipt),
        validators: {
            onChange: factFormSchema,
        },
        onSubmit: async () => {
            setConfirmOpen(true)
        },
    })

    // 订阅表单 store：记录金额/拟分配/校验与提交按钮随输入实时更新
    const formValues = useStore(form.store, (s) => s.values)

    const snapshot = () =>
        JSON.stringify({
            values: form.state.values,
            receiptFiles:
                form.state.values.receiptFiles.map(invoiceFileReference),
            invoiceFiles:
                form.state.values.invoiceFiles.map(invoiceFileReference),
            allocations,
        })

    const clean =
        !isReceipt ||
        leaving ||
        session.status === "posted" ||
        postedLocally ||
        snapshot() === baselineRef.current
    const busy =
        isReceipt &&
        (saveMutation.isPending ||
            postMutation.isPending ||
            resolveMutation.isPending ||
            result?.status === "unknown")
    const workspaceGuard = React.useMemo(
        () => ({
            state: { isDefaultValue: clean, isSubmitting: busy },
            store: { subscribe: () => ({ unsubscribe() {} }) },
        }),
        [clean, busy],
    )
    useWorkspaceFormGuard(workspaceGuard)
    React.useEffect(() => {
        if (leaving) onClose()
    }, [leaving, onClose])

    React.useEffect(() => {
        setRemovedLine(null)
        setAllocations(session.allocations.map((a) => ({ ...a })))
        setEditVersion(session.editVersion)
        setDraftSavedAt(session.savedAt)
        setPostedLocally(false)
        setReceiptApproval(
            session.mode === "receipt" ? session.approval : undefined,
        )
        form.reset(factDefaultValues(session.fact, isReceipt))
        baselineRef.current = snapshot()
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [session.draftSessionId, session.editVersion, session.savedAt])

    React.useEffect(() => {
        if (!isReceipt || session.status === "posted" || postedLocally) return
        const persist = () => {
            if (discardedRef.current) return
            try {
                if (
                    session.ownerId &&
                    readReceiptSession(session.ownerId, session.draftSessionId)
                        ?.pending
                )
                    return
                writeReceiptSession({
                    ...session,
                    fact: factFromValues(form.state.values, true),
                    allocations,
                })
                setTemporarySaved(true)
            } catch (error) {
                setTemporarySaved(false)
                setActionError(
                    getErrorMessage(error, "本页暂存失败，请稍后重试。"),
                )
            }
        }
        persist()
        window.addEventListener("pagehide", persist)
        window.addEventListener("beforeunload", persist)
        return () => {
            window.removeEventListener("pagehide", persist)
            window.removeEventListener("beforeunload", persist)
        }
    }, [isReceipt, session, form, formValues, allocations, postedLocally])

    React.useEffect(() => {
        const onBeforeUnload = (event: BeforeUnloadEvent) => {
            if (session.status === "posted" || postedLocally) return
            if (snapshot() === baselineRef.current) return
            event.preventDefault()
            event.returnValue = ""
        }
        window.addEventListener("beforeunload", onBeforeUnload)
        return () => window.removeEventListener("beforeunload", onBeforeUnload)
    })

    function requestClose() {
        if (result?.status === "unknown") {
            onClose()
            return
        }
        if (session.status === "posted" || postedLocally) {
            onClose()
            return
        }
        if (snapshot() !== baselineRef.current) {
            setLeaveConfirmOpen(true)
            return
        }
        discardAndClose()
    }

    function discardAndClose() {
        discardedRef.current = true
        removeReceiptSession(session)
        if (!isReceipt) {
            onClose()
            return
        }
        form.reset(form.state.values)
        baselineRef.current = snapshot()
        setLeaving(true)
    }

    // 发票 gross 变化时按 13% 预填不含税/税额（可手动覆盖）
    const invoiceGross = isReceipt ? "" : String(formValues.grossAmount ?? "")
    React.useEffect(() => {
        if (isReceipt || !invoiceGross) return
        const net = String(form.state.values.netAmount ?? "").trim()
        const tax = String(form.state.values.taxAmount ?? "").trim()
        if (net || tax) return
        try {
            if (compareAmounts(invoiceGross, "0") <= 0) return
            const amounts = splitGrossByPercentRate(invoiceGross, "13")
            form.setFieldValue("netAmount", amounts.net)
            form.setFieldValue("taxAmount", amounts.tax)
        } catch {
            return
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [invoiceGross, isReceipt])

    const factAmountStr = isReceipt
        ? String(formValues.amount ?? "")
        : String(formValues.grossAmount ?? "")
    const proposedAllocated = sumAmounts(allocations.map((line) => line.amount))
    const proposedUnallocated = subtractAmounts(
        factAmountStr,
        proposedAllocated,
        true,
    )

    const issues: ValidationIssue[] = []
    const hasExistingReceiptFiles = (savedReceiptFiles.data?.length ?? 0) > 0
    const missingReceiptFileMessage =
        existing && savedReceiptFiles.isFetching
            ? "正在读取已保存回款凭证"
            : existing && savedReceiptFiles.isError
              ? "请重试读取已保存回款凭证，或重新上传"
              : "请上传回款凭证"
    const invoiceFileError = isReceipt
        ? invoiceFilesError(formValues.receiptFiles, "回款凭证") ||
          (formValues.receiptFiles.length === 0 && !hasExistingReceiptFiles
              ? missingReceiptFileMessage
              : undefined)
        : invoiceFilesError(formValues.invoiceFiles)
    if (invoiceFileError) {
        issues.push({
            id: "invoice-files",
            label: isReceipt ? "回款凭证" : "发票附件",
            message: invoiceFileError,
            targetId: isReceipt
                ? "customer-receivables-receipt-files-select"
                : "customer-receivables-session-invoice-files-input",
        })
    }
    if (!canOperate) {
        issues.push({
            id: "permission",
            label: "操作权限",
            message: permissionReason ?? "当前账号没有执行此操作的权限。",
        })
    }
    if (!session.leaseValid) {
        issues.push({
            id: "lease",
            label: "处理状态",
            message: "权限已收回或处理已失效，禁止提交",
        })
    }
    if (
        !isReceipt &&
        (!workItemId || !expectedTaskVersion || !taskReceivableAccountId)
    ) {
        issues.push({
            id: "work-item",
            label: "开票任务",
            message: "销项开票必须由当前负责人从工作台开票任务进入。",
        })
    }
    if (
        isReceipt &&
        (!formValues.receivedAt ||
            !Number.isFinite(new Date(formValues.receivedAt).getTime()))
    ) {
        issues.push({
            id: "receipt-date",
            label: "到账时间",
            message: "请填写有效的到账时间。",
            targetId: "customer-receivables-session-received-at",
        })
    }
    if (isReceipt) {
        let validAmount = false
        try {
            const amount = normalizeFixed(factAmountStr, {
                maxScale: 2,
                outputScale: 2,
                allowNegative: false,
            })
            validAmount = compareAmounts(amount, "0") > 0
        } catch {
            // 未成形的金额输入由下面的到账校验提示处理。
        }
        if (!validAmount) {
            issues.push({
                id: "receipt-amount",
                label: existing ? "原单到账金额" : "到账金额",
                message: "请填写大于零的到账金额，最多保留两位小数。",
                targetId: "customer-receivables-session-amount",
            })
        }
    }
    for (const line of allocations) {
        const issueKey = isReceipt ? line.targetId : line.lineKey
        const targetId = isReceipt
            ? `customer-receivables-session-allocation-${toAutomationIdSegment(line.targetId)}-amount`
            : undefined
        if (isReceipt) {
            try {
                normalizeFixed(line.amount, {
                    maxScale: 2,
                    outputScale: 2,
                    allowNegative: true,
                })
            } catch {
                issues.push({
                    id: `invalid-${issueKey}`,
                    label: line.label,
                    message:
                        "请填写有效的核销金额，最多保留两位小数；无需核销时可取消关联。",
                    targetId,
                })
                continue
            }
        }
        if (
            compareAmounts(line.amount, "0") < 0 ||
            (isReceipt && compareAmounts(line.amount, "0") === 0)
        ) {
            issues.push({
                id: `neg-${issueKey}`,
                label: line.label,
                message: isReceipt
                    ? "核销金额必须大于零；无需核销时请取消关联"
                    : "分配金额不能为负",
                targetId,
            })
        }
        if (compareAmounts(line.amount, line.openAmount) > 0) {
            issues.push({
                id: `over-${issueKey}`,
                label: line.label,
                message: isReceipt
                    ? `核销金额不可超过当前可核销余额 ${line.openAmount}（已扣除待审批占用）`
                    : `拟分配不可超过待核销余额 ${line.openAmount}`,
                targetId,
            })
        }
        if (!isReceipt && line.targetId !== taskReceivableAccountId) {
            issues.push({
                id: `task-target-${line.lineKey}`,
                label: line.label,
                message: "一次销项开票只能分配到当前任务绑定的应收款项",
            })
        }
    }
    if (compareAmounts(proposedAllocated, factAmountStr) > 0) {
        issues.push({
            id: "over-fact",
            label: isReceipt ? "本次核销" : "拟分配合计",
            message: isReceipt
                ? "本次核销合计超过到账金额，请减少核销金额。"
                : "拟分配合计超过记录金额",
            targetId: isReceipt
                ? "customer-receivables-session-allocations-title"
                : undefined,
        })
    }
    if (
        isReceipt &&
        allocations.filter((line) => compareAmounts(line.amount, "0") > 0)
            .length === 0
    ) {
        issues.push({
            id: "need-alloc",
            label: "核销分配",
            message: "提交审批至少需要一条核销分配",
            targetId: "customer-receivables-session-add-receivable",
        })
    }

    const canSubmit =
        canOperate &&
        session.leaseValid &&
        issues.length === 0 &&
        compareAmounts(factAmountStr, "0") > 0 &&
        session.status === "draft" &&
        result?.status !== "unknown" &&
        !saveMutation.isPending &&
        !postMutation.isPending

    const receiptFactIssues = isReceipt
        ? issues.filter((issue) =>
              ["receipt-date", "receipt-amount", "invoice-files"].includes(
                  issue.id,
              ),
          )
        : []

    function addFromPool(target: AllocationTarget) {
        if (allocations.some((a) => a.targetId === target.targetId)) return
        if (target.counterpartyPartyId !== session.counterpartyPartyId) {
            setActionError("不能跨结算公司核销，请选择当前结算公司的应收款项。")
            return
        }
        if (!isReceipt && target.targetId !== taskReceivableAccountId) {
            setActionError("一次销项开票只能选择当前任务绑定的应收款项。")
            return
        }
        const alreadyAllocated = sumAmounts(
            allocations.map((line) => line.amount),
        )
        const remaining = subtractAmounts(factAmountStr, alreadyAllocated, true)
        const fill =
            compareAmounts(remaining, "0") > 0
                ? money(minAmount(target.openAmount, remaining))
                : ""
        setAllocations((prev) => [
            ...prev,
            {
                lineKey: `line_${target.targetId}_${Date.now()}`,
                targetId: target.targetId,
                targetKind: target.targetKind,
                label: target.label,
                salesOrderNo: target.salesOrderNo,
                openAmount: target.openAmount,
                amount: fill,
                baselineVersion: target.baselineVersion,
            },
        ])
    }

    /** 批量加入时逐笔扣减剩余金额，取消选择弹窗不改变本次分配。 */
    function addTargetsFromPool(targets: readonly AllocationTarget[]) {
        if (
            !canOperate ||
            locked ||
            saveMutation.isPending ||
            postMutation.isPending
        )
            return
        if (
            targets.some(
                (target) =>
                    target.counterpartyPartyId !== session.counterpartyPartyId,
            )
        ) {
            setActionError("不能跨结算公司核销，请选择当前结算公司的应收款项。")
            return
        }
        setAllocations((prev) => {
            const next = [...prev]
            let remaining = subtractAmounts(
                factAmountStr,
                sumAmounts(prev.map((line) => line.amount)),
                true,
            )
            for (const target of targets) {
                if (
                    next.some((line) => line.targetId === target.targetId) ||
                    compareAmounts(target.openAmount, "0") <= 0
                )
                    continue
                const fill =
                    compareAmounts(remaining, "0") > 0
                        ? money(minAmount(target.openAmount, remaining))
                        : ""
                next.push({
                    lineKey: `line_${target.targetId}`,
                    targetId: target.targetId,
                    targetKind: target.targetKind,
                    label: target.label,
                    salesOrderNo: target.salesOrderNo,
                    openAmount: target.openAmount,
                    amount: fill,
                    baselineVersion: target.baselineVersion,
                })
                remaining = subtractAmounts(remaining, fill, true)
            }
            return next
        })
    }

    function updateAmount(lineKey: string, amount: string) {
        setAllocations((prev) =>
            prev.map((a) => (a.lineKey === lineKey ? { ...a, amount } : a)),
        )
    }

    function removeLine(lineKey: string) {
        if (
            !canOperate ||
            locked ||
            saveMutation.isPending ||
            postMutation.isPending
        )
            return
        const index = allocations.findIndex((line) => line.lineKey === lineKey)
        if (index < 0) return
        setRemovedLine({ line: allocations[index], index })
        setAllocations((prev) =>
            prev.filter((line) => line.lineKey !== lineKey),
        )
    }

    function undoRemoveLine() {
        if (
            !removedLine ||
            !canOperate ||
            locked ||
            saveMutation.isPending ||
            postMutation.isPending
        )
            return
        const { line, index } = removedLine
        setAllocations((prev) => {
            if (
                prev.some(
                    (item) =>
                        item.targetId === line.targetId &&
                        item.targetKind === line.targetKind,
                )
            )
                return prev
            const restored = [...prev]
            restored.splice(Math.min(index, restored.length), 0, line)
            return restored
        })
        setRemovedLine(null)
    }

    function fillLineAmount(target: AllocationDraftLine) {
        const others = sumAmounts(
            allocations
                .filter((line) => line.lineKey !== target.lineKey)
                .map((line) => line.amount),
        )
        const remaining = subtractAmounts(factAmountStr, others, true)
        const fill = minAmount(target.openAmount, remaining)
        setAllocations((prev) =>
            prev.map((a) =>
                a.lineKey === target.lineKey
                    ? { ...a, amount: amountOrZero(fill) }
                    : a,
            ),
        )
    }

    async function doSaveDraft() {
        setRemovedLine(null)
        if (!canOperate) {
            setActionError(permissionReason ?? "当前账号没有执行此操作的权限。")
            return
        }
        setActionError(null)
        try {
            const fact = factFromValues(form.state.values, isReceipt)
            const next = await saveMutation.mutateAsync({
                draftSessionId: session.draftSessionId,
                fact,
                allocations,
                editVersion,
            })
            setEditVersion(next.editVersion)
            setDraftSavedAt(next.savedAt)
            if (isReceipt && next.approval) setReceiptApproval(next.approval)
            baselineRef.current = snapshot()
            setResult(null)
        } catch (err) {
            setActionError(getErrorMessage(err, "保存草稿失败，请核对后重试。"))
            showPendingResult()
        }
    }

    function showPendingResult() {
        const pending = session.ownerId
            ? readReceiptSession(session.ownerId, session.draftSessionId)
                  ?.pending
            : undefined
        if (!pending) return
        setResult({
            status: "unknown",
            title:
                pending.kind === "save"
                    ? "草稿保存结果待确认"
                    : resultText.unknown,
            description: "上次操作尚未确认，请核对结果后继续。",
            pendingKey: pending.input.idempotencyKey,
        })
        setConfirmOpen(false)
    }

    async function doPost(resubmissionReason?: string) {
        setRemovedLine(null)
        if (!canOperate) {
            setActionError(permissionReason ?? "当前账号没有执行此操作的权限。")
            setConfirmOpen(false)
            return
        }
        if (
            !isReceipt &&
            (!workItemId || !expectedTaskVersion || !taskReceivableAccountId)
        ) {
            setActionError("销项开票必须由当前负责人从工作台开票任务进入。")
            setConfirmOpen(false)
            return
        }
        setActionError(null)
        idempotencyRef.current = crypto.randomUUID()
        try {
            const fact = factFromValues(form.state.values, isReceipt)
            let submittedVersion = editVersion
            if (
                isReceipt &&
                (existing || form.state.values.receiptFiles.length > 0)
            ) {
                const saved = await saveMutation.mutateAsync({
                    draftSessionId: session.draftSessionId,
                    fact,
                    allocations,
                    editVersion,
                })
                submittedVersion = saved.editVersion
            }
            const command: PostAllocationInput = {
                resubmissionReason,
                workItemId: isReceipt ? undefined : workItemId,
                expectedTaskVersion: isReceipt
                    ? undefined
                    : expectedTaskVersion,
                draftSessionId: session.draftSessionId,
                editVersion: submittedVersion,
                idempotencyKey: idempotencyRef.current,
                fact: isReceipt
                    ? { ...fact, receiptFiles: [], receiptFileNames: [] }
                    : { ...fact },
                allocations: allocations.map((line) => ({ ...line })),
            }
            lastPostInputRef.current = command
            const res = await postMutation.mutateAsync(command)
            applyPostResult(res)
        } catch (err) {
            setActionError(getErrorMessage(err, "提交失败，请核对后重试。"))
            showPendingResult()
            setConfirmOpen(false)
        }
    }

    function applyPostResult(res: PostAllocationResult) {
        if (res.status === "succeeded") {
            setPostedLocally(true)
            setConfirmOpen(false)
            if (res.mode === "receipt") {
                setResult(null)
                onPosted(res)
                return
            }
            setResult({
                status: "succeeded",
                title: "销项发票已登记并分配",
                description: `已生效单号 ${res.factNo}。未分配余额 ${res.unallocatedAmount}。`,
                reference: res.factNo,
                facts: [
                    {
                        label: "发票号码",
                        value: res.factNo,
                    },
                    { label: "净已分配", value: res.allocatedTotal },
                    { label: "未分配余额", value: res.unallocatedAmount },
                    { label: "往来主体", value: session.counterpartyPartyName },
                ],
                returnTo: res.returnTo,
            })
            onPosted(res)
            return
        }
        if (res.status === "unknown") {
            setResult({
                status: "unknown",
                title: resultText.unknown,
                description: res.message,
                pendingKey: res.idempotencyKey,
            })
            setConfirmOpen(false)
            return
        }
        if (res.code === "DUPLICATE_INVOICE") {
            setResult({
                status: "failed",
                title: "发票号码重复",
                description: res.message,
                reference: res.existingInvoiceNo,
                facts: res.existingInvoiceId
                    ? [
                          {
                              label: "已有发票",
                              value: res.existingInvoiceNo ?? "",
                          },
                      ]
                    : undefined,
            })
            setConfirmOpen(false)
            return
        }
        if (res.code === "BALANCE_CONFLICT" || res.code === "OVER_ALLOCATE") {
            setActionError(res.message)
            if (res.refreshedTargets) {
                setAllocations((prev) =>
                    prev.map((line) => {
                        const hit = res.refreshedTargets?.find(
                            (t) => t.targetId === line.targetId,
                        )
                        return hit
                            ? { ...line, openAmount: hit.openAmount }
                            : line
                    }),
                )
            }
            setConfirmOpen(false)
            return
        }
        setActionError(res.message)
        setConfirmOpen(false)
    }

    async function resolveUnknown() {
        if (!result?.pendingKey) return
        try {
            const pending = session.ownerId
                ? readReceiptSession(session.ownerId, session.draftSessionId)
                      ?.pending
                : undefined
            if (pending?.kind === "save") {
                await saveMutation.mutateAsync(pending.input)
                setResult(null)
                setActionError(null)
                return
            }
            const input = pending?.input ?? lastPostInputRef.current
            if (!input) return
            const res = await resolveMutation.mutateAsync(input)
            if (res) applyPostResult(res)
        } catch (error) {
            setActionError(
                getErrorMessage(error, "暂时无法核对结果，请稍后重试。"),
            )
        }
    }

    const locked =
        (!isReceipt && existing) ||
        session.status === "posted" ||
        postedLocally ||
        result?.status === "unknown"

    return {
        form,
        isReceipt,
        existing,
        locked,
        receiptApproval,
        allocations,
        editVersion,
        draftSavedAt,
        temporarySaved,
        postedLocally,
        result,
        actionError,
        confirmOpen,
        setConfirmOpen,
        leaveConfirmOpen,
        setLeaveConfirmOpen,
        removedLine,
        undoRemoveLine,
        issues,
        receiptFactIssues,
        canSubmit,
        factAmountStr,
        proposedAllocated,
        proposedUnallocated,
        addFromPool,
        addTargetsFromPool,
        updateAmount,
        removeLine,
        fillLineAmount,
        requestClose,
        discardAndClose,
        doSaveDraft,
        doPost,
        resolveUnknown,
        saveMutation,
        postMutation,
        resolveMutation,
    }
}
