"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import { useStore } from "@tanstack/react-form"
import { CircleAlertIcon, TriangleAlertIcon } from "lucide-react"
import { z } from "zod"

import {
    DetailFormGrid,
    DetailInlineTable,
    FormalActionConfirmDialog,
    OptionCombobox,
    QuantityValue,
    ReasonTextareaField,
} from "@/components/business"
import { useAppForm } from "@/components/form"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { NativeCheckbox } from "@/components/ui/checkbox"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogDescription,
    DialogFooter,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import {
    Field,
    FieldDescription,
    FieldError,
    FieldLabel,
} from "@/components/ui/field"
import { FileUpload } from "@/components/ui/file-upload"
import { Input } from "@/components/ui/input"
import { LoadingButton } from "@/components/ui/loading-button"
import { RequiredMark } from "@/components/ui/required-mark"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { WarehouseSearchCombobox } from "@/features/entity-selectors/components/warehouse-search-combobox"
import { uploadEvidenceFileAsset } from "@/features/file-assets/api/file-assets"
import {
    SALES_RETURN_ROUTE_LABEL,
    type CancelSalesReturnCaseApprovalInput,
    type CompleteSalesReturnCaseInput,
    type ReshipSalesReturnCaseInput,
    type SalesReturnCaseRow,
    type SalesReturnLineRow,
    type SalesReturnQualityResult,
    type SalesReturnRoute,
    type SubmitSalesReturnCaseInput,
    type UpdateSalesReturnCaseDraftInput,
    type VoidSalesReturnCaseInput,
    type WarehouseInspectSalesReturnInput,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    useCancelSalesReturnCaseApprovalMutation,
    useCompleteSalesReturnCaseMutation,
    useReshipSalesReturnCaseMutation,
    useSubmitSalesReturnCaseMutation,
    useUpdateSalesReturnCaseDraftMutation,
    useVoidSalesReturnCaseMutation,
    useWarehouseInspectSalesReturnCaseMutation,
} from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatQty,
    isPositiveQty,
} from "@/features/sales-orders/lib/acceptance-model"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    compareDecimal,
    formatCurrencyFixed,
    parseDecimal,
    sumFixed,
} from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
} from "@/lib/formal-command"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import { isWorkspaceFrameActive } from "@/lib/workspace-hotkeys"

const MAX_EVIDENCE_BYTES = 5 * 1024 * 1024
const NOTE_MAX_CHARS = 170
const NOTE_MAX_BYTES = 512

const optionalNoteSchema = z
    .string()
    .refine(
        (value) =>
            Array.from(value).length <= NOTE_MAX_CHARS &&
            utf8ByteLength(value) <= NOTE_MAX_BYTES,
        `说明内容不能超过 ${NOTE_MAX_CHARS} 字（${NOTE_MAX_BYTES} 字节）。`,
    )

const requiredReasonSchema = z
    .string()
    .refine((value) => value.trim().length > 0, "请填写作废原因。")
    .refine(
        (value) =>
            Array.from(value).length <= NOTE_MAX_CHARS &&
            utf8ByteLength(value) <= NOTE_MAX_BYTES,
        `作废原因不能超过 ${NOTE_MAX_CHARS} 字（${NOTE_MAX_BYTES} 字节）。`,
    )

function validateOptionalNote(raw: string): string | undefined {
    const parsed = optionalNoteSchema.safeParse(raw)
    return parsed.success
        ? undefined
        : (parsed.error.issues[0]?.message ?? "说明内容过长。")
}

function validateVoidReason(raw: string): string | undefined {
    const parsed = requiredReasonSchema.safeParse(raw)
    return parsed.success
        ? undefined
        : (parsed.error.issues[0]?.message ?? "请填写作废原因。")
}

function hasOpenComboboxPopup(): boolean {
    if (typeof document === "undefined") return false
    return Boolean(
        document.querySelector(
            '[data-slot="combobox-content"][data-open], [role="listbox"]',
        ),
    )
}

function useActiveIframeEscapeDismiss(
    open: boolean,
    busy: boolean,
    onDismiss: () => void,
) {
    useEffect(() => {
        if (!open) return
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key !== "Escape" || event.isComposing || busy) return
            if (!isWorkspaceFrameActive()) return
            if (hasOpenComboboxPopup()) return
            event.preventDefault()
            event.stopPropagation()
            onDismiss()
        }
        document.addEventListener("keydown", onKeyDown)
        return () => document.removeEventListener("keydown", onKeyDown)
    }, [busy, onDismiss, open])
}

function resolveReturnLineDisplay(
    line: SalesReturnLineRow,
    lineLabels?: ReadonlyMap<string, string>,
    index = 0,
): { name: string; spec?: string; unit?: string } {
    const fallbackName =
        lineLabels?.get(line.salesOrderLineId) ||
        line.productName ||
        `商品明细 ${index + 1}`
    return {
        name: fallbackName,
        spec:
            line.specification && line.specification !== "无规格"
                ? line.specification
                : undefined,
        unit: line.unit,
    }
}

