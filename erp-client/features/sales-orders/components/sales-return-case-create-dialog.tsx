"use client"

import { useEffect, useState } from "react"

import { OptionCombobox, ReasonTextareaField } from "@/components/business"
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
import { FileUpload } from "@/components/ui/file-upload"
import { Input } from "@/components/ui/input"
import { LoadingButton } from "@/components/ui/loading-button"
import { RequiredMark } from "@/components/ui/required-mark"
import { uploadEvidenceFileAsset } from "@/features/file-assets/api"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import {
    SALES_RETURN_CASE_TYPE_LABEL,
    SALES_RETURN_RESOLUTION_MODE_LABEL,
    SALES_RETURN_ROUTE_LABEL,
    type SalesReturnCaseRow,
    type SalesReturnCaseType,
    type SalesReturnResolutionMode,
    type SalesReturnRoute,
} from "@/features/sales-orders/api/sales-return-cases"
import { useCreateSalesReturnCaseMutation } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { mapFactTypeToBackend } from "@/features/sales-orders/lib/acceptance-mappers"
import {
    formatQty,
    qtyWithUnit,
    visibleFulfillmentLabel,
} from "@/features/sales-orders/lib/acceptance-model"
import type { AcceptanceEligibleFact } from "@/features/sales-orders/lib/acceptance-types"
import { getErrorMessage } from "@/lib/api/errors"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"

const CASE_TYPES: readonly SalesReturnCaseType[] = [
    "shortage",
    "reject",
    "return",
    "service_failed",
]

const RESOLUTION_MODES: readonly SalesReturnResolutionMode[] = [
    "reship",
    "return_refund",
]

const RETURN_ROUTES: readonly SalesReturnRoute[] = [
    "no_physical_return",
    "company_warehouse",
    "direct_to_supplier",
]

const MAX_EVIDENCE_BYTES = 5 * 1024 * 1024

