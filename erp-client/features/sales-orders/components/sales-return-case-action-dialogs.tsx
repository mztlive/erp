"use client"

import { useEffect, useMemo, useState } from "react"
import { useStore } from "@tanstack/react-form"
import { z } from "zod"

import {
    DetailFormGrid,
    DetailInlineTable,
    FormalActionConfirmDialog,
    OptionCombobox,
    ReasonTextareaField,
} from "@/components/business"
import { useAppForm } from "@/components/form"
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
import { uploadEvidenceFileAsset } from "@/features/file-assets/api"
import type {
    SalesReturnCaseRow,
    SalesReturnLineRow,
    SalesReturnQualityResult,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    useCompleteSalesReturnCaseMutation,
    useReshipSalesReturnCaseMutation,
    useVoidSalesReturnCaseMutation,
    useWarehouseInspectSalesReturnCaseMutation,
} from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatQty,
    qtyWithUnit,
} from "@/features/sales-orders/lib/acceptance-model"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import { utf8ByteLength } from "@/lib/validation/reason-length"

const MAX_EVIDENCE_BYTES = 5 * 1024 * 1024
const NOTE_MAX_CHARS = 170
const NOTE_MAX_BYTES = 512

const optionalNoteSchema = z
    .string()
    .refine(
        (value) =>
            Array.from(value).length <= NOTE_MAX_CHARS &&
            utf8ByteLength(value) <= NOTE_MAX_BYTES,
        `说明内容不能超过 ${NOTE_MAX_CHARS} 字。`,
    )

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

    const pendingLines = useMemo(
        () =>
            (target?.lines ?? []).filter(
                (line) =>
                    compareDecimal(line.remainingReshipQuantity, "0", 6) > 0,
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

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (!target || busy) return
            setErrorMessage(null)

            const noteCheck = optionalNoteSchema.safeParse(value.note)
            if (!noteCheck.success) {
                setErrorMessage(
                    noteCheck.error.issues[0]?.message ?? "说明内容过长。",
                )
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
                const updated = await mutation.mutateAsync({
                    caseId: target.id,
                    expectedVersion: target.version,
                    warehouseId: value.warehouseId || undefined,
                    carrier: value.carrier || undefined,
                    trackingNo: value.trackingNo || undefined,
                    note: value.note || undefined,
                    evidenceAttachmentId,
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
            } finally {
                setUploading(false)
            }
        },
    })

    useEffect(() => {
        if (!target) return
        setErrorMessage(null)
        form.reset(defaults)
    }, [defaults, form, target])

    const values = useStore(form.store, (state) => state.values)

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
                        <span className="num">{target?.returnNo}</span>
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
                        <DetailFormGrid layout="stack" className="space-y-4">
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
                                                        <TableCell
                                                            data-align="end"
                                                            className="num text-muted-foreground"
                                                        >
                                                            {qtyWithUnit(
                                                                line.requestedQuantity,
                                                                meta.unit,
                                                            )}{" "}
                                                            /{" "}
                                                            {formatQty(
                                                                line.reshippedQuantity,
                                                            )}
                                                        </TableCell>
                                                        <TableCell
                                                            data-align="end"
                                                            className="num font-medium text-warning-soft-foreground"
                                                        >
                                                            {qtyWithUnit(
                                                                line.remainingReshipQuantity,
                                                                meta.unit,
                                                            )}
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
                                                                        busy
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
                                                                    <span className="text-tiny text-destructive">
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
                                        value={values.carrier}
                                        disabled={busy}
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
                                        disabled={busy}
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
                                    disabled={busy}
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
                                disabled={busy}
                                value={values.note}
                                onChange={(next) =>
                                    form.setFieldValue("note", next)
                                }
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
                                pendingLines.length === 0 ||
                                lineErrors.size > 0 ||
                                !hasPositiveEntry
                            }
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