function validateReshipLineQty(
    raw: string,
    remaining: string,
): string | undefined {
    const trimmed = raw.trim()
    if (!trimmed) return undefined
    try {
        parseDecimal(trimmed, { maxScale: 6 })
    } catch {
        return "请输入合法数量（最多 6 位小数）"
    }
    if (compareDecimal(trimmed, "0", 6) <= 0) {
        return "补发数量须大于 0"
    }
    if (compareDecimal(trimmed, remaining, 6) > 0) {
        return `不能超过待补 ${formatQty(remaining)}`
    }
    return undefined
}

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
    const [uploading, setUploading] = useState(false)
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<ReshipSalesReturnCaseInput | null>(null)

    const pendingLines = useMemo(
        () =>
            (target?.lines ?? []).filter((line) =>
                isPositiveQty(line.remainingReshipQuantity),
            ),
        [target],
    )

    const hasDigitalOrService = pendingLines.some(
        (line) =>
            line.sourceFulfillmentFactType === "ELECTRONIC_DELIVERY" ||
            line.sourceFulfillmentFactType === "SERVICE_FULFILLMENT",
    )

    const defaults = useMemo(() => {
        const quantities: Record<string, string> = {}
        for (const line of pendingLines) {
            quantities[line.id] = formatQty(line.remainingReshipQuantity)
        }
        return {
            quantities,
            warehouseId: "",
            carrier: "",
            trackingNo: "",
            note: "",
            evidenceFile: null as File | null,
        }
    }, [pendingLines])

    const busy = uploading || mutation.isPending
    useActiveIframeEscapeDismiss(Boolean(target), busy, onClose)

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (!target || busy) return
            setErrorMessage(null)

            const slot = `sales-return-reship:${target.id}:v${target.version}`

            if (attemptRef.current) {
                try {
                    const updated = await mutation.mutateAsync(
                        attemptRef.current,
                    )
                    ledgerRef.current.settle(slot, "succeeded")
                    attemptRef.current = null
                    setOutcomeUnknown(false)
                    onSucceeded?.(updated)
                    onClose()
                } catch (error) {
                    const unknown = isCommandOutcomeUnknown(error)
                    setOutcomeUnknown(unknown)
                    if (!unknown) {
                        ledgerRef.current.settle(slot, "failed")
                        attemptRef.current = null
                    }
                    setErrorMessage(
                        getErrorMessage(
                            error,
                            unknown
                                ? "网络超时或结果未知，已锁定本次补发指令，请点击「核对提交结果」重试，避免重复出库。"
                                : "执行补发 / 重做失败，请检查库存或稍后重试。",
                        ),
                    )
                }
                return
            }

            const noteError = validateOptionalNote(value.note)
            if (noteError) {
                setErrorMessage(noteError)
                return
            }

            const payloadLines: Array<{
                salesReturnLineId: string
                quantity: string
            }> = []
            for (const line of pendingLines) {
                const raw = (value.quantities[line.id] ?? "").trim()
                if (!raw) continue
                const qtyErr = validateReshipLineQty(
                    raw,
                    line.remainingReshipQuantity,
                )
                if (qtyErr) {
                    setErrorMessage(qtyErr)
                    return
                }
                payloadLines.push({ salesReturnLineId: line.id, quantity: raw })
            }
            if (payloadLines.length === 0) {
                setErrorMessage("请至少填写一条补发明细数量。")
                return
            }

            try {
                let evidenceAttachmentId: string | undefined
                if (value.evidenceFile) {
                    setUploading(true)
                    const uploaded = await uploadEvidenceFileAsset(
                        value.evidenceFile,
                    )
                    evidenceAttachmentId = uploaded.id
                }
                const payloadBase: Omit<
                    ReshipSalesReturnCaseInput,
                    "idempotencyKey"
                > = {
                    caseId: target.id,
                    expectedVersion: target.version,
                    warehouseId: value.warehouseId || undefined,
                    carrier: value.carrier || undefined,
                    trackingNo: value.trackingNo || undefined,
                    note: value.note || undefined,
                    evidenceAttachmentId,
                    lines: payloadLines,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `reship-${target.id}`,
                    payloadBase,
                )
                const requestPayload: ReshipSalesReturnCaseInput = {
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                }
                attemptRef.current = requestPayload
                const updated = await mutation.mutateAsync(requestPayload)
                ledgerRef.current.settle(slot, "succeeded")
                attemptRef.current = null
                setOutcomeUnknown(false)
                onSucceeded?.(updated)
                onClose()
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                setOutcomeUnknown(unknown)
                if (!unknown) {
                    ledgerRef.current.settle(slot, "failed")
                    attemptRef.current = null
                }
                setErrorMessage(
                    getErrorMessage(
                        error,
                        unknown
                            ? "网络超时或结果未知，已锁定本次补发指令，请点击「核对提交结果」重试，避免重复出库。"
                            : "执行补发 / 重做失败，请检查库存或稍后重试。",
                    ),
                )
            } finally {
                setUploading(false)
            }
        },
    })

    useEffect(() => {
        attemptRef.current = null
        setOutcomeUnknown(false)
        setErrorMessage(null)
        if (!target) return
        form.reset(defaults)
    }, [defaults, form, target])

    const values = useStore(form.store, (state) => state.values)
    const noteError =
        values.note.length > 0 ? validateOptionalNote(values.note) : undefined
    const locked = busy || outcomeUnknown

    const lineErrors = useMemo(() => {
        const map = new Map<string, string>()
        for (const line of pendingLines) {
            const err = validateReshipLineQty(
                values.quantities[line.id] ?? "",
                line.remainingReshipQuantity,
            )
            if (err) map.set(line.id, err)
        }
        return map
    }, [pendingLines, values.quantities])

    const hasPositiveEntry = pendingLines.some((line) => {
        const raw = (values.quantities[line.id] ?? "").trim()
        return Boolean(raw) && !lineErrors.has(line.id)
    })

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
                        执行补发 / 重做 ·{" "}
                        <span className="num break-all">
                            {target?.returnNo}
                        </span>
                    </DialogTitle>
                    <DialogDescription>
                        仓发补发将校验目标仓可用库存并直接出库（库存不足会阻断）；供应商直发、电子交付或服务重做不改动自有库存与应付。补发完成后会唤醒销售的客户验收任务。
                    </DialogDescription>
                </DialogHeader>

                <form
                    id="sales-return-reship-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody>
                        <DetailFormGrid
                            layout="stack"
                            className="@container space-y-4"
                        >
                            <div className="space-y-2">
                                <FieldLabel>
                                    待补发明细
                                    <RequiredMark />
                                </FieldLabel>
                                <DetailInlineTable
                                    frame="inline"
                                    inputStyle="bordered"
                                >
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>商品明细</TableHead>
                                                <TableHead data-align="end">
                                                    申请 / 已补
                                                </TableHead>
                                                <TableHead data-align="end">
                                                    剩余待补
                                                </TableHead>
                                                <TableHead
                                                    data-align="end"
                                                    className="w-32"
                                                >
                                                    本次补发
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {pendingLines.map((line, index) => {
                                                const seg =
                                                    toAutomationIdSegment(
                                                        line.id,
                                                    )
                                                const meta =
                                                    resolveReturnLineDisplay(
                                                        line,
                                                        lineLabels,
                                                        index,
                                                    )
                                                const qtyError = lineErrors.get(
                                                    line.id,
                                                )
                                                return (
                                                    <TableRow key={line.id}>
                                                        <TableCell className="whitespace-normal">
                                                            <div className="font-medium text-foreground">
                                                                {meta.name}
                                                            </div>
                                                            {meta.spec ? (
                                                                <div className="num mt-0.5 text-xs text-muted-foreground">
                                                                    {meta.spec}
                                                                </div>
                                                            ) : null}
                                                        </TableCell>
                                                        <TableCell data-align="end">
                                                            <span className="num inline-flex items-baseline justify-end gap-1 text-muted-foreground">
                                                                <QuantityValue
                                                                    value={
                                                                        line.requestedQuantity
                                                                    }
                                                                    unit={
                                                                        meta.unit
                                                                    }
                                                                    className="text-muted-foreground"
                                                                />
                                                                <span>/</span>
                                                                <span>
                                                                    {formatQty(
                                                                        line.reshippedQuantity,
                                                                    )}
                                                                </span>
                                                            </span>
                                                        </TableCell>
                                                        <TableCell data-align="end">
                                                            <QuantityValue
                                                                value={
                                                                    line.remainingReshipQuantity
                                                                }
                                                                unit={meta.unit}
                                                                className="font-medium text-warning-soft-foreground"
                                                            />
                                                        </TableCell>
                                                        <TableCell
                                                            data-align="end"
                                                            className="align-top"
                                                        >
                                                            <div className="flex flex-col items-end gap-1">
                                                                <Input
                                                                    id={`sales-return-reship-qty-${seg}`}
                                                                    aria-label={`${meta.name} 本次补发数量`}
                                                                    size="sm"
                                                                    className="num w-24 text-right"
                                                                    inputMode="decimal"
                                                                    disabled={
                                                                        locked
                                                                    }
                                                                    aria-invalid={
                                                                        Boolean(
                                                                            qtyError,
                                                                        ) ||
                                                                        undefined
                                                                    }
                                                                    value={
                                                                        values
                                                                            .quantities[
                                                                            line
                                                                                .id
                                                                        ] ?? ""
                                                                    }
                                                                    onChange={(
                                                                        event,
                                                                    ) =>
                                                                        form.setFieldValue(
                                                                            "quantities",
                                                                            (
                                                                                prev,
                                                                            ) => ({
                                                                                ...prev,
                                                                                [line.id]:
                                                                                    event
                                                                                        .target
                                                                                        .value,
                                                                            }),
                                                                        )
                                                                    }
                                                                />
                                                                {qtyError ? (
                                                                    <span className="text-xs text-destructive">
                                                                        {
                                                                            qtyError
                                                                        }
                                                                    </span>
                                                                ) : null}
                                                            </div>
                                                        </TableCell>
                                                    </TableRow>
                                                )
                                            })}
                                        </TableBody>
                                    </Table>
                                </DetailInlineTable>
                            </div>

                            <Field>
                                <FieldLabel htmlFor="sales-return-reship-warehouse">
                                    仓发出库仓库（仓发补发选填，默认沿用原仓）
                                </FieldLabel>
                                <WarehouseSearchCombobox
                                    id="sales-return-reship-warehouse"
                                    value={values.warehouseId}
                                    onValueChange={(next) =>
                                        form.setFieldValue(
                                            "warehouseId",
                                            next ?? "",
                                        )
                                    }
                                    disabled={locked}
                                    placeholder="供应商直发/电子/服务可留空"
                                />
                            </Field>

                            <div className="grid grid-cols-1 gap-3 @sm:grid-cols-2">
                                <Field>
                                    <FieldLabel htmlFor="sales-return-reship-carrier">
                                        物流公司（物理补发选填）
                                    </FieldLabel>
                                    <Input
                                        id="sales-return-reship-carrier"
                                        value={values.carrier}
                                        disabled={locked}
                                        placeholder="如：顺丰、中通"
                                        onChange={(event) =>
                                            form.setFieldValue(
                                                "carrier",
                                                event.target.value,
                                            )
                                        }
                                    />
                                </Field>
                                <Field>
                                    <FieldLabel htmlFor="sales-return-reship-tracking-no">
                                        物流单号（物理补发选填）
                                    </FieldLabel>
                                    <Input
                                        id="sales-return-reship-tracking-no"
                                        className="num"
                                        value={values.trackingNo}
                                        disabled={locked}
                                        placeholder="输入新包裹运单号"
                                        onChange={(event) =>
                                            form.setFieldValue(
                                                "trackingNo",
                                                event.target.value,
                                            )
                                        }
                                    />
                                </Field>
                            </div>

                            <Field>
                                <FieldLabel htmlFor="sales-return-reship-evidence-input">
                                    重做 / 补发凭证
                                    {hasDigitalOrService
                                        ? "（电子/服务重做建议上传）"
                                        : "（选填）"}
                                </FieldLabel>
                                <FileUpload
                                    idPrefix="sales-return-reship-evidence"
                                    accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"
                                    density="compact"
                                    disabled={locked}
                                    label="上传重做交付截图、服务确认单或物流底单"
                                    description="支持图片或 PDF（单份 ≤ 5 MB）"
                                    selectedFiles={
                                        values.evidenceFile
                                            ? [values.evidenceFile]
                                            : []
                                    }
                                    maxFileSize={MAX_EVIDENCE_BYTES}
                                    onFilesSelected={(files) =>
                                        form.setFieldValue(
                                            "evidenceFile",
                                            files[0] ?? null,
                                        )
                                    }
                                    onFileRemove={() =>
                                        form.setFieldValue("evidenceFile", null)
                                    }
                                />
                            </Field>

                            <ReasonTextareaField
                                id="sales-return-reship-note"
                                mode="chars"
                                max={NOTE_MAX_CHARS}
                                label="补发 / 重做说明（选填）"
                                rows={2}
                                disabled={locked}
                                value={values.note}
                                error={noteError}
                                onChange={(next) =>
                                    form.setFieldValue("note", next)
                                }
                                placeholder="记录补发备注或重做交付说明"
                            />

                            {errorMessage ? (
                                <Alert
                                    variant={
                                        outcomeUnknown
                                            ? "warning"
                                            : "destructive"
                                    }
                                    role="alert"
                                >
                                    {outcomeUnknown ? (
                                        <TriangleAlertIcon aria-hidden="true" />
                                    ) : (
                                        <CircleAlertIcon aria-hidden="true" />
                                    )}
                                    <AlertTitle>
                                        {outcomeUnknown
                                            ? "补发结果待核对"
                                            : "补发未完成"}
                                    </AlertTitle>
                                    <AlertDescription>
                                        {errorMessage}
                                    </AlertDescription>
                                </Alert>
                            ) : null}
                        </DetailFormGrid>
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
                            disabled={
                                busy ||
                                (!outcomeUnknown &&
                                    (pendingLines.length === 0 ||
                                        lineErrors.size > 0 ||
                                        !hasPositiveEntry ||
                                        Boolean(noteError)))
                            }
                        >
                            {busy
                                ? "提交中…"
                                : outcomeUnknown
                                  ? "核对提交结果"
                                  : "确认补发 / 重做"}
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

