"use client"

import { useEffect, useMemo, useState } from "react"
import { useStore } from "@tanstack/react-form"
import { useQuery } from "@tanstack/react-query"
import { z } from "zod"

import {
    DetailFormGrid,
    OptionCombobox,
    ReasonTextareaField,
} from "@/components/business"
import { ReadOnlyField, useAppForm } from "@/components/form"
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
import { uploadEvidenceFileAsset } from "@/features/file-assets/api"
import { fetchCustomerAcceptanceWorkspace } from "@/features/sales-orders/api/acceptance"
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
import { salesOrderKeys } from "@/features/sales-orders/hooks/queries"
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
import { utf8ByteLength } from "@/lib/validation/reason-length"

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
const REASON_MAX_CHARS = 170
const REASON_MAX_BYTES = 512

const reasonSchema = z
    .string()
    .refine((value) => value.trim().length > 0, "请填写异常或退货原因。")
    .refine(
        (value) =>
            Array.from(value).length <= REASON_MAX_CHARS &&
            utf8ByteLength(value) <= REASON_MAX_BYTES,
        `原因说明不能超过 ${REASON_MAX_CHARS} 字。`,
    )

function isPhysicalFact(fact: AcceptanceEligibleFact | undefined): boolean {
    if (!fact) return true
    return (
        fact.fulfillmentFactType === "WAREHOUSE_SHIP" ||
        fact.fulfillmentFactType === "SUPPLIER_DIRECT"
    )
}

function availableQuantity(
    fact: AcceptanceEligibleFact,
    type: SalesReturnCaseType,
): string {
    const physical = isPhysicalFact(fact)
    if (type === "return") {
        return physical
            ? (fact.returnableQuantity ?? fact.netAcceptedAllocatedQuantity)
            : "0"
    }
    if (type === "service_failed") {
        return fact.fulfillmentFactType === "SERVICE"
            ? fact.eligibleQuantity
            : "0"
    }
    if (type === "shortage") {
        return fact.fulfillmentFactType !== "SERVICE"
            ? fact.eligibleQuantity
            : "0"
    }
    return physical ? fact.eligibleQuantity : "0"
}

function allowedResolutionModesFor(
    caseType: SalesReturnCaseType,
): SalesReturnResolutionMode[] {
    if (caseType === "return") return ["return_refund"]
    return [...RESOLUTION_MODES]
}

function allowedReturnRoutesFor(
    caseType: SalesReturnCaseType,
    resolutionMode: SalesReturnResolutionMode,
    fact: AcceptanceEligibleFact | undefined,
): SalesReturnRoute[] {
    const physical = isPhysicalFact(fact)
    return RETURN_ROUTES.filter((route) => {
        if (route === "no_physical_return") {
            return caseType !== "return"
        }
        if (route === "company_warehouse") {
            return (
                physical &&
                caseType !== "shortage" &&
                caseType !== "service_failed"
            )
        }
        if (route === "direct_to_supplier") {
            return (
                caseType !== "shortage" &&
                caseType !== "service_failed" &&
                resolutionMode === "return_refund" &&
                fact?.fulfillmentFactType === "SUPPLIER_DIRECT"
            )
        }
        return false
    })
}

function defaultResolutionModeFor(
    caseType: SalesReturnCaseType,
): SalesReturnResolutionMode {
    return caseType === "return" ? "return_refund" : "reship"
}

function defaultReturnRouteFor(
    caseType: SalesReturnCaseType,
    resolutionMode: SalesReturnResolutionMode,
    fact: AcceptanceEligibleFact | undefined,
): SalesReturnRoute {
    const allowed = allowedReturnRoutesFor(caseType, resolutionMode, fact)
    if (caseType === "return" && allowed.includes("company_warehouse")) {
        return "company_warehouse"
    }
    if (
        caseType === "reject" &&
        resolutionMode === "return_refund" &&
        fact?.fulfillmentFactType === "SUPPLIER_DIRECT" &&
        allowed.includes("direct_to_supplier")
    ) {
        return "direct_to_supplier"
    }
    if (
        caseType === "reject" &&
        resolutionMode === "return_refund" &&
        allowed.includes("company_warehouse")
    ) {
        return "company_warehouse"
    }
    return allowed[0] ?? "no_physical_return"
}

