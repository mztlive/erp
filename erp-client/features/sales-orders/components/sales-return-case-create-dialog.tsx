"use client"

import { useEffect, useMemo, useState } from "react"
import { useStore } from "@tanstack/react-form"
import { useQuery } from "@tanstack/react-query"
import { useAppForm } from "@/components/form"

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
import { fetchCustomerAcceptanceWorkspace } from "@/features/sales-orders/api/acceptance"
import { salesOrderKeys } from "@/features/sales-orders/hooks/queries"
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
    isPositiveQty,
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

function availableQuantity(
    fact: AcceptanceEligibleFact,
    type: SalesReturnCaseType,
) {
    const physical =
        fact.fulfillmentFactType === "WAREHOUSE_SHIP" ||
        fact.fulfillmentFactType === "SUPPLIER_DIRECT"
    if (type === "return")
        return physical
            ? (fact.returnableQuantity ?? fact.netAcceptedAllocatedQuantity)
            : "0"
    if (type === "service_failed")
        return fact.fulfillmentFactType === "SERVICE"
            ? fact.eligibleQuantity
            : "0"
    if (type === "shortage")
        return fact.fulfillmentFactType !== "SERVICE"
            ? fact.eligibleQuantity
            : "0"
    return physical ? fact.eligibleQuantity : "0"
}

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
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [uploading, setUploading] = useState(false)
    const batchQuery = useQuery({
        queryKey: salesOrderKeys.acceptance(order.id, {}),
        queryFn: () =>
            fetchCustomerAcceptanceWorkspace({ salesOrderId: order.id }),
        enabled: open && !initialFact,
    })
    const facts = initialFact
        ? [initialFact]
        : (batchQuery.data?.salesLines.flatMap(
              (line) => line.fulfillmentFacts,
          ) ?? [])
    const defaults = useMemo(
        () => ({
            caseType: (initialFact?.fulfillmentFactType === "SERVICE"
                ? "service_failed"
                : "shortage") as SalesReturnCaseType,
            resolutionMode: "reship" as SalesReturnResolutionMode,
            returnRoute: "no_physical_return" as SalesReturnRoute,
            sourceFactId: initialFact?.fulfillmentLineId ?? "",
            quantity: initialFact
                ? formatQty(initialFact.eligibleQuantity)
                : "",
            reason: "",
            evidenceFiles: [] as File[],
        }),
        [initialFact],
    )
    const busy = uploading || createMutation.isPending
    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (busy) return
            setErrorMessage(null)
            const {
                caseType,
                resolutionMode,
                returnRoute,
                reason,
                quantity,
                evidenceFiles,
            } = value
            const fact = facts.find(
                (batch) => batch.fulfillmentLineId === value.sourceFactId,
            )
            if (!fact || !isPositiveQty(availableQuantity(fact, caseType))) {
                setErrorMessage("请选择还有可处理数量的原交付批次。")
                return
            }
            const maxCap = availableQuantity(fact, caseType)
            const unitLabel =
                fact.unitName ??
                order.lineItems.find(
                    (line) => line.id === fact.salesOrderLineId,
                )?.unitName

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
                        evidenceFiles.map((file) =>
                            uploadEvidenceFileAsset(file),
                        ),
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
                            salesOrderLineId: fact.salesOrderLineId,
                            sourceFulfillmentFactType: mapFactTypeToBackend(
                                fact.fulfillmentFactType,
                            ),
                            sourceFulfillmentLineId: fact.fulfillmentLineId,
                            sourceDeliveryId: fact.deliveryId,
                            requestedQuantity: quantity.trim(),
                        },
                    ],
                })
                onCreated?.(created)
                onOpenChange(false)
            } catch (error) {
                setErrorMessage(
                    getErrorMessage(
                        error,
                        "登记履约异常/售后失败，请稍后重试。",
                    ),
                )
            } finally {
                setUploading(false)
            }
        },
    })
    useEffect(() => {
        if (!open) return
        setErrorMessage(null)
        form.reset(defaults)
    }, [defaults, form, open])

    const {
        caseType,
        resolutionMode,
        returnRoute,
        sourceFactId,
        quantity,
        reason,
        evidenceFiles,
    } = useStore(form.store, (state) => state.values)
    const selectable = facts.filter((fact) =>
        isPositiveQty(availableQuantity(fact, caseType)),
    )
    const selectedFact = selectable.find(
        (fact) => fact.fulfillmentLineId === sourceFactId,
    )
    const maxCap = selectedFact && availableQuantity(selectedFact, caseType)
    const unitLabel =
        selectedFact?.unitName ??
        order.lineItems.find(
            (line) => line.id === selectedFact?.salesOrderLineId,
        )?.unitName

    const setBatch = (
        batch: AcceptanceEligibleFact | undefined,
        type: SalesReturnCaseType,
    ) => {
        form.setFieldValue("sourceFactId", batch?.fulfillmentLineId ?? "")
        form.setFieldValue(
            "quantity",
            batch ? formatQty(availableQuantity(batch, type)) : "",
        )
        if (
            returnRoute === "direct_to_supplier" &&
            batch?.fulfillmentFactType !== "SUPPLIER_DIRECT"
        ) {
            form.setFieldValue("returnRoute", "no_physical_return")
        }
    }
    const handleCaseTypeChange = (next: SalesReturnCaseType) => {
        form.setFieldValue("caseType", next)
        setBatch(
            selectedFact && isPositiveQty(availableQuantity(selectedFact, next))
                ? selectedFact
                : undefined,
            next,
        )
        if (next === "return") {
            form.setFieldValue("resolutionMode", "return_refund")
            form.setFieldValue("returnRoute", "company_warehouse")
        } else if (next === "shortage" || next === "service_failed") {
            form.setFieldValue("resolutionMode", "reship")
            form.setFieldValue("returnRoute", "no_physical_return")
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
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody className="space-y-4">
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
                                    options={CASE_TYPES.filter(
                                        (value) =>
                                            !initialFact ||
                                            isPositiveQty(
                                                availableQuantity(
                                                    initialFact,
                                                    value,
                                                ),
                                            ),
                                    ).map((value) => ({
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
                                    options={RESOLUTION_MODES.filter(
                                        (value) =>
                                            caseType !== "return" ||
                                            value === "return_refund",
                                    ).map((value) => ({
                                        value,
                                        label: SALES_RETURN_RESOLUTION_MODE_LABEL[
                                            value
                                        ],
                                    }))}
                                    onValueChange={(value) => {
                                        if (value) {
                                            form.setFieldValue(
                                                "resolutionMode",
                                                value as SalesReturnResolutionMode,
                                            )
                                            if (
                                                value === "reship" &&
                                                returnRoute ===
                                                    "direct_to_supplier"
                                            ) {
                                                form.setFieldValue(
                                                    "returnRoute",
                                                    "no_physical_return",
                                                )
                                            }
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

                        <Field>
                            <FieldLabel htmlFor="sales-return-create-batch">
                                原交付批次
                                <RequiredMark />
                            </FieldLabel>
                            {initialFact ? (
                                <p
                                    id="sales-return-create-batch"
                                    className="text-body-compact"
                                >
                                    {initialFact.itemSnapshot} ·{" "}
                                    {visibleFulfillmentLabel(initialFact)}
                                </p>
                            ) : (
                                <OptionCombobox
                                    id="sales-return-create-batch"
                                    allowClear={false}
                                    value={sourceFactId || null}
                                    options={selectable.map((fact) => ({
                                        value: fact.fulfillmentLineId,
                                        label: `${fact.itemSnapshot} · ${visibleFulfillmentLabel(fact)}`,
                                    }))}
                                    onValueChange={(value) =>
                                        setBatch(
                                            selectable.find(
                                                (fact) =>
                                                    fact.fulfillmentLineId ===
                                                    value,
                                            ),
                                            caseType,
                                        )
                                    }
                                />
                            )}
                            {batchQuery.isError && !initialFact ? (
                                <FieldDescription>
                                    交付批次读取失败，请关闭后重新打开。
                                </FieldDescription>
                            ) : !selectedFact &&
                              selectable.length === 0 &&
                              (initialFact || batchQuery.isSuccess) ? (
                                <FieldDescription>
                                    {caseType === "return"
                                        ? "没有已验收的交付批次。"
                                        : "没有可登记该异常的待验批次。已验收后实际退回请选择退货。"}
                                </FieldDescription>
                            ) : null}
                        </Field>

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
                                    options={RETURN_ROUTES.filter(
                                        (value) =>
                                            caseType !== "return" ||
                                            value !== "no_physical_return",
                                    )
                                        .filter(
                                            (value) =>
                                                value !==
                                                    "direct_to_supplier" ||
                                                (resolutionMode ===
                                                    "return_refund" &&
                                                    selectedFact?.fulfillmentFactType ===
                                                        "SUPPLIER_DIRECT"),
                                        )
                                        .map((value) => ({
                                            value,
                                            label: SALES_RETURN_ROUTE_LABEL[
                                                value
                                            ],
                                        }))}
                                    onValueChange={(value) => {
                                        if (value) {
                                            form.setFieldValue(
                                                "returnRoute",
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
                                        form.setFieldValue(
                                            "quantity",
                                            event.target.value,
                                        )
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
                            onChange={(value) =>
                                form.setFieldValue("reason", value)
                            }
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
                                    form.setFieldValue(
                                        "evidenceFiles",
                                        (prev) =>
                                            [...prev, ...files].slice(0, 5),
                                    )
                                }
                                onFileRemove={(file) =>
                                    form.setFieldValue(
                                        "evidenceFiles",
                                        (prev) =>
                                            prev.filter(
                                                (item) => item !== file,
                                            ),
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
                            disabled={busy || !selectedFact}
                        >
                            {busy ? "提交中…" : "提交处理单"}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}