function validateInspectDraft(
    draft: InspectDraft,
    remainingQuantity: string,
): { receivedError?: string; restockError?: string } {
    let receivedError: string | undefined
    let restockError: string | undefined

    try {
        parseDecimal(draft.receivedQuantity.trim(), { maxScale: 6 })
        if (
            compareDecimal(draft.receivedQuantity.trim(), "0", 6) < 0 ||
            compareDecimal(
                draft.receivedQuantity.trim(),
                remainingQuantity,
                6,
            ) > 0
        ) {
            receivedError = `须在 0～${formatQty(remainingQuantity)} 之间`
        }
    } catch {
        receivedError = "须为合法数字"
    }

    try {
        parseDecimal(draft.restockableQuantity.trim(), { maxScale: 6 })
        if (compareDecimal(draft.restockableQuantity.trim(), "0", 6) < 0) {
            restockError = "不能为负"
        } else if (
            draft.qualityResult === "unqualified" &&
            compareDecimal(draft.restockableQuantity.trim(), "0", 6) > 0
        ) {
            restockError = "不合格须填 0"
        } else if (
            !receivedError &&
            compareDecimal(
                draft.restockableQuantity.trim(),
                draft.receivedQuantity.trim(),
                6,
            ) > 0
        ) {
            restockError = "不能超过实退数"
        }
    } catch {
        restockError = "须为合法数字"
    }

    return { receivedError, restockError }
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
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const [warehouseTouched, setWarehouseTouched] = useState(false)
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<WarehouseInspectSalesReturnInput | null>(null)

    const inspectableLines = useMemo(
        () =>
            (target?.lines ?? []).filter((line) =>
                isPositiveQty(line.remainingReceiveQuantity),
            ),
        [target],
    )

    const defaults = useMemo(() => {
        const drafts: Record<string, InspectDraft> = {}
        for (const line of inspectableLines) {
            const qty = formatQty(line.remainingReceiveQuantity)
            drafts[line.id] = {
                receivedQuantity: qty,
                qualityResult: "qualified",
                restockableQuantity: qty,
            }
        }
        return {
            warehouseId:
                inspectableLines.find((line) => line.warehouseId)
                    ?.warehouseId ??
                target?.lines.find((line) => line.warehouseId)?.warehouseId ??
                "",
            drafts,
            note: "",
            expectMoreParcels: false,
        }
    }, [inspectableLines, target])

    const busy = mutation.isPending
    useActiveIframeEscapeDismiss(Boolean(target), busy, onClose)

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (!target || busy) return
            setErrorMessage(null)
            setWarehouseTouched(true)

            const slot = `sales-return-inspect:${target.id}:v${target.version}`

            if (attemptRef.current) {
                try {
                    const updated = await mutation.mutateAsync(
                        attemptRef.current,
                    )
                    ledgerRef.current.settle(slot, "succeeded")
                    attemptRef.current = null
                    setOutcomeUnknown(false)
                    onSucceeded?.(updated)
                    onClose()
                } catch (error) {
                    const unknown = isCommandOutcomeUnknown(error)
                    setOutcomeUnknown(unknown)
                    if (!unknown) {
                        ledgerRef.current.settle(slot, "failed")
                        attemptRef.current = null
                    }
                    setErrorMessage(
                        getErrorMessage(
                            error,
                            unknown
                                ? "提交结果暂无法确认，已锁定本次验收指令，请点击「核对提交结果」重试，避免重复入库。"
                                : "提交仓储退货验收失败，请稍后重试。",
                        ),
                    )
                }
                return
            }

            if (!value.warehouseId) {
                setErrorMessage("请选择退货入仓的目标仓库。")
                return
            }

            const noteError = validateOptionalNote(value.note)
            if (noteError) {
                setErrorMessage(noteError)
                return
            }

            const payloadLines: WarehouseInspectSalesReturnInput["lines"] = []
            for (const line of inspectableLines) {
                const draft = value.drafts[line.id]
                if (!draft) continue
                const issues = validateInspectDraft(
                    draft,
                    line.remainingReceiveQuantity,
                )
                if (issues.receivedError) {
                    setErrorMessage(`实退数量无效：${issues.receivedError}`)
                    return
                }
                if (issues.restockError) {
                    setErrorMessage(`可重新入库数无效：${issues.restockError}`)
                    return
                }
                payloadLines.push({
                    salesReturnLineId: line.id,
                    receivedQuantity: draft.receivedQuantity.trim(),
                    qualityResult: draft.qualityResult,
                    restockableQuantity: draft.restockableQuantity.trim(),
                })
            }

            const enteredTotal = sumFixed(
                payloadLines.map((line) => line.receivedQuantity),
                { maxScale: 6, outputScale: 6 },
            )
            const remainingTotal = sumFixed(
                inspectableLines.map((line) => line.remainingReceiveQuantity),
                { maxScale: 6, outputScale: 6 },
            )
            const shortReceiptOnSubmit =
                compareDecimal(enteredTotal, remainingTotal, 6) < 0
            const allPreviouslyInspected =
                inspectableLines.length > 0 &&
                inspectableLines.every((line) => line.receivedQuantity != null)
            const expectMoreOnSubmit =
                shortReceiptOnSubmit && value.expectMoreParcels
            if (
                allPreviouslyInspected &&
                compareDecimal(enteredTotal, "0", 6) === 0 &&
                expectMoreOnSubmit
            ) {
                setErrorMessage(
                    "勾选「还有后续包裹」时，本次分批验收至少须有一条明细实退数量大于 0；若后续包裹不再退回，请取消勾选以完结少收验收。",
                )
                return
            }

            try {
                const payloadBase: Omit<
                    WarehouseInspectSalesReturnInput,
                    "idempotencyKey"
                > = {
                    caseId: target.id,
                    expectedVersion: target.version,
                    warehouseId: value.warehouseId,
                    note: value.note || undefined,
                    expectMoreParcels: expectMoreOnSubmit,
                    lines: payloadLines,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `inspect-${target.id}`,
                    payloadBase,
                )
                const requestPayload: WarehouseInspectSalesReturnInput = {
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                }
                attemptRef.current = requestPayload
                const updated = await mutation.mutateAsync(requestPayload)
                ledgerRef.current.settle(slot, "succeeded")
                attemptRef.current = null
                setOutcomeUnknown(false)
                onSucceeded?.(updated)
                onClose()
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                setOutcomeUnknown(unknown)
                if (!unknown) {
                    ledgerRef.current.settle(slot, "failed")
                    attemptRef.current = null
                }
                setErrorMessage(
                    getErrorMessage(
                        error,
                        unknown
                            ? "提交结果暂无法确认，已锁定本次验收指令，请点击「核对提交结果」重试，避免重复入库。"
                            : "提交仓储退货验收失败，请稍后重试。",
                    ),
                )
            }
        },
    })

    useEffect(() => {
        attemptRef.current = null
        setOutcomeUnknown(false)
        setErrorMessage(null)
        setWarehouseTouched(false)
        if (!target) return
        form.reset(defaults)
    }, [defaults, form, target])

    const values = useStore(form.store, (state) => state.values)
    const noteError =
        values.note.length > 0 ? validateOptionalNote(values.note) : undefined
    const locked = busy || outcomeUnknown

    const lineIssues = useMemo(() => {
        const map = new Map<
            string,
            { receivedError?: string; restockError?: string }
        >()
        for (const line of inspectableLines) {
            const draft = values.drafts[line.id]
            if (!draft) continue
            const issue = validateInspectDraft(
                draft,
                line.remainingReceiveQuantity,
            )
            if (issue.receivedError || issue.restockError) {
                map.set(line.id, issue)
            }
        }
        return map
    }, [inspectableLines, values.drafts])

    const { isShortReceipt, isAllZeroSubsequentBatch } = useMemo(() => {
        if (inspectableLines.length === 0) {
            return { isShortReceipt: false, isAllZeroSubsequentBatch: false }
        }
        try {
            const enteredTotal = sumFixed(
                inspectableLines.map(
                    (line) =>
                        values.drafts[line.id]?.receivedQuantity.trim() || "0",
                ),
                { maxScale: 6, outputScale: 6 },
            )
            const remainingTotal = sumFixed(
                inspectableLines.map((line) => line.remainingReceiveQuantity),
                { maxScale: 6, outputScale: 6 },
            )
            const allPrev = inspectableLines.every(
                (line) => line.receivedQuantity != null,
            )
            return {
                isShortReceipt:
                    compareDecimal(enteredTotal, remainingTotal, 6) < 0,
                isAllZeroSubsequentBatch:
                    allPrev && compareDecimal(enteredTotal, "0", 6) === 0,
            }
        } catch {
            return { isShortReceipt: false, isAllZeroSubsequentBatch: false }
        }
    }, [inspectableLines, values.drafts])

    return (
        <Dialog
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open && !busy) onClose()
            }}
        >
            <DialogContent
                size="xl"
                scroll="body"
                closeButtonId="sales-return-inspect-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>
                        仓储退货验收 ·{" "}
                        <span className="num break-all">
                            {target?.returnNo}
                        </span>
                    </DialogTitle>
                    <DialogDescription>
                        核对退回公司仓实物数量与质检结论（支持分批到仓累收）；合格可入库数增加目标仓可用库存，不合格数计入次品待退库存。
                    </DialogDescription>
                </DialogHeader>

                <form
                    id="sales-return-inspect-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody>
                        <DetailFormGrid
                            layout="stack"
                            className="@container space-y-4"
                        >
                            <Field
                                data-invalid={
                                    warehouseTouched && !values.warehouseId
                                        ? "true"
                                        : undefined
                                }
                            >
                                <FieldLabel htmlFor="sales-return-inspect-warehouse">
                                    退入公司仓库
                                    <RequiredMark />
                                </FieldLabel>
                                <WarehouseSearchCombobox
                                    id="sales-return-inspect-warehouse"
                                    value={values.warehouseId}
                                    onValueChange={(next) => {
                                        setWarehouseTouched(true)
                                        form.setFieldValue(
                                            "warehouseId",
                                            next ?? "",
                                        )
                                    }}
                                    disabled={locked}
                                    placeholder="搜索并选择退货入库仓库"
                                />
                                {warehouseTouched && !values.warehouseId ? (
                                    <FieldError>
                                        请选择退货入仓的目标仓库。
                                    </FieldError>
                                ) : null}
                            </Field>

                            <div className="space-y-2">
                                <div className="flex flex-wrap items-baseline justify-between gap-2">
                                    <FieldLabel>
                                        逐行收货与质检结果
                                        <RequiredMark />
                                    </FieldLabel>
                                    <FieldDescription>
                                        合格入库计入可用库存，不合格计入待退次品库
                                    </FieldDescription>
                                </div>
                                <DetailInlineTable
                                    frame="inline"
                                    inputStyle="bordered"
                                >
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>商品明细</TableHead>
                                                <TableHead data-align="end">
                                                    申请 / 待收
                                                </TableHead>
                                                <TableHead
                                                    data-align="end"
                                                    className="w-28"
                                                >
                                                    本次实退
                                                </TableHead>
                                                <TableHead className="w-40">
                                                    质检结论
                                                </TableHead>
                                                <TableHead
                                                    data-align="end"
                                                    className="w-28"
                                                >
                                                    可重新入库
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {inspectableLines.map(
                                                (line, index) => {
                                                    const seg =
                                                        toAutomationIdSegment(
                                                            line.id,
                                                        )
                                                    const meta =
                                                        resolveReturnLineDisplay(
                                                            line,
                                                            lineLabels,
                                                            index,
                                                        )
                                                    const remainingFormatted =
                                                        formatQty(
                                                            line.remainingReceiveQuantity,
                                                        )
                                                    const draft = values.drafts[
                                                        line.id
                                                    ] ?? {
                                                        receivedQuantity:
                                                            remainingFormatted,
                                                        qualityResult:
                                                            "qualified" as const,
                                                        restockableQuantity:
                                                            remainingFormatted,
                                                    }
                                                    const issue =
                                                        lineIssues.get(line.id)
                                                    return (
                                                        <TableRow key={line.id}>
                                                            <TableCell className="whitespace-normal">
                                                                <div className="font-medium text-foreground">
                                                                    {meta.name}
                                                                </div>
                                                                {meta.spec ? (
                                                                    <div className="num mt-0.5 text-xs text-muted-foreground">
                                                                        {
                                                                            meta.spec
                                                                        }
                                                                    </div>
                                                                ) : null}
                                                            </TableCell>
                                                            <TableCell data-align="end">
                                                                <span className="num inline-flex items-baseline justify-end gap-1 text-muted-foreground">
                                                                    <QuantityValue
                                                                        value={
                                                                            line.requestedQuantity
                                                                        }
                                                                        unit={
                                                                            meta.unit
                                                                        }
                                                                        className="text-muted-foreground"
                                                                    />
                                                                    <span>
                                                                        /
                                                                    </span>
                                                                    <span className="font-medium text-foreground">
                                                                        {
                                                                            remainingFormatted
                                                                        }
                                                                    </span>
                                                                </span>
                                                            </TableCell>
                                                            <TableCell
                                                                data-align="end"
                                                                className="align-top"
                                                            >
                                                                <div className="flex flex-col items-end gap-1">
                                                                    <Input
                                                                        id={`sales-return-inspect-received-${seg}`}
                                                                        aria-label={`${meta.name} 实退数量`}
                                                                        size="sm"
                                                                        className="num w-24 text-right"
                                                                        inputMode="decimal"
                                                                        disabled={
                                                                            locked
                                                                        }
                                                                        aria-invalid={
                                                                            Boolean(
                                                                                issue?.receivedError,
                                                                            ) ||
                                                                            undefined
                                                                        }
                                                                        value={
                                                                            draft.receivedQuantity
                                                                        }
                                                                        onChange={(
                                                                            event,
                                                                        ) => {
                                                                            const received =
                                                                                event
                                                                                    .target
                                                                                    .value
                                                                            form.setFieldValue(
                                                                                "drafts",
                                                                                (
                                                                                    prev,
                                                                                ) => ({
                                                                                    ...prev,
                                                                                    [line.id]:
                                                                                        {
                                                                                            ...draft,
                                                                                            receivedQuantity:
                                                                                                received,
                                                                                            restockableQuantity:
                                                                                                draft.qualityResult ===
                                                                                                "qualified"
                                                                                                    ? received
                                                                                                    : "0",
                                                                                        },
                                                                                }),
                                                                            )
                                                                        }}
                                                                    />
                                                                    {issue?.receivedError ? (
                                                                        <span className="text-xs text-destructive">
                                                                            {
                                                                                issue.receivedError
                                                                            }
                                                                        </span>
                                                                    ) : null}
                                                                </div>
                                                            </TableCell>
                                                            <TableCell className="align-top">
                                                                <OptionCombobox
                                                                    id={`sales-return-inspect-quality-${seg}`}
                                                                    aria-label={`${meta.name} 质检结论`}
                                                                    size="sm"
                                                                    allowClear={
                                                                        false
                                                                    }
                                                                    disabled={
                                                                        locked
                                                                    }
                                                                    value={
                                                                        draft.qualityResult
                                                                    }
                                                                    options={[
                                                                        {
                                                                            value: "qualified",
                                                                            label: "合格（可入库）",
                                                                        },
                                                                        {
                                                                            value: "unqualified",
                                                                            label: "不合格（计入次品）",
                                                                        },
                                                                    ]}
                                                                    onValueChange={(
                                                                        value,
                                                                    ) => {
                                                                        const nextQuality =
                                                                            (value as SalesReturnQualityResult) ??
                                                                            "qualified"
                                                                        form.setFieldValue(
                                                                            "drafts",
                                                                            (
                                                                                prev,
                                                                            ) => ({
                                                                                ...prev,
                                                                                [line.id]:
                                                                                    {
                                                                                        ...draft,
                                                                                        qualityResult:
                                                                                            nextQuality,
                                                                                        restockableQuantity:
                                                                                            nextQuality ===
                                                                                            "unqualified"
                                                                                                ? "0"
                                                                                                : draft.receivedQuantity,
                                                                                    },
                                                                            }),
                                                                        )
                                                                    }}
                                                                />
                                                            </TableCell>
                                                            <TableCell
                                                                data-align="end"
                                                                className="align-top"
                                                            >
                                                                <div className="flex flex-col items-end gap-1">
                                                                    <Input
                                                                        id={`sales-return-inspect-restock-${seg}`}
                                                                        aria-label={`${meta.name} 可重新入库数量`}
                                                                        size="sm"
                                                                        className="num w-24 text-right"
                                                                        inputMode="decimal"
                                                                        disabled={
                                                                            locked ||
                                                                            draft.qualityResult ===
                                                                                "unqualified"
                                                                        }
                                                                        aria-invalid={
                                                                            Boolean(
                                                                                issue?.restockError,
                                                                            ) ||
                                                                            undefined
                                                                        }
                                                                        value={
                                                                            draft.restockableQuantity
                                                                        }
                                                                        onChange={(
                                                                            event,
                                                                        ) =>
                                                                            form.setFieldValue(
                                                                                "drafts",
                                                                                (
                                                                                    prev,
                                                                                ) => ({
                                                                                    ...prev,
                                                                                    [line.id]:
                                                                                        {
                                                                                            ...draft,
                                                                                            restockableQuantity:
                                                                                                event
                                                                                                    .target
                                                                                                    .value,
                                                                                        },
                                                                                }),
                                                                            )
                                                                        }
                                                                    />
                                                                    {issue?.restockError ? (
                                                                        <span className="text-xs text-destructive">
                                                                            {
                                                                                issue.restockError
                                                                            }
                                                                        </span>
                                                                    ) : null}
                                                                </div>
                                                            </TableCell>
                                                        </TableRow>
                                                    )
                                                },
                                            )}
                                        </TableBody>
                                    </Table>
                                </DetailInlineTable>
                            </div>

                            {isShortReceipt ? (
                                <label
                                    htmlFor="sales-return-inspect-expect-more-parcels"
                                    className="flex cursor-pointer items-start gap-2.5 rounded-md border border-border/70 bg-surface-sunken/60 px-3 py-2.5 text-body-compact"
                                >
                                    <NativeCheckbox
                                        id="sales-return-inspect-expect-more-parcels"
                                        checked={values.expectMoreParcels}
                                        disabled={locked}
                                        onCheckedChange={(checked) =>
                                            form.setFieldValue(
                                                "expectMoreParcels",
                                                checked,
                                            )
                                        }
                                        className="mt-0.5"
                                    />
                                    <span className="space-y-0.5">
                                        <span className="block font-medium text-foreground">
                                            还有后续包裹，暂不完结入仓验收
                                        </span>
                                        <span className="block text-xs text-muted-foreground">
                                            {isAllZeroSubsequentBatch
                                                ? "本次各行实退均为 0：取消勾选将按已有累计实收数量完结少收验收，不再等待后续包裹。"
                                                : "不勾选时将按累计实收数量完结入仓验收，并进入少收红字确认流程。"}
                                        </span>
                                    </span>
                                </label>
                            ) : null}

                            <ReasonTextareaField
                                id="sales-return-inspect-note"
                                mode="chars"
                                max={NOTE_MAX_CHARS}
                                label="仓储验收备注（选填）"
                                rows={2}
                                disabled={locked}
                                value={values.note}
                                error={noteError}
                                onChange={(next) =>
                                    form.setFieldValue("note", next)
                                }
                                placeholder="记录外包装或质检情况"
                            />

                            {errorMessage ? (
                                <Alert
                                    variant={
                                        outcomeUnknown
                                            ? "warning"
                                            : "destructive"
                                    }
                                    role="alert"
                                >
                                    {outcomeUnknown ? (
                                        <TriangleAlertIcon aria-hidden="true" />
                                    ) : (
                                        <CircleAlertIcon aria-hidden="true" />
                                    )}
                                    <AlertTitle>
                                        {outcomeUnknown
                                            ? "验收结果待核对"
                                            : "提交失败"}
                                    </AlertTitle>
                                    <AlertDescription>
                                        {errorMessage}
                                    </AlertDescription>
                                </Alert>
                            ) : null}
                        </DetailFormGrid>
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
                            disabled={
                                busy ||
                                (!outcomeUnknown &&
                                    (inspectableLines.length === 0 ||
                                        lineIssues.size > 0 ||
                                        Boolean(noteError)))
                            }
                        >
                            {busy
                                ? "提交中…"
                                : outcomeUnknown
                                  ? "核对提交结果"
                                  : "确认退货验收并入库"}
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
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const noteError = note.length > 0 ? validateOptionalNote(note) : undefined

    const summary = target
        ? [
              <span key="return-no">
                  售后单号：
                  <span className="num break-all font-medium text-foreground">
                      {target.returnNo}
                  </span>
              </span>,
              <span key="type-mode">
                  类型与处置：{target.caseTypeLabel} ·{" "}
                  {target.resolutionModeLabel}
              </span>,
              <span key="route">退货路径：{target.returnRouteLabel}</span>,
          ]
        : []

    const effects =
        target?.resolutionMode === "return_refund"
            ? [
                  "请核对历史售后单的销售调整与已过账退款记录，确认本单退货已足额结算且关联采购退货单均已完结。",
                  "结案后状态变为「已完成」，不可再执行验收、补发或作废。",
              ]
            : ["补发或重做须完成客户重新验收。", "结案后状态变为「已完成」。"]

    return (
        <FormalActionConfirmDialog
            id="sales-return-complete"
            layout="compact"
            actionVariant="default"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    if (target) {
                        ledgerRef.current.settle(
                            `sales-return-complete:${target.id}:v${target.version}`,
                            "failed",
                        )
                    }
                    setNote("")
                    onClose()
                }
            }}
            title="确认结案售后处理单？"
            description="请核对售后单号及前置结算条件，确认后再执行结案。"
            actionLabel="确认结案"
            confirmLabel="确认结案"
            fromStatus={{
                label: target?.statusLabel ?? "处理中",
                tone: target?.statusTone ?? "info",
            }}
            toStatus={{ label: "已完成", tone: "success" }}
            summary={summary}
            effects={effects}
            confirmDisabled={Boolean(noteError)}
            formContent={
                <ReasonTextareaField
                    id="sales-return-complete-note"
                    mode="chars"
                    max={NOTE_MAX_CHARS}
                    label="结案说明（选填）"
                    rows={2}
                    value={note}
                    error={noteError}
                    onChange={setNote}
                    placeholder="可补充售后处理结论"
                />
            }
            onConfirm={async () => {
                if (!target || noteError) return
                const slot = `sales-return-complete:${target.id}:v${target.version}`
                const payloadBase: Omit<
                    CompleteSalesReturnCaseInput,
                    "idempotencyKey"
                > = {
                    caseId: target.id,
                    expectedVersion: target.version,
                    note: note || undefined,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `complete-${target.id}`,
                    payloadBase,
                )
                try {
                    const updated = await mutation.mutateAsync({
                        ...identity.payload,
                        idempotencyKey: identity.idempotencyKey,
                    })
                    ledgerRef.current.settle(slot, "succeeded")
                    onSucceeded?.(updated)
                    setNote("")
                    onClose()
                } catch (error) {
                    ledgerRef.current.settle(
                        slot,
                        isCommandOutcomeUnknown(error) ? "unknown" : "failed",
                    )
                    throw error
                }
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
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const reasonError =
        reason.length > 0 ? validateVoidReason(reason) : undefined
    const isInvalid = !reason.trim() || Boolean(reasonError)

    const summary = target
        ? [
              <span key="return-no">
                  售后单号：
                  <span className="num break-all font-medium text-foreground">
                      {target.returnNo}
                  </span>
              </span>,
              <span key="type-mode">
                  类型与处置：{target.caseTypeLabel} ·{" "}
                  {target.resolutionModeLabel}
              </span>,
              <span key="route">退货路径：{target.returnRouteLabel}</span>,
          ]
        : []

    return (
        <FormalActionConfirmDialog
            id="sales-return-void"
            layout="compact"
            actionVariant="destructive"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    if (target) {
                        ledgerRef.current.settle(
                            `sales-return-void:${target.id}:v${target.version}`,
                            "failed",
                        )
                    }
                    setReason("")
                    onClose()
                }
            }}
            title="作废售后处理单？"
            description="仅未发生仓储验收、补发或关联有效采购退货的处理单可以作废；作废原因将永久记录于处理单与审计日志。"
            actionLabel="作废"
            confirmLabel="确认作废"
            fromStatus={{
                label: target?.statusLabel ?? "处理中",
                tone: target?.statusTone ?? "info",
            }}
            toStatus={{ label: "已作废", tone: "void" }}
            summary={summary}
            confirmDisabled={isInvalid}
            formContent={
                <ReasonTextareaField
                    id="sales-return-void-reason"
                    mode="chars"
                    max={NOTE_MAX_CHARS}
                    label="作废原因"
                    required
                    rows={2}
                    value={reason}
                    error={reasonError}
                    onChange={setReason}
                    placeholder="说明取消原因"
                />
            }
            onConfirm={async () => {
                if (!target || isInvalid) return
                const slot = `sales-return-void:${target.id}:v${target.version}`
                const payloadBase: Omit<
                    VoidSalesReturnCaseInput,
                    "idempotencyKey"
                > = {
                    caseId: target.id,
                    expectedVersion: target.version,
                    reason,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `void-${target.id}`,
                    payloadBase,
                )
                try {
                    const updated = await mutation.mutateAsync({
                        ...identity.payload,
                        idempotencyKey: identity.idempotencyKey,
                    })
                    ledgerRef.current.settle(slot, "succeeded")
                    onSucceeded?.(updated)
                    setReason("")
                    onClose()
                } catch (error) {
                    ledgerRef.current.settle(
                        slot,
                        isCommandOutcomeUnknown(error) ? "unknown" : "failed",
                    )
                    throw error
                }
            }}
        />
    )
}