function pickInitialCaseType(
    fact: AcceptanceEligibleFact | null | undefined,
): SalesReturnCaseType {
    if (!fact) return "shortage"
    if (
        fact.fulfillmentFactType === "SERVICE" &&
        isPositiveQty(availableQuantity(fact, "service_failed"))
    ) {
        return "service_failed"
    }
    if (isPositiveQty(availableQuantity(fact, "shortage"))) {
        return "shortage"
    }
    if (isPositiveQty(availableQuantity(fact, "return"))) {
        return "return"
    }
    if (isPositiveQty(availableQuantity(fact, "reject"))) {
        return "reject"
    }
    return fact.fulfillmentFactType === "SERVICE" ? "service_failed" : "return"
}

function validateQuantityText(
    raw: string,
    maxCap: string | undefined,
    unitLabel: string | undefined,
): string | undefined {
    const trimmed = raw.trim()
    if (!trimmed) return "请填写异常/退货数量。"
    try {
        parseDecimal(trimmed, { maxScale: 6 })
    } catch {
        return "请填写合法的异常/退货数量（最多 6 位小数）。"
    }
    if (compareDecimal(trimmed, "0", 6) <= 0) {
        return "异常/退货数量必须大于 0。"
    }
    if (maxCap && compareDecimal(trimmed, maxCap, 6) > 0) {
        return `申请数量不能超过当前可处理上限 ${qtyWithUnit(maxCap, unitLabel)}。`
    }
    return undefined
}

function validateReasonText(raw: string): string | undefined {
    const parsed = reasonSchema.safeParse(raw)
    if (!parsed.success) {
        return parsed.error.issues[0]?.message ?? "请填写异常或退货原因。"
    }
    return undefined
}

