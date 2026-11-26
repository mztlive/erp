"use client"

import { useEffect, useState } from "react"

import {
    FormalActionConfirmDialog,
    OptionCombobox,
    ReasonTextareaField,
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { LoadingButton } from "@/components/ui/loading-button"
import { RequiredMark } from "@/components/ui/required-mark"
import { WarehouseSearchCombobox } from "@/features/entity-selectors/components/warehouse-search-combobox"
import type {
    SalesReturnCaseRow,
    SalesReturnQualityResult,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    useCompleteSalesReturnCaseMutation,
    useReshipSalesReturnCaseMutation,
    useVoidSalesReturnCaseMutation,
    useWarehouseInspectSalesReturnCaseMutation,
} from "@/features/sales-orders/hooks/use-sales-return-cases"
import { formatQty } from "@/features/sales-orders/lib/acceptance-model"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"

export function SalesReturnReshipDialog({
    target,
    lineLabels,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    lineLabels?: ReadonlyMap<string, string>
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useReshipSalesReturnCaseMutation()
    const [quantities, setQuantities] = useState<Record<string, string>>({})
    const [warehouseId, setWarehouseId] = useState("")
    const [carrier, setCarrier] = useState("")
    const [trackingNo, setTrackingNo] = useState("")
    const [note, setNote] = useState("")
    const [errorMessage, setErrorMessage] = useState<string | null>(null)

    useEffect(() => {
        if (!target) return
        setErrorMessage(null)
        setWarehouseId("")
        setCarrier("")
        setTrackingNo("")
        setNote("")
        const next: Record<string, string> = {}
        for (const line of target.lines) {
            if (compareDecimal(line.remainingReshipQuantity, "0", 6) > 0) {
                next[line.id] = formatQty(line.remainingReshipQuantity)
            }
        }
        setQuantities(next)
    }, [target])

    const pendingLines = (target?.lines ?? []).filter(
        (line) => compareDecimal(line.remainingReshipQuantity, "0", 6) > 0,
    )
    const busy = mutation.isPending

    const handleSubmit = async (event: React.FormEvent) => {
        event.preventDefault()
        if (!target || busy) return
        setErrorMessage(null)

        const payloadLines: Array<{
            salesReturnLineId: string
            quantity: string
        }> = []
        for (const line of pendingLines) {
            const raw = (quantities[line.id] ?? "").trim()
            if (!raw) continue
            try {
                parseDecimal(raw, { maxScale: 6 })
            } catch {
                setErrorMessage("请填写合法的补发数量（最多 6 位小数）。")
                return
            }
            if (compareDecimal(raw, "0", 6) <= 0) {
                setErrorMessage("补发数量必须大于 0。")
                return
            }
            if (compareDecimal(raw, line.remainingReshipQuantity, 6) > 0) {
                setErrorMessage("本次补发数量不能超过剩余待补数量。")
                return
            }
            payloadLines.push({ salesReturnLineId: line.id, quantity: raw })
        }
        if (payloadLines.length === 0) {
            setErrorMessage("请至少填写一条补发明细数量。")
            return
        }

        try {
            const updated = await mutation.mutateAsync({
                caseId: target.id,
                expectedVersion: target.version,
                warehouseId: warehouseId || undefined,
                carrier: carrier || undefined,
                trackingNo: trackingNo || undefined,
                note: note || undefined,
                lines: payloadLines,
                idempotencyKey: `reship-${target.id}-${crypto.randomUUID()}`,
            })
            onSucceeded?.(updated)
            onClose()
        } catch (error) {
            setErrorMessage(
                getErrorMessage(
                    error,
                    "执行补发/重做失败，请检查库存或稍后重试。",
                ),
            )
        }
    }

    return (
        <Dialog
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open && !busy) onClose()
            }}
        >
            <DialogContent
                size="lg"
                scroll="body"
                closeButtonId="sales-return-reship-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>
                        执行补发 / 重做 · {target?.returnNo}
                    </DialogTitle>
                    <DialogDescription>
                        仓发补发将校验目标仓可用库存并直接出库（库存不足会阻断）；供应商直发、电子交付或服务重做不改动自有库存与应付。补发完成后会唤醒销售的客户验收任务。
                    </DialogDescription>
                </DialogHeader>

                <form
                    id="sales-return-reship-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        <div className="space-y-2">
                            <p className="text-xs font-medium text-foreground">
                                待补发明细
                            </p>
                            {pendingLines.map((line) => {
                                const seg = toAutomationIdSegment(line.id)
                                return (
                                    <div
                                        key={line.id}
                                        className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border/80 bg-surface-sunken/40 px-3 py-2.5"
                                    >
                                        <div className="min-w-0 flex-1">
                                            <p className="text-body-compact font-medium text-foreground">
                                                {lineLabels?.get(
                                                    line.salesOrderLineId,
                                                ) || "销售明细"}
                                            </p>
                                            <p className="num text-xs text-muted-foreground">
                                                申请{" "}
                                                {formatQty(
                                                    line.requestedQuantity,
                                                )}{" "}
                                                · 已补{" "}
                                                {formatQty(
                                                    line.reshippedQuantity,
                                                )}{" "}
                                                · 剩余{" "}
                                                {formatQty(
                                                    line.remainingReshipQuantity,
                                                )}
                                            </p>
                                        </div>
                                        <div className="flex items-center gap-1.5">
                                            <label
                                                htmlFor={`sales-return-reship-qty-${seg}`}
                                                className="text-xs text-muted-foreground"
                                            >
                                                本次补发
                                            </label>
                                            <Input
                                                id={`sales-return-reship-qty-${seg}`}
                                                size="sm"
                                                className="num w-24 text-right"
                                                inputMode="decimal"
                                                disabled={busy}
                                                value={
                                                    quantities[line.id] ?? ""
                                                }
                                                onChange={(event) =>
                                                    setQuantities((prev) => ({
                                                        ...prev,
                                                        [line.id]:
                                                            event.target.value,
                                                    }))
                                                }
                                            />
                                        </div>
                                    </div>
                                )
                            })}
                        </div>

                        <Field>
                            <FieldLabel htmlFor="sales-return-reship-warehouse">
                                仓发出库仓库（仓发补发选填，默认沿用原仓）
                            </FieldLabel>
                            <WarehouseSearchCombobox
                                id="sales-return-reship-warehouse"
                                value={warehouseId}
                                onValueChange={(next) =>
                                    setWarehouseId(next ?? "")
                                }
                                disabled={busy}
                                placeholder="供应商直发/电子/服务可留空"
                            />
                        </Field>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <Field>
                                <FieldLabel htmlFor="sales-return-reship-carrier">
                                    物流公司（物理补发选填）
                                </FieldLabel>
                                <Input
                                    id="sales-return-reship-carrier"
                                    value={carrier}
                                    disabled={busy}
                                    placeholder="如：顺丰、中通"
                                    onChange={(event) =>
                                        setCarrier(event.target.value)
                                    }
                                />
                            </Field>
                            <Field>
                                <FieldLabel htmlFor="sales-return-reship-tracking-no">
                                    物流单号（物理补发选填）
                                </FieldLabel>
                                <Input
                                    id="sales-return-reship-tracking-no"
                                    className="num font-mono"
                                    value={trackingNo}
                                    disabled={busy}
                                    placeholder="输入新包裹运单号"
                                    onChange={(event) =>
                                        setTrackingNo(event.target.value)
                                    }
                                />
                            </Field>
                        </div>

                        <ReasonTextareaField
                            id="sales-return-reship-note"
                            mode="utf8-bytes"
                            max={512}
                            label="补发 / 重做说明（选填）"
                            rows={2}
                            disabled={busy}
                            value={note}
                            onChange={setNote}
                            placeholder="记录补发备注或重做交付说明"
                        />

                        {errorMessage ? (
                            <Alert variant="destructive" role="alert">
                                <AlertTitle>补发未完成</AlertTitle>
                                <AlertDescription>
                                    {errorMessage}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>

                    <DialogFooter>
                        <Button
                            id="sales-return-reship-cancel"
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="sales-return-reship-submit"
                            type="submit"
                            size="sm"
                            loading={busy}
                            disabled={busy || pendingLines.length === 0}
                        >
                            {busy ? "提交中…" : "确认补发 / 重做"}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

type InspectDraft = {
    receivedQuantity: string
    qualityResult: SalesReturnQualityResult
    restockableQuantity: string
}

export function SalesReturnWarehouseInspectDialog({
    target,
    lineLabels,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    lineLabels?: ReadonlyMap<string, string>
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useWarehouseInspectSalesReturnCaseMutation()
    const [warehouseId, setWarehouseId] = useState("")
    const [drafts, setDrafts] = useState<Record<string, InspectDraft>>({})
    const [note, setNote] = useState("")
    const [errorMessage, setErrorMessage] = useState<string | null>(null)

    useEffect(() => {
        if (!target) return
        setErrorMessage(null)
        setWarehouseId("")
        setNote("")
        const next: Record<string, InspectDraft> = {}
        for (const line of target.lines) {
            if (line.receivedQuantity == null) {
                next[line.id] = {
                    receivedQuantity: formatQty(line.requestedQuantity),
                    qualityResult: "qualified",
                    restockableQuantity: formatQty(line.requestedQuantity),
                }
            }
        }
        setDrafts(next)
    }, [target])

    const uninspectedLines = (target?.lines ?? []).filter(
        (line) => line.receivedQuantity == null,
    )
    const busy = mutation.isPending

    const handleSubmit = async (event: React.FormEvent) => {
        event.preventDefault()
        if (!target || busy) return
        setErrorMessage(null)

        if (!warehouseId) {
            setErrorMessage("请选择退货入仓的目标仓库。")
            return
        }

        const payloadLines: Array<{
            salesReturnLineId: string
            receivedQuantity: string
            qualityResult: SalesReturnQualityResult
            restockableQuantity: string
        }> = []
        for (const line of uninspectedLines) {
            const draft = drafts[line.id]
            if (!draft) continue
            try {
                parseDecimal(draft.receivedQuantity, { maxScale: 6 })
                parseDecimal(draft.restockableQuantity, { maxScale: 6 })
            } catch {
                setErrorMessage(
                    "实退与可入库数量须为合法数字（最多 6 位小数）。",
                )
                return
            }
            if (
                compareDecimal(draft.receivedQuantity, "0", 6) < 0 ||
                compareDecimal(
                    draft.receivedQuantity,
                    line.requestedQuantity,
                    6,
                ) > 0
            ) {
                setErrorMessage("实退数量不能为负且不能超过申请数量。")
                return
            }
            if (
                compareDecimal(draft.restockableQuantity, "0", 6) < 0 ||
                compareDecimal(
                    draft.restockableQuantity,
                    draft.receivedQuantity,
                    6,
                ) > 0
            ) {
                setErrorMessage("可重新入库数量不能为负且不能超过实退数量。")
                return
            }
            if (
                draft.qualityResult === "unqualified" &&
                compareDecimal(draft.restockableQuantity, "0", 6) > 0
            ) {
                setErrorMessage("质检不合格的商品可重新入库数量必须为 0。")
                return
            }
            payloadLines.push({
                salesReturnLineId: line.id,
                receivedQuantity: draft.receivedQuantity.trim(),
                qualityResult: draft.qualityResult,
                restockableQuantity: draft.restockableQuantity.trim(),
            })
        }

        try {
            const updated = await mutation.mutateAsync({
                caseId: target.id,
                expectedVersion: target.version,
                warehouseId,
                note: note || undefined,
                lines: payloadLines,
            })
            onSucceeded?.(updated)
            onClose()
        } catch (error) {
            setErrorMessage(
                getErrorMessage(error, "提交仓储退货验收失败，请稍后重试。"),
            )
        }
    }

    return (
        <Dialog
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open && !busy) onClose()
            }}
        >
            <DialogContent
                size="lg"
                scroll="body"
                closeButtonId="sales-return-inspect-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>仓储退货验收 · {target?.returnNo}</DialogTitle>
                    <DialogDescription>
                        核对退回公司仓实物数量与质检结论；质检合格且可重新入库数量大于
                        0 时，系统自动增加该仓库可用库存并登记销售退回入库流水。
                    </DialogDescription>
                </DialogHeader>

                <form
                    id="sales-return-inspect-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        <Field>
                            <FieldLabel htmlFor="sales-return-inspect-warehouse">
                                退入公司仓库
                                <RequiredMark />
                            </FieldLabel>
                            <WarehouseSearchCombobox
                                id="sales-return-inspect-warehouse"
                                value={warehouseId}
                                onValueChange={(next) =>
                                    setWarehouseId(next ?? "")
                                }
                                disabled={busy}
                                placeholder="搜索并选择退货入库仓库"
                            />
                        </Field>

                        <div className="space-y-3">
                            {uninspectedLines.map((line) => {
                                const seg = toAutomationIdSegment(line.id)
                                const draft = drafts[line.id] ?? {
                                    receivedQuantity: formatQty(
                                        line.requestedQuantity,
                                    ),
                                    qualityResult: "qualified" as const,
                                    restockableQuantity: formatQty(
                                        line.requestedQuantity,
                                    ),
                                }
                                return (
                                    <div
                                        key={line.id}
                                        className="space-y-2.5 rounded-lg border border-border/80 bg-surface-sunken/40 p-3"
                                    >
                                        <div className="flex items-baseline justify-between gap-2">
                                            <span className="text-body-compact font-medium text-foreground">
                                                {lineLabels?.get(
                                                    line.salesOrderLineId,
                                                ) || "销售明细"}
                                            </span>
                                            <span className="num text-xs text-muted-foreground">
                                                申请退回{" "}
                                                {formatQty(
                                                    line.requestedQuantity,
                                                )}
                                            </span>
                                        </div>
                                        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
                                            <Field>
                                                <FieldLabel
                                                    htmlFor={`sales-return-inspect-received-${seg}`}
                                                >
                                                    实退数量
                                                    <RequiredMark />
                                                </FieldLabel>
                                                <Input
                                                    id={`sales-return-inspect-received-${seg}`}
                                                    size="sm"
                                                    className="num text-right"
                                                    inputMode="decimal"
                                                    disabled={busy}
                                                    value={
                                                        draft.receivedQuantity
                                                    }
                                                    onChange={(event) => {
                                                        const received =
                                                            event.target.value
                                                        setDrafts((prev) => ({
                                                            ...prev,
                                                            [line.id]: {
                                                                ...draft,
                                                                receivedQuantity:
                                                                    received,
                                                                restockableQuantity:
                                                                    draft.qualityResult ===
                                                                    "qualified"
                                                                        ? received
                                                                        : "0",
                                                            },
                                                        }))
                                                    }}
                                                />
                                            </Field>
                                            <Field>
                                                <FieldLabel
                                                    htmlFor={`sales-return-inspect-quality-${seg}`}
                                                >
                                                    质检结论
                                                    <RequiredMark />
                                                </FieldLabel>
                                                <OptionCombobox
                                                    id={`sales-return-inspect-quality-${seg}`}
                                                    size="sm"
                                                    allowClear={false}
                                                    disabled={busy}
                                                    value={draft.qualityResult}
                                                    options={[
                                                        {
                                                            value: "qualified",
                                                            label: "合格（可入库）",
                                                        },
                                                        {
                                                            value: "unqualified",
                                                            label: "不合格（不可入库）",
                                                        },
                                                    ]}
                                                    onValueChange={(value) => {
                                                        const nextQuality =
                                                            (value as SalesReturnQualityResult) ??
                                                            "qualified"
                                                        setDrafts((prev) => ({
                                                            ...prev,
                                                            [line.id]: {
                                                                ...draft,
                                                                qualityResult:
                                                                    nextQuality,
                                                                restockableQuantity:
                                                                    nextQuality ===
                                                                    "unqualified"
                                                                        ? "0"
                                                                        : draft.receivedQuantity,
                                                            },
                                                        }))
                                                    }}
                                                />
                                            </Field>
                                            <Field>
                                                <FieldLabel
                                                    htmlFor={`sales-return-inspect-restock-${seg}`}
                                                >
                                                    可重新入库数
                                                    <RequiredMark />
                                                </FieldLabel>
                                                <Input
                                                    id={`sales-return-inspect-restock-${seg}`}
                                                    size="sm"
                                                    className="num text-right"
                                                    inputMode="decimal"
                                                    disabled={
                                                        busy ||
                                                        draft.qualityResult ===
                                                            "unqualified"
                                                    }
                                                    value={
                                                        draft.restockableQuantity
                                                    }
                                                    onChange={(event) =>
                                                        setDrafts((prev) => ({
                                                            ...prev,
                                                            [line.id]: {
                                                                ...draft,
                                                                restockableQuantity:
                                                                    event.target
                                                                        .value,
                                                            },
                                                        }))
                                                    }
                                                />
                                                <FieldDescription>
                                                    合格入库将增加可用库存
                                                </FieldDescription>
                                            </Field>
                                        </div>
                                    </div>
                                )
                            })}
                        </div>

                        <ReasonTextareaField
                            id="sales-return-inspect-note"
                            mode="utf8-bytes"
                            max={512}
                            label="仓储验收备注（选填）"
                            rows={2}
                            disabled={busy}
                            value={note}
                            onChange={setNote}
                            placeholder="记录外包装或质检情况"
                        />

                        {errorMessage ? (
                            <Alert variant="destructive" role="alert">
                                <AlertTitle>提交失败</AlertTitle>
                                <AlertDescription>
                                    {errorMessage}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>

                    <DialogFooter>
                        <Button
                            id="sales-return-inspect-cancel"
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="sales-return-inspect-submit"
                            type="submit"
                            size="sm"
                            loading={busy}
                            disabled={busy || uninspectedLines.length === 0}
                        >
                            {busy ? "提交中…" : "确认退货验收并入库"}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

export function SalesReturnCompleteDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useCompleteSalesReturnCaseMutation()
    const [note, setNote] = useState("")

    return (
        <FormalActionConfirmDialog
            id="sales-return-complete"
            layout="compact"
            actionVariant="default"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    setNote("")
                    onClose()
                }
            }}
            title={`确认结案 ${target?.returnNo ?? ""}？`}
            description="结案后本异常处理单变为已完成状态，不再允许补发、验收或作废。"
            actionLabel="确认结案"
            confirmLabel="确认结案"
            fromStatus={{
                label: target?.statusLabel ?? "处理中",
                tone: target?.statusTone ?? "info",
            }}
            toStatus={{ label: "已完成", tone: "success" }}
            formContent={
                <ReasonTextareaField
                    id="sales-return-complete-note"
                    mode="utf8-bytes"
                    max={512}
                    label="结案说明（选填）"
                    rows={2}
                    value={note}
                    onChange={setNote}
                    placeholder="可补充售后处理结论"
                />
            }
            onConfirm={async () => {
                if (!target) return
                const updated = await mutation.mutateAsync({
                    caseId: target.id,
                    expectedVersion: target.version,
                    note: note || undefined,
                })
                onSucceeded?.(updated)
                setNote("")
                onClose()
            }}
        />
    )
}

export function SalesReturnVoidDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useVoidSalesReturnCaseMutation()
    const [reason, setReason] = useState("")

    return (
        <FormalActionConfirmDialog
            id="sales-return-void"
            layout="compact"
            actionVariant="destructive"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    setReason("")
                    onClose()
                }
            }}
            title={`作废 ${target?.returnNo ?? ""}？`}
            description="仅尚未发生仓储验收、补发或关联采购退货的处理单可作废；作废后原交付批次将恢复可验收数量。"
            actionLabel="作废"
            confirmLabel="确认作废"
            fromStatus={{
                label: target?.statusLabel ?? "处理中",
                tone: target?.statusTone ?? "info",
            }}
            toStatus={{ label: "已作废", tone: "void" }}
            confirmDisabled={!reason.trim()}
            formContent={
                <ReasonTextareaField
                    id="sales-return-void-reason"
                    mode="utf8-bytes"
                    max={512}
                    label="作废原因"
                    required
                    rows={2}
                    value={reason}
                    onChange={setReason}
                    placeholder="说明取消原因"
                />
            }
            onConfirm={async () => {
                if (!target) return
                const updated = await mutation.mutateAsync({
                    caseId: target.id,
                    expectedVersion: target.version,
                    reason,
                })
                onSucceeded?.(updated)
                setReason("")
                onClose()
            }}
        />
    )
}