export function SalesReturnDraftEditDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useUpdateSalesReturnCaseDraftMutation()
    const [returnRoute, setReturnRoute] =
        useState<SalesReturnRoute>("company_warehouse")
    const [reason, setReason] = useState("")
    const [creditAmount, setCreditAmount] = useState("")
    const [amountAdjustmentReason, setAmountAdjustmentReason] = useState("")
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<UpdateSalesReturnCaseDraftInput | null>(null)

    useEffect(() => {
        if (!target) {
            attemptRef.current = null
            setOutcomeUnknown(false)
            setErrorMessage(null)
            return
        }
        setReturnRoute(target.returnRoute)
        setReason(target.reason)
        setCreditAmount(target.creditAmount ?? target.expectedReturnGross ?? "")
        setAmountAdjustmentReason(target.amountAdjustmentReason ?? "")
        setOutcomeUnknown(false)
        setErrorMessage(null)
        attemptRef.current = null
    }, [target])

    const isReturnRefund = target?.resolutionMode === "return_refund"
    const referenceCredit = target?.expectedReturnGross ?? ""
    const creditError = useMemo(() => {
        if (!isReturnRefund) return undefined
        const trimmed = creditAmount.trim()
        if (!trimmed) return "请填写拟红字冲减含税金额"
        try {
            parseDecimal(trimmed, { maxScale: 2 })
        } catch {
            return "金额格式不正确，最多保留 2 位小数"
        }
        if (compareDecimal(trimmed, "0", 2) < 0) {
            return "拟冲减金额不能小于 0"
        }
        return undefined
    }, [creditAmount, isReturnRefund])

    const isCreditAdjusted = useMemo(() => {
        if (
            !isReturnRefund ||
            !referenceCredit ||
            creditError ||
            !creditAmount.trim()
        ) {
            return false
        }
        return compareDecimal(creditAmount.trim(), referenceCredit, 2) !== 0
    }, [creditAmount, creditError, isReturnRefund, referenceCredit])

    const amountReasonError = useMemo(() => {
        if (!isReturnRefund) return undefined
        const trimmed = amountAdjustmentReason.trim()
        if (isCreditAdjusted && !trimmed) {
            return "微调金额与参考合计不一致，请填写调整说明"
        }
        if (trimmed.length > 500) {
            return "金额调整说明不能超过 500 字"
        }
        return undefined
    }, [amountAdjustmentReason, isCreditAdjusted, isReturnRefund])

    const reasonError =
        reason.length > 0 ? validateVoidReason(reason) : undefined
    const busy = mutation.isPending
    const invalid =
        !reason.trim() ||
        Boolean(reasonError) ||
        Boolean(creditError) ||
        Boolean(amountReasonError)

    const handleSubmit = async (event: React.FormEvent) => {
        event.preventDefault()
        if (!target || busy) return
        setErrorMessage(null)
        const slot = `sales-return-edit:${target.id}:v${target.version}`

        if (attemptRef.current) {
            try {
                const updated = await mutation.mutateAsync(attemptRef.current)
                ledgerRef.current.settle(slot, "succeeded")
                attemptRef.current = null
                setOutcomeUnknown(false)
                onSucceeded?.(updated)
                onClose()
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                setOutcomeUnknown(unknown)
                if (!unknown) {
                    ledgerRef.current.settle(slot, "failed")
                    attemptRef.current = null
                }
                setErrorMessage(
                    getErrorMessage(
                        error,
                        unknown
                            ? "保存结果暂无法确认，请点击「核对保存结果」重试。"
                            : "保存草稿失败，请稍后重试。",
                    ),
                )
            }
            return
        }

        if (invalid) return
        const payloadBase: Omit<
            UpdateSalesReturnCaseDraftInput,
            "idempotencyKey"
        > = {
            caseId: target.id,
            expectedVersion: target.version,
            returnRoute,
            reason: reason.trim(),
            creditAmount: isReturnRefund ? creditAmount.trim() : undefined,
            amountAdjustmentReason: isReturnRefund
                ? amountAdjustmentReason.trim()
                : undefined,
        }
        const identity = ledgerRef.current.acquire(
            slot,
            `draft-edit-${target.id}`,
            payloadBase,
        )
        const requestPayload: UpdateSalesReturnCaseDraftInput = {
            ...identity.payload,
            idempotencyKey: identity.idempotencyKey,
        }
        attemptRef.current = requestPayload
        try {
            const updated = await mutation.mutateAsync(requestPayload)
            ledgerRef.current.settle(slot, "succeeded")
            attemptRef.current = null
            setOutcomeUnknown(false)
            onSucceeded?.(updated)
            onClose()
        } catch (error) {
            const unknown = isCommandOutcomeUnknown(error)
            setOutcomeUnknown(unknown)
            if (!unknown) {
                ledgerRef.current.settle(slot, "failed")
                attemptRef.current = null
            }
            setErrorMessage(
                getErrorMessage(
                    error,
                    unknown
                        ? "保存结果暂无法确认，请点击「核对保存结果」重试。"
                        : "保存草稿失败，请稍后重试。",
                ),
            )
        }
    }

    return (
        <Dialog
            open={Boolean(target)}
            onOpenChange={(next) => {
                if (!next && !busy) onClose()
            }}
        >
            <DialogContent
                size="md"
                scroll="body"
                closeButtonId="sales-return-draft-edit-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>编辑售后草稿</DialogTitle>
                    <DialogDescription>
                        {target ? (
                            <>
                                处理单{" "}
                                <span className="num font-medium text-foreground">
                                    {target.returnNo}
                                </span>{" "}
                                · 修改后保存草稿，再提交审批。
                            </>
                        ) : null}
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="sales-return-draft-edit-form"
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        <DetailFormGrid layout="stack">
                            <Field>
                                <FieldLabel htmlFor="sales-return-draft-edit-route">
                                    退货路径
                                    <RequiredMark />
                                </FieldLabel>
                                <OptionCombobox
                                    id="sales-return-draft-edit-route"
                                    allowClear={false}
                                    disabled={busy || outcomeUnknown}
                                    value={returnRoute}
                                    options={(
                                        [
                                            "company_warehouse",
                                            "direct_to_supplier",
                                            "no_physical_return",
                                        ] as const
                                    ).map((value) => ({
                                        value,
                                        label: SALES_RETURN_ROUTE_LABEL[value],
                                    }))}
                                    onValueChange={(next) => {
                                        if (next) {
                                            setReturnRoute(
                                                next as SalesReturnRoute,
                                            )
                                        }
                                    }}
                                />
                            </Field>

                            {isReturnRefund ? (
                                <>
                                    <Field
                                        data-invalid={
                                            creditError ? "true" : undefined
                                        }
                                    >
                                        <FieldLabel htmlFor="sales-return-draft-edit-credit-amount">
                                            拟红字冲减含税金额
                                            <RequiredMark />
                                        </FieldLabel>
                                        <Input
                                            id="sales-return-draft-edit-credit-amount"
                                            className="num text-right"
                                            inputMode="decimal"
                                            disabled={busy || outcomeUnknown}
                                            value={creditAmount}
                                            aria-invalid={
                                                Boolean(creditError) ||
                                                undefined
                                            }
                                            onChange={(event) =>
                                                setCreditAmount(
                                                    event.target.value,
                                                )
                                            }
                                        />
                                        {creditError ? (
                                            <FieldError>
                                                {creditError}
                                            </FieldError>
                                        ) : referenceCredit ? (
                                            <FieldDescription className="num">
                                                原单价参考合计：
                                                {formatCurrencyFixed(
                                                    referenceCredit,
                                                    {
                                                        maxScale: 2,
                                                        minimumFractionDigits: 2,
                                                        maximumFractionDigits: 2,
                                                    },
                                                )}
                                            </FieldDescription>
                                        ) : null}
                                    </Field>
                                    <ReasonTextareaField
                                        id="sales-return-draft-edit-amount-reason"
                                        mode="chars"
                                        max={500}
                                        label={
                                            isCreditAdjusted
                                                ? "金额调整说明"
                                                : "金额调整说明（微调金额时必填）"
                                        }
                                        required={isCreditAdjusted}
                                        rows={2}
                                        disabled={busy || outcomeUnknown}
                                        value={amountAdjustmentReason}
                                        error={amountReasonError}
                                        onChange={setAmountAdjustmentReason}
                                        placeholder="如微调冲减金额，请说明依据"
                                    />
                                </>
                            ) : null}

                            <ReasonTextareaField
                                id="sales-return-draft-edit-reason"
                                mode="chars"
                                max={NOTE_MAX_CHARS}
                                label="异常 / 退货原因"
                                required
                                rows={3}
                                disabled={busy || outcomeUnknown}
                                value={reason}
                                error={reasonError}
                                onChange={setReason}
                                placeholder="说明异常或退货原因"
                            />
                        </DetailFormGrid>

                        {errorMessage ? (
                            <Alert
                                variant={
                                    outcomeUnknown ? "warning" : "destructive"
                                }
                                role="alert"
                            >
                                {outcomeUnknown ? (
                                    <TriangleAlertIcon aria-hidden="true" />
                                ) : (
                                    <CircleAlertIcon aria-hidden="true" />
                                )}
                                <AlertTitle>
                                    {outcomeUnknown
                                        ? "保存结果待核对"
                                        : "保存失败"}
                                </AlertTitle>
                                <AlertDescription>
                                    {errorMessage}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="sales-return-draft-edit-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="sales-return-draft-edit-submit"
                            type="submit"
                            size="sm"
                            loading={busy}
                            disabled={busy || (!outcomeUnknown && invalid)}
                        >
                            {busy
                                ? "保存中…"
                                : outcomeUnknown
                                  ? "核对保存结果"
                                  : "保存草稿"}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

export function SalesReturnSubmitDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useSubmitSalesReturnCaseMutation()
    const [resubmissionReason, setResubmissionReason] = useState("")
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const isRejected = target?.status === "rejected"
    const noteError =
        resubmissionReason.length > 0
            ? validateOptionalNote(resubmissionReason)
            : undefined

    const summary = target
        ? [
              <span key="return-no">
                  售后单号：
                  <span className="num break-all font-medium text-foreground">
                      {target.returnNo}
                  </span>
              </span>,
              <span key="type-mode">
                  类型与处置：{target.caseTypeLabel} ·{" "}
                  {target.resolutionModeLabel}
              </span>,
              <span key="route">退货路径：{target.returnRouteLabel}</span>,
              target.creditAmount ? (
                  <span key="credit" className="num">
                      拟红字冲减：
                      {formatCurrencyFixed(target.creditAmount, {
                          maxScale: 2,
                          minimumFractionDigits: 2,
                          maximumFractionDigits: 2,
                      })}
                  </span>
              ) : null,
          ]
        : []

    return (
        <FormalActionConfirmDialog
            id="sales-return-submit"
            layout="compact"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    if (target) {
                        ledgerRef.current.settle(
                            `sales-return-submit:${target.id}:v${target.version}`,
                            "failed",
                        )
                    }
                    setResubmissionReason("")
                    onClose()
                }
            }}
            title={isRejected ? "重新提交审批？" : "提交售后处理单审批？"}
            description="提交后将按审批流程配置流转审批；审批通过后才可开展仓储验收、补发或下游退货办理。"
            actionLabel={isRejected ? "重新提交审批" : "提交审批"}
            confirmLabel={isRejected ? "确认重新提交" : "确认提交审批"}
            fromStatus={{
                label: target?.statusLabel ?? "草稿",
                tone: target?.statusTone ?? "neutral",
            }}
            toStatus={{ label: "审批中", tone: "info" }}
            summary={summary.filter(Boolean)}
            confirmDisabled={Boolean(noteError)}
            formContent={
                isRejected ? (
                    <ReasonTextareaField
                        id="sales-return-submit-resubmission-reason"
                        mode="chars"
                        max={NOTE_MAX_CHARS}
                        label="重新提交说明（选填）"
                        rows={2}
                        value={resubmissionReason}
                        error={noteError}
                        onChange={setResubmissionReason}
                        placeholder="可说明本次修改补充内容"
                    />
                ) : undefined
            }
            onConfirm={async () => {
                if (!target || noteError) return
                const slot = `sales-return-submit:${target.id}:v${target.version}`
                const payloadBase: Omit<
                    SubmitSalesReturnCaseInput,
                    "idempotencyKey"
                > = {
                    caseId: target.id,
                    expectedVersion: target.version,
                    resubmissionReason:
                        isRejected && resubmissionReason.trim()
                            ? resubmissionReason.trim()
                            : undefined,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `submit-${target.id}`,
                    payloadBase,
                )
                try {
                    const updated = await mutation.mutateAsync({
                        ...identity.payload,
                        idempotencyKey: identity.idempotencyKey,
                    })
                    ledgerRef.current.settle(slot, "succeeded")
                    onSucceeded?.(updated)
                    setResubmissionReason("")
                    onClose()
                } catch (error) {
                    ledgerRef.current.settle(
                        slot,
                        isCommandOutcomeUnknown(error) ? "unknown" : "failed",
                    )
                    throw error
                }
            }}
        />
    )
}

export function SalesReturnCancelApprovalDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: SalesReturnCaseRow | null
    onClose: () => void
    onSucceeded?: (row: SalesReturnCaseRow) => void
}) {
    const mutation = useCancelSalesReturnCaseApprovalMutation()
    const [reason, setReason] = useState("")
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const reasonError =
        reason.length > 0 ? validateVoidReason(reason) : undefined
    const isInvalid = !reason.trim() || Boolean(reasonError)

    const summary = target
        ? [
              <span key="return-no">
                  售后单号：
                  <span className="num break-all font-medium text-foreground">
                      {target.returnNo}
                  </span>
              </span>,
              <span key="type-mode">
                  类型与处置：{target.caseTypeLabel} ·{" "}
                  {target.resolutionModeLabel}
              </span>,
          ]
        : []

    return (
        <FormalActionConfirmDialog
            id="sales-return-cancel-approval"
            layout="compact"
            actionVariant="destructive"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    if (target) {
                        ledgerRef.current.settle(
                            `sales-return-cancel-approval:${target.id}:v${target.version}`,
                            "failed",
                        )
                    }
                    setReason("")
                    onClose()
                }
            }}
            title="撤回审批？"
            description="撤回后处理单将退回草稿状态，可修改后再重新提交审批。"
            actionLabel="撤回审批"
            confirmLabel="确认撤回"
            fromStatus={{
                label: target?.statusLabel ?? "审批中",
                tone: target?.statusTone ?? "info",
            }}
            toStatus={{ label: "草稿", tone: "neutral" }}
            summary={summary}
            confirmDisabled={isInvalid}
            formContent={
                <ReasonTextareaField
                    id="sales-return-cancel-approval-reason"
                    mode="chars"
                    max={NOTE_MAX_CHARS}
                    label="撤回原因"
                    required
                    rows={2}
                    value={reason}
                    error={reasonError}
                    onChange={setReason}
                    placeholder="说明撤回审批的原因"
                />
            }
            onConfirm={async () => {
                if (!target || isInvalid) return
                const slot = `sales-return-cancel-approval:${target.id}:v${target.version}`
                const payloadBase: Omit<
                    CancelSalesReturnCaseApprovalInput,
                    "idempotencyKey"
                > = {
                    caseId: target.id,
                    expectedVersion: target.version,
                    reason,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `cancel-approval-${target.id}`,
                    payloadBase,
                )
                try {
                    const updated = await mutation.mutateAsync({
                        ...identity.payload,
                        idempotencyKey: identity.idempotencyKey,
                    })
                    ledgerRef.current.settle(slot, "succeeded")
                    onSucceeded?.(updated)
                    setReason("")
                    onClose()
                } catch (error) {
                    ledgerRef.current.settle(
                        slot,
                        isCommandOutcomeUnknown(error) ? "unknown" : "failed",
                    )
                    throw error
                }
            }}
        />
    )
}