export function SalesReturnCaseCreateDialog({
    open,
    onOpenChange,
    order,
    initialFact,
    acceptanceId,
    onCreated,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    order: SalesOrderDetailView
    initialFact?: AcceptanceEligibleFact | null
    acceptanceId?: string
    onCreated?: (row: SalesReturnCaseRow) => void
}) {
    const createMutation = useCreateSalesReturnCaseMutation()
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [uploading, setUploading] = useState(false)
    const [autoPickedForOpen, setAutoPickedForOpen] = useState(false)

    const batchQuery = useQuery({
        queryKey: salesOrderKeys.acceptance(order.id, {}),
        queryFn: () =>
            fetchCustomerAcceptanceWorkspace({ salesOrderId: order.id }),
        enabled: open && !initialFact,
    })

    const facts = useMemo(
        () =>
            initialFact
                ? [initialFact]
                : (batchQuery.data?.salesLines.flatMap(
                      (line) => line.fulfillmentFacts,
                  ) ?? []),
        [batchQuery.data, initialFact],
    )

    const defaults = useMemo(() => {
        const initialCaseType = pickInitialCaseType(initialFact)
        const initialMode = defaultResolutionModeFor(initialCaseType)
        const initialRoute = defaultReturnRouteFor(
            initialCaseType,
            initialMode,
            initialFact ?? undefined,
        )
        const initialQty = initialFact
            ? formatQty(availableQuantity(initialFact, initialCaseType))
            : ""
        return {
            caseType: initialCaseType,
            resolutionMode: initialMode,
            returnRoute: initialRoute,
            sourceFactId: initialFact?.fulfillmentLineId ?? "",
            quantity: initialQty,
            reason: "",
            evidenceFiles: [] as File[],
        }
    }, [initialFact])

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
            const allowedRoutes = allowedReturnRoutesFor(
                caseType,
                resolutionMode,
                fact,
            )
            const effectiveRoute = allowedRoutes.includes(returnRoute)
                ? returnRoute
                : defaultReturnRouteFor(caseType, resolutionMode, fact)
            const maxCap = availableQuantity(fact, caseType)
            const unitLabel =
                fact.unitName ??
                order.lineItems.find(
                    (line) => line.id === fact.salesOrderLineId,
                )?.unitName

            const qtyError = validateQuantityText(quantity, maxCap, unitLabel)
            if (qtyError) {
                setErrorMessage(qtyError)
                return
            }
            const reasonError = validateReasonText(reason)
            if (reasonError) {
                setErrorMessage(reasonError)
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
                    acceptanceId: acceptanceId || undefined,
                    caseType,
                    resolutionMode,
                    returnRoute: effectiveRoute,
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
        if (!open) {
            setAutoPickedForOpen(false)
            return
        }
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

    // 打开弹窗且未指定初始批次时，数据到达后自动选择首个存在可处理批次的类型与批次（例如已全验收订单默认切到退货）。
    useEffect(() => {
        if (!open || initialFact || autoPickedForOpen || !batchQuery.isSuccess)
            return
        setAutoPickedForOpen(true)
        const hasForCurrent = facts.some((fact) =>
            isPositiveQty(availableQuantity(fact, caseType)),
        )
        const nextType = hasForCurrent
            ? caseType
            : (CASE_TYPES.find((candidate) =>
                  facts.some((fact) =>
                      isPositiveQty(availableQuantity(fact, candidate)),
                  ),
              ) ?? caseType)
        const firstFact = facts.find((fact) =>
            isPositiveQty(availableQuantity(fact, nextType)),
        )
        if (!firstFact) return
        const nextMode = allowedResolutionModesFor(nextType).includes(
            resolutionMode,
        )
            ? nextType === "return"
                ? "return_refund"
                : resolutionMode
            : defaultResolutionModeFor(nextType)
        const nextRoute = defaultReturnRouteFor(nextType, nextMode, firstFact)
        if (nextType !== caseType) form.setFieldValue("caseType", nextType)
        if (nextMode !== resolutionMode) {
            form.setFieldValue("resolutionMode", nextMode)
        }
        form.setFieldValue("returnRoute", nextRoute)
        form.setFieldValue("sourceFactId", firstFact.fulfillmentLineId)
        form.setFieldValue(
            "quantity",
            formatQty(availableQuantity(firstFact, nextType)),
        )
    }, [
        autoPickedForOpen,
        batchQuery.isSuccess,
        caseType,
        facts,
        form,
        initialFact,
        open,
        resolutionMode,
    ])

    const selectable = useMemo(
        () =>
            facts.filter((fact) =>
                isPositiveQty(availableQuantity(fact, caseType)),
            ),
        [caseType, facts],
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

    const allowedCaseTypes = useMemo(
        () =>
            CASE_TYPES.filter(
                (value) =>
                    !initialFact ||
                    isPositiveQty(availableQuantity(initialFact, value)),
            ),
        [initialFact],
    )
    const allowedModes = useMemo(
        () => allowedResolutionModesFor(caseType),
        [caseType],
    )
    const allowedRoutes = useMemo(
        () => allowedReturnRoutesFor(caseType, resolutionMode, selectedFact),
        [caseType, resolutionMode, selectedFact],
    )

    const reconcileRoute = (
        nextType: SalesReturnCaseType,
        nextMode: SalesReturnResolutionMode,
        nextFact: AcceptanceEligibleFact | undefined,
        currentRoute: SalesReturnRoute,
    ) => {
        const nextAllowed = allowedReturnRoutesFor(nextType, nextMode, nextFact)
        if (!nextAllowed.includes(currentRoute)) {
            form.setFieldValue(
                "returnRoute",
                defaultReturnRouteFor(nextType, nextMode, nextFact),
            )
        }
    }

    const setBatch = (
        batch: AcceptanceEligibleFact | undefined,
        type: SalesReturnCaseType,
        mode: SalesReturnResolutionMode,
        currentRoute: SalesReturnRoute,
    ) => {
        form.setFieldValue("sourceFactId", batch?.fulfillmentLineId ?? "")
        form.setFieldValue(
            "quantity",
            batch ? formatQty(availableQuantity(batch, type)) : "",
        )
        reconcileRoute(type, mode, batch, currentRoute)
    }

    const handleCaseTypeChange = (next: SalesReturnCaseType) => {
        const nextMode = defaultResolutionModeFor(next)
        const nextBatch =
            selectedFact && isPositiveQty(availableQuantity(selectedFact, next))
                ? selectedFact
                : facts.find((fact) =>
                      isPositiveQty(availableQuantity(fact, next)),
                  )
        const nextRoute = defaultReturnRouteFor(next, nextMode, nextBatch)
        form.setFieldValue("caseType", next)
        form.setFieldValue("resolutionMode", nextMode)
        form.setFieldValue("returnRoute", nextRoute)
        form.setFieldValue("sourceFactId", nextBatch?.fulfillmentLineId ?? "")
        form.setFieldValue(
            "quantity",
            nextBatch ? formatQty(availableQuantity(nextBatch, next)) : "",
        )
    }

    const handleResolutionModeChange = (next: SalesReturnResolutionMode) => {
        form.setFieldValue("resolutionMode", next)
        const nextAllowed = allowedReturnRoutesFor(caseType, next, selectedFact)
        if (
            !nextAllowed.includes(returnRoute) ||
            (caseType === "reject" &&
                next === "return_refund" &&
                returnRoute === "no_physical_return" &&
                nextAllowed.some((route) => route !== "no_physical_return"))
        ) {
            form.setFieldValue(
                "returnRoute",
                defaultReturnRouteFor(caseType, next, selectedFact),
            )
        }
    }

    const liveQuantityError = selectedFact
        ? validateQuantityText(quantity, maxCap, unitLabel)
        : undefined
    const liveReasonError =
        reason.length > 0 ? validateReasonText(reason) : undefined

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
                    <DialogBody>
                        <DetailFormGrid layout="stack" className="space-y-4">
                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                <Field>
                                    <FieldLabel htmlFor="sales-return-create-case-type">
                                        异常类型
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-case-type"
                                        allowClear={false}
                                        disabled={busy}
                                        value={caseType}
                                        options={allowedCaseTypes.map(
                                            (value) => ({
                                                value,
                                                label: SALES_RETURN_CASE_TYPE_LABEL[
                                                    value
                                                ],
                                            }),
                                        )}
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
                                        disabled={busy}
                                        value={resolutionMode}
                                        options={allowedModes.map((value) => ({
                                            value,
                                            label: SALES_RETURN_RESOLUTION_MODE_LABEL[
                                                value
                                            ],
                                        }))}
                                        onValueChange={(value) => {
                                            if (value) {
                                                handleResolutionModeChange(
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

                            {initialFact ? (
                                <ReadOnlyField
                                    id="sales-return-create-batch"
                                    label="原交付批次"
                                    lockedLabel="已选批次"
                                    value={`${initialFact.itemSnapshot} · ${visibleFulfillmentLabel(initialFact)}`}
                                />
                            ) : (
                                <Field>
                                    <FieldLabel htmlFor="sales-return-create-batch">
                                        原交付批次
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-batch"
                                        allowClear={false}
                                        disabled={busy || batchQuery.isPending}
                                        value={sourceFactId || null}
                                        placeholder={
                                            batchQuery.isPending
                                                ? "正在加载交付批次…"
                                                : "选择原交付批次"
                                        }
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
                                                resolutionMode,
                                                returnRoute,
                                            )
                                        }
                                    />
                                    {batchQuery.isError ? (
                                        <FieldError>
                                            交付批次读取失败，请关闭后重新打开。
                                        </FieldError>
                                    ) : !selectedFact &&
                                      selectable.length === 0 &&
                                      batchQuery.isSuccess ? (
                                        <FieldDescription>
                                            {caseType === "return"
                                                ? "没有已验收的可退货交付批次。"
                                                : "没有可登记该异常的待验批次。已验收后实际退回请选择「退货」。"}
                                        </FieldDescription>
                                    ) : null}
                                </Field>
                            )}

                            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                                <Field>
                                    <FieldLabel htmlFor="sales-return-create-route">
                                        实物退回路线
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-route"
                                        allowClear={false}
                                        disabled={busy}
                                        value={
                                            allowedRoutes.includes(returnRoute)
                                                ? returnRoute
                                                : (allowedRoutes[0] ?? null)
                                        }
                                        options={allowedRoutes.map((value) => ({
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

                                <form.Field
                                    name="quantity"
                                    validators={{
                                        onChange: ({ value }) =>
                                            selectedFact
                                                ? validateQuantityText(
                                                      value,
                                                      maxCap,
                                                      unitLabel,
                                                  )
                                                : undefined,
                                        onSubmit: ({ value }) =>
                                            validateQuantityText(
                                                value,
                                                maxCap,
                                                unitLabel,
                                            ),
                                    }}
                                >
                                    {(field) => {
                                        const fieldError =
                                            (field.state.meta.errors[0] as
                                                | string
                                                | undefined) ??
                                            (field.state.meta.isTouched
                                                ? liveQuantityError
                                                : undefined)
                                        return (
                                            <Field
                                                data-invalid={
                                                    fieldError
                                                        ? "true"
                                                        : undefined
                                                }
                                            >
                                                <FieldLabel htmlFor="sales-return-create-quantity">
                                                    异常 / 申请数量
                                                    <RequiredMark />
                                                </FieldLabel>
                                                <Input
                                                    id="sales-return-create-quantity"
                                                    className="num text-right"
                                                    inputMode="decimal"
                                                    value={field.state.value}
                                                    disabled={busy}
                                                    aria-invalid={
                                                        Boolean(fieldError) ||
                                                        undefined
                                                    }
                                                    onBlur={field.handleBlur}
                                                    onChange={(event) =>
                                                        field.handleChange(
                                                            event.target.value,
                                                        )
                                                    }
                                                />
                                                {fieldError ? (
                                                    <FieldError>
                                                        {fieldError}
                                                    </FieldError>
                                                ) : maxCap ? (
                                                    <FieldDescription>
                                                        最多可填{" "}
                                                        <span className="num font-medium text-foreground">
                                                            {qtyWithUnit(
                                                                maxCap,
                                                                unitLabel,
                                                            )}
                                                        </span>
                                                    </FieldDescription>
                                                ) : null}
                                            </Field>
                                        )
                                    }}
                                </form.Field>
                            </div>

                            <form.Field
                                name="reason"
                                validators={{
                                    onBlur: ({ value }) =>
                                        validateReasonText(value),
                                    onSubmit: ({ value }) =>
                                        validateReasonText(value),
                                }}
                            >
                                {(field) => {
                                    const fieldError =
                                        (field.state.meta.errors[0] as
                                            | string
                                            | undefined) ?? liveReasonError
                                    return (
                                        <ReasonTextareaField
                                            id="sales-return-create-reason"
                                            mode="chars"
                                            max={REASON_MAX_CHARS}
                                            label="异常 / 退货原因"
                                            required
                                            rows={3}
                                            disabled={busy}
                                            value={field.state.value}
                                            error={fieldError}
                                            onBlur={field.handleBlur}
                                            onChange={(value) =>
                                                field.handleChange(value)
                                            }
                                            placeholder="说明客户反馈的短少数量、破损或拒收详情"
                                        />
                                    )
                                }}
                            </form.Field>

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
                                    description="选填，支持图片或 PDF（单份 ≤ 5 MB，最多 5 份）"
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
                        </DetailFormGrid>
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
                            disabled={
                                busy ||
                                !selectedFact ||
                                Boolean(liveQuantityError) ||
                                !reason.trim() ||
                                Boolean(liveReasonError)
                            }
                        >
                            {busy ? "提交中…" : "提交处理单"}
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}