export function SalesReturnCaseCreateDialog({
    open,
    onOpenChange,
    order,
    initialFact,
    onCreated,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    order: SalesOrderDetailView
    initialFact?: AcceptanceEligibleFact | null
    onCreated?: (row: SalesReturnCaseRow) => void
}) {
    const createMutation = useCreateSalesReturnCaseMutation()
    const [caseType, setCaseType] = useState<SalesReturnCaseType>("shortage")
    const [resolutionMode, setResolutionMode] =
        useState<SalesReturnResolutionMode>("reship")
    const [returnRoute, setReturnRoute] =
        useState<SalesReturnRoute>("no_physical_return")
    const [selectedLineId, setSelectedLineId] = useState("")
    const [quantity, setQuantity] = useState("")
    const [reason, setReason] = useState("")
    const [evidenceFiles, setEvidenceFiles] = useState<File[]>([])
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [uploading, setUploading] = useState(false)

    useEffect(() => {
        if (!open) return
        setErrorMessage(null)
        setReason("")
        setEvidenceFiles([])
        if (initialFact) {
            const isService = initialFact.fulfillmentFactType === "SERVICE"
            setCaseType(isService ? "service_failed" : "shortage")
            setResolutionMode("reship")
            setReturnRoute("no_physical_return")
            setSelectedLineId(initialFact.salesOrderLineId)
            setQuantity(formatQty(initialFact.eligibleQuantity))
        } else {
            setCaseType("shortage")
            setResolutionMode("reship")
            setReturnRoute("no_physical_return")
            const first = order.lineItems[0]
            setSelectedLineId(first?.id ?? "")
            setQuantity(first ? formatQty(first.quantity) : "")
        }
    }, [initialFact, open, order.lineItems])

    const handleCaseTypeChange = (next: SalesReturnCaseType) => {
        setCaseType(next)
        if (next === "return") {
            setResolutionMode("return_refund")
            if (returnRoute === "no_physical_return") {
                setReturnRoute("company_warehouse")
            }
        } else if (next === "shortage" || next === "service_failed") {
            setResolutionMode("reship")
            setReturnRoute("no_physical_return")
        }
    }

    const activeOrderLine = order.lineItems.find(
        (line) => line.id === selectedLineId,
    )
    const maxCap = initialFact
        ? initialFact.eligibleQuantity
        : activeOrderLine?.quantity
    const unitLabel = initialFact?.unitName ?? activeOrderLine?.unitName

    const busy = uploading || createMutation.isPending

    const handleSubmit = async (event: React.FormEvent) => {
        event.preventDefault()
        if (busy) return
        setErrorMessage(null)

        if (!selectedLineId) {
            setErrorMessage("请选择受影响的销售明细。")
            return
        }
        try {
            parseDecimal(quantity, { maxScale: 6 })
        } catch {
            setErrorMessage("请填写合法的异常/退货数量（最多 6 位小数）。")
            return
        }
        if (compareDecimal(quantity, "0", 6) <= 0) {
            setErrorMessage("异常/退货数量必须大于 0。")
            return
        }
        if (maxCap && compareDecimal(quantity, maxCap, 6) > 0) {
            setErrorMessage(
                `申请数量不能超过当前可处理上限 ${qtyWithUnit(maxCap, unitLabel)}。`,
            )
            return
        }
        if (!reason.trim()) {
            setErrorMessage("请填写异常或退货原因。")
            return
        }

        try {
            let evidenceAttachmentIds: string[] = []
            if (evidenceFiles.length > 0) {
                setUploading(true)
                const uploaded = await Promise.all(
                    evidenceFiles.map((file) => uploadEvidenceFileAsset(file)),
                )
                evidenceAttachmentIds = uploaded.map((item) => item.id)
            }
            const created = await createMutation.mutateAsync({
                salesOrderId: order.id,
                caseType,
                resolutionMode,
                returnRoute,
                reason,
                discoveredAtSecs: Math.floor(Date.now() / 1000),
                evidenceAttachmentIds,
                lines: [
                    {
                        salesOrderLineId: selectedLineId,
                        sourceFulfillmentFactType: initialFact
                            ? mapFactTypeToBackend(
                                  initialFact.fulfillmentFactType,
                              )
                            : undefined,
                        sourceFulfillmentLineId: initialFact?.fulfillmentLineId,
                        sourceDeliveryId: initialFact?.deliveryId,
                        requestedQuantity: quantity.trim(),
                    },
                ],
            })
            onCreated?.(created)
            onOpenChange(false)
        } catch (error) {
            setErrorMessage(
                getErrorMessage(error, "登记履约异常/售后失败，请稍后重试。"),
            )
        } finally {
            setUploading(false)
        }
    }

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (!busy) onOpenChange(next)
            }}
        >
            <DialogContent
                size="lg"
                scroll="body"
                closeButtonId="sales-return-create-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>登记履约异常 / 售后处理单</DialogTitle>
                    <DialogDescription>
                        短少、拒收、退货或服务不通过走独立售后处理单，不影响正常签收验收；若选「补发
                        / 重做」，补发完成后会再次触发客户正向验收。
                    </DialogDescription>
                </DialogHeader>

                <form
                    id="sales-return-create-form"
                    className="flex min-h-0 flex-1 flex-col"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        {initialFact ? (
                            <div className="rounded-lg border border-border/80 bg-surface-sunken/60 px-3.5 py-2.5 text-xs">
                                <p className="font-medium text-foreground">
                                    关联交付批次：{initialFact.itemSnapshot}
                                </p>
                                <p className="mt-0.5 text-muted-foreground">
                                    {visibleFulfillmentLabel(initialFact)} ·
                                    当前待验{" "}
                                    <span className="num font-medium text-foreground">
                                        {qtyWithUnit(
                                            initialFact.eligibleQuantity,
                                            initialFact.unitName,
                                        )}
                                    </span>
                                </p>
                            </div>
                        ) : (
                            <Field>
                                <FieldLabel htmlFor="sales-return-create-line">
                                    受影响的销售明细
                                    <RequiredMark />
                                </FieldLabel>
                                <OptionCombobox
                                    id="sales-return-create-line"
                                    allowClear={false}
                                    value={selectedLineId || null}
                                    options={order.lineItems.map((line) => ({
                                        value: line.id,
                                        label: `${line.name}（销售 ${qtyWithUnit(line.quantity, line.unitName)}）`,
                                    }))}
                                    onValueChange={(value) => {
                                        const nextId = value ?? ""
                                        setSelectedLineId(nextId)
                                        const found = order.lineItems.find(
                                            (item) => item.id === nextId,
                                        )
                                        if (found) {
                                            setQuantity(
                                                formatQty(found.quantity),
                                            )
                                        }
                                    }}
                                />
                            </Field>
                        )}

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <Field>
                                <FieldLabel htmlFor="sales-return-create-case-type">
                                    异常类型
                                    <RequiredMark />
                                </FieldLabel>
                                <OptionCombobox
                                    id="sales-return-create-case-type"
                                    allowClear={false}
                                    value={caseType}
                                    options={CASE_TYPES.map((value) => ({
                                        value,
                                        label: SALES_RETURN_CASE_TYPE_LABEL[
                                            value
                                        ],
                                    }))}
                                    onValueChange={(value) => {
                                        if (value) {
                                            handleCaseTypeChange(
                                                value as SalesReturnCaseType,
                                            )
                                        }
                                    }}
                                />
                            </Field>

                            <Field>
                                <FieldLabel htmlFor="sales-return-create-resolution-mode">
                                    处理方案
                                    <RequiredMark />
                                </FieldLabel>
                                <OptionCombobox
                                    id="sales-return-create-resolution-mode"
                                    allowClear={false}
                                    value={resolutionMode}
                                    options={RESOLUTION_MODES.map((value) => ({
                                        value,
                                        label: SALES_RETURN_RESOLUTION_MODE_LABEL[
                                            value
                                        ],
                                    }))}
                                    onValueChange={(value) => {
                                        if (value) {
                                            setResolutionMode(
                                                value as SalesReturnResolutionMode,
                                            )
                                        }
                                    }}
                                />
                                <FieldDescription>
                                    {resolutionMode === "reship"
                                        ? "由采购或仓库直接补发/重做，不改销售单也不改应付。"
                                        : "需实物退回或减量退款时选择；后续按需走仓储退回入库或销售改单。"}
                                </FieldDescription>
                            </Field>
                        </div>

                        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                            <Field>
                                <FieldLabel htmlFor="sales-return-create-route">
                                    实物退回路线
                                    <RequiredMark />
                                </FieldLabel>
                                <OptionCombobox
                                    id="sales-return-create-route"
                                    allowClear={false}
                                    value={returnRoute}
                                    options={RETURN_ROUTES.map((value) => ({
                                        value,
                                        label: SALES_RETURN_ROUTE_LABEL[value],
                                    }))}
                                    onValueChange={(value) => {
                                        if (value) {
                                            setReturnRoute(
                                                value as SalesReturnRoute,
                                            )
                                        }
                                    }}
                                />
                            </Field>

                            <Field>
                                <FieldLabel htmlFor="sales-return-create-quantity">
                                    异常 / 申请数量
                                    <RequiredMark />
                                </FieldLabel>
                                <Input
                                    id="sales-return-create-quantity"
                                    className="num text-right"
                                    inputMode="decimal"
                                    value={quantity}
                                    disabled={busy}
                                    onChange={(event) =>
                                        setQuantity(event.target.value)
                                    }
                                />
                                {maxCap ? (
                                    <FieldDescription>
                                        最多可填{" "}
                                        <span className="num font-medium text-foreground">
                                            {qtyWithUnit(maxCap, unitLabel)}
                                        </span>
                                    </FieldDescription>
                                ) : null}
                            </Field>
                        </div>

                        <ReasonTextareaField
                            id="sales-return-create-reason"
                            mode="utf8-bytes"
                            max={512}
                            label="异常 / 退货原因"
                            required
                            rows={3}
                            disabled={busy}
                            value={reason}
                            onChange={setReason}
                            placeholder="说明客户反馈的短少数量、破损或拒收详情"
                        />

                        <Field>
                            <FieldLabel htmlFor="sales-return-create-evidence-input">
                                异常凭证（选填）
                            </FieldLabel>
                            <FileUpload
                                idPrefix="sales-return-create-evidence"
                                accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"
                                multiple
                                density="compact"
                                disabled={busy}
                                label="上传物流截图、破损照片或沟通记录"
                                description="选填，支持图片或 PDF（单份 ≤ 5 MB）"
                                selectedFiles={evidenceFiles}
                                maxFileSize={MAX_EVIDENCE_BYTES}
                                onFilesSelected={(files) =>
                                    setEvidenceFiles((prev) =>
                                        [...prev, ...files].slice(0, 5),
                                    )
                                }
                                onFileRemove={(file) =>
                                    setEvidenceFiles((prev) =>
                                        prev.filter((item) => item !== file),
                                    )
                                }
                            />
                        </Field>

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
                            id="sales-return-create-cancel"
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busy}
                            onClick={() => onOpenChange(false)}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="sales-return-create-submit"
                            type="submit"
                            size="sm"
                            loading={busy}
                            disabled={busy}
                        >
                            {busy ? "提交中…" : "提交处理单"}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}