function validateInspectDraft(
    draft: InspectDraft,
    requestedQuantity: string,
): { receivedError?: string; restockError?: string } {
    let receivedError: string | undefined
    let restockError: string | undefined

    try {
        parseDecimal(draft.receivedQuantity.trim(), { maxScale: 6 })
        if (
            compareDecimal(draft.receivedQuantity.trim(), "0", 6) < 0 ||
            compareDecimal(
                draft.receivedQuantity.trim(),
                requestedQuantity,
                6,
            ) > 0
        ) {
            receivedError = `须在 0～${formatQty(requestedQuantity)} 之间`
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
    const [warehouseTouched, setWarehouseTouched] = useState(false)

    const uninspectedLines = useMemo(
        () =>
            (target?.lines ?? []).filter(
                (line) => line.receivedQuantity == null,
            ),
        [target],
    )

    const defaults = useMemo(() => {
        const drafts: Record<string, InspectDraft> = {}
        for (const line of uninspectedLines) {
            drafts[line.id] = {
                receivedQuantity: formatQty(line.requestedQuantity),
                qualityResult: "qualified",
                restockableQuantity: formatQty(line.requestedQuantity),
            }
        }
        return {
            warehouseId: "",
            drafts,
            note: "",
        }
    }, [uninspectedLines])

    const busy = mutation.isPending

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (!target || busy) return
            setErrorMessage(null)
            setWarehouseTouched(true)

            if (!value.warehouseId) {
                setErrorMessage("请选择退货入仓的目标仓库。")
                return
            }

            const noteCheck = optionalNoteSchema.safeParse(value.note)
            if (!noteCheck.success) {
                setErrorMessage(
                    noteCheck.error.issues[0]?.message ?? "备注内容过长。",
                )
                return
            }

            const payloadLines: Array<{
                salesReturnLineId: string
                receivedQuantity: string
                qualityResult: SalesReturnQualityResult
                restockableQuantity: string
            }> = []
            for (const line of uninspectedLines) {
                const draft = value.drafts[line.id]
                if (!draft) continue
                const issues = validateInspectDraft(
                    draft,
                    line.requestedQuantity,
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

            try {
                const updated = await mutation.mutateAsync({
                    caseId: target.id,
                    expectedVersion: target.version,
                    warehouseId: value.warehouseId,
                    note: value.note || undefined,
                    lines: payloadLines,
                })
                onSucceeded?.(updated)
                onClose()
            } catch (error) {
                setErrorMessage(
                    getErrorMessage(
                        error,
                        "提交仓储退货验收失败，请稍后重试。",
                    ),
                )
            }
        },
    })

    useEffect(() => {
        if (!target) return
        setErrorMessage(null)
        setWarehouseTouched(false)
        form.reset(defaults)
    }, [defaults, form, target])

    const values = useStore(form.store, (state) => state.values)

    const lineIssues = useMemo(() => {
        const map = new Map<
            string,
            { receivedError?: string; restockError?: string }
        >()
        for (const line of uninspectedLines) {
            const draft = values.drafts[line.id]
            if (!draft) continue
            const issue = validateInspectDraft(draft, line.requestedQuantity)
            if (issue.receivedError || issue.restockError) {
                map.set(line.id, issue)
            }
        }
        return map
    }, [uninspectedLines, values.drafts])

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
                        <span className="num">{target?.returnNo}</span>
                    </DialogTitle>
                    <DialogDescription>
                        核对退回公司仓实物数量与质检结论；质检合格且可重新入库数量大于
                        0 时，系统自动增加该仓库可用库存并登记销售退回入库流水。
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
                        <DetailFormGrid layout="stack" className="space-y-4">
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
                                    disabled={busy}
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
                                        合格入库将自动增加目标仓可用库存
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
                                                    申请退回
                                                </TableHead>
                                                <TableHead
                                                    data-align="end"
                                                    className="w-28"
                                                >
                                                    实退数量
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
                                            {uninspectedLines.map(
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
                                                    const draft = values.drafts[
                                                        line.id
                                                    ] ?? {
                                                        receivedQuantity:
                                                            formatQty(
                                                                line.requestedQuantity,
                                                            ),
                                                        qualityResult:
                                                            "qualified" as const,
                                                        restockableQuantity:
                                                            formatQty(
                                                                line.requestedQuantity,
                                                            ),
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
                                                            <TableCell
                                                                data-align="end"
                                                                className="num text-muted-foreground"
                                                            >
                                                                {qtyWithUnit(
                                                                    line.requestedQuantity,
                                                                    meta.unit,
                                                                )}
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
                                                                            busy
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
                                                                        <span className="text-tiny text-destructive">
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
                                                                        busy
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
                                                                            label: "不合格（不可入库）",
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
                                                                            busy ||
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
                                                                        <span className="text-tiny text-destructive">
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

                            <ReasonTextareaField
                                id="sales-return-inspect-note"
                                mode="chars"
                                max={NOTE_MAX_CHARS}
                                label="仓储验收备注（选填）"
                                rows={2}
                                disabled={busy}
                                value={values.note}
                                onChange={(next) =>
                                    form.setFieldValue("note", next)
                                }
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
                                uninspectedLines.length === 0 ||
                                lineIssues.size > 0
                            }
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
                    mode="chars"
                    max={NOTE_MAX_CHARS}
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
            description="仅未发生仓储验收、补发或关联有效采购退货的处理单可以作废。"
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
                    mode="chars"
                    max={NOTE_MAX_CHARS}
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
