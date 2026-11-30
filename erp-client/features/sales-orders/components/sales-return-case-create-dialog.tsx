"use client"

import { useCallback, useEffect, useMemo, useRef, useState } from "react"
import { useStore } from "@tanstack/react-form"
import { useQuery } from "@tanstack/react-query"
import { CircleAlertIcon, TriangleAlertIcon } from "lucide-react"
import { z } from "zod"

import {
    DetailFormGrid,
    DetailInlineTable,
    OptionCombobox,
    QuantityValue,
    ReasonTextareaField,
} from "@/components/business"
import { ReadOnlyField, toFieldErrors, useAppForm } from "@/components/form"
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
import { toast } from "@/components/ui/toast"
import { uploadEvidenceFileAsset } from "@/features/file-assets/api"
import { fetchCustomerAcceptanceWorkspace } from "@/features/sales-orders/api/acceptance"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import {
    SALES_RETURN_CASE_TYPE_LABEL,
    SALES_RETURN_RESOLUTION_MODE_LABEL,
    SALES_RETURN_ROUTE_LABEL,
    type CreateSalesReturnCaseInput,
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
    visibleAcceptanceNo,
    visibleFulfillmentLabel,
} from "@/features/sales-orders/lib/acceptance-model"
import type {
    AcceptanceEligibleFact,
    AcceptanceHistoryItem,
} from "@/features/sales-orders/lib/acceptance-types"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    compareDecimal,
    formatCurrencyFixed,
    minFixed,
    multiplyFixed,
    parseDecimal,
    sumFixed,
} from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
} from "@/lib/formal-command"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import { isWorkspaceFrameActive } from "@/lib/workspace-hotkeys"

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
const MAX_EVIDENCE_FILES = 10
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

/**
 * 与后端最新放开的 `(fact_type, case_type, resolution_mode, return_route)` 矩阵对齐：
 * - `return`：仓发、直发、电子交付、服务履约均支持验收后退货；
 * - `shortage`：全部履约类型均支持；
 * - `reject`：仓发、直发、电子交付支持（服务履约使用 `service_failed`）；
 * - `service_failed`：仅服务履约支持。
 */
function availableQuantity(
    fact: AcceptanceEligibleFact,
    type: SalesReturnCaseType,
): string {
    if (type === "return") {
        return fact.returnableQuantity ?? fact.netAcceptedAllocatedQuantity
    }
    if (type === "service_failed") {
        return fact.fulfillmentFactType === "SERVICE"
            ? fact.eligibleQuantity
            : "0"
    }
    if (type === "shortage") {
        return fact.eligibleQuantity
    }
    return fact.fulfillmentFactType !== "SERVICE" ? fact.eligibleQuantity : "0"
}

function allowedResolutionModesFor(): SalesReturnResolutionMode[] {
    return [...RESOLUTION_MODES]
}

function allowedReturnRoutesFor(
    caseType: SalesReturnCaseType,
    selectedFacts: readonly AcceptanceEligibleFact[],
): SalesReturnRoute[] {
    const allPhysical = selectedFacts.every((fact) => isPhysicalFact(fact))
    const allSupplierDirect =
        selectedFacts.length > 0 &&
        selectedFacts.every(
            (fact) => fact.fulfillmentFactType === "SUPPLIER_DIRECT",
        )
    return RETURN_ROUTES.filter((route) => {
        if (route === "no_physical_return") {
            return true
        }
        if (route === "company_warehouse") {
            return (
                allPhysical &&
                caseType !== "shortage" &&
                caseType !== "service_failed"
            )
        }
        if (route === "direct_to_supplier") {
            return (
                allSupplierDirect &&
                caseType !== "shortage" &&
                caseType !== "service_failed"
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
    selectedFacts: readonly AcceptanceEligibleFact[],
): SalesReturnRoute {
    const allowed = allowedReturnRoutesFor(caseType, selectedFacts)
    if (caseType === "shortage" || caseType === "service_failed") {
        return "no_physical_return"
    }
    if (caseType === "return") {
        if (allowed.includes("company_warehouse")) {
            return "company_warehouse"
        }
        if (allowed.includes("direct_to_supplier")) {
            return "direct_to_supplier"
        }
        return "no_physical_return"
    }
    if (caseType === "reject" && resolutionMode === "return_refund") {
        if (allowed.includes("direct_to_supplier")) {
            return "direct_to_supplier"
        }
        if (allowed.includes("company_warehouse")) {
            return "company_warehouse"
        }
    }
    return allowed[0] ?? "no_physical_return"
}

function pickInitialCaseType(
    fact: AcceptanceEligibleFact | null | undefined,
    fromAcceptance: boolean,
): SalesReturnCaseType {
    if (fromAcceptance) return "return"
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
        return "请填写合法数量（最多 6 位小数）。"
    }
    if (compareDecimal(trimmed, "0", 6) <= 0) {
        return "数量必须大于 0。"
    }
    if (maxCap && compareDecimal(trimmed, maxCap, 6) > 0) {
        return `不能超过上限 ${qtyWithUnit(maxCap, unitLabel)}。`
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

function resolveAcceptancePrefill(
    acceptanceItem: AcceptanceHistoryItem,
    allFacts: readonly AcceptanceEligibleFact[],
): {
    factIds: string[]
    quantities: Record<string, string>
} {
    const allocatedByFact = new Map<string, string>()
    const lineIds = new Set<string>()
    for (const line of acceptanceItem.lines) {
        lineIds.add(line.salesOrderLineId)
        for (const allocation of line.allocations) {
            if (allocation.direction !== "APPLY") continue
            const prev = allocatedByFact.get(allocation.fulfillmentLineId)
            allocatedByFact.set(
                allocation.fulfillmentLineId,
                prev ? prev : allocation.allocatedQuantity,
            )
        }
    }

    const matched = allFacts.filter((fact) => {
        if (!isPositiveQty(availableQuantity(fact, "return"))) return false
        if (allocatedByFact.size > 0) {
            return allocatedByFact.has(fact.fulfillmentLineId)
        }
        return lineIds.has(fact.salesOrderLineId)
    })

    const factIds: string[] = []
    const quantities: Record<string, string> = {}
    for (const fact of matched) {
        const cap = availableQuantity(fact, "return")
        const allocated = allocatedByFact.get(fact.fulfillmentLineId)
        let targetQty = cap
        if (allocated && isPositiveQty(allocated)) {
            try {
                targetQty = minFixed(allocated, cap, {
                    maxScale: 6,
                    outputScale: 6,
                })
            } catch {
                targetQty = cap
            }
        }
        factIds.push(fact.fulfillmentLineId)
        quantities[fact.fulfillmentLineId] = formatQty(targetQty)
    }
    return { factIds, quantities }
}

function hasOpenComboboxPopup(): boolean {
    if (typeof document === "undefined") return false
    return Boolean(
        document.querySelector(
            '[data-slot="combobox-content"][data-open], [data-slot="select-content"][data-open], [data-slot="popover-content"][data-open], [role="listbox"][data-open]',
        ),
    )
}

export function SalesReturnCaseCreateDialog({
    open,
    onOpenChange,
    order,
    canSubmit = true,
    showSalesOrder = false,
    finalFocus,
    initialFact,
    acceptanceId,
    initialAcceptanceItem,
    onCreated,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    order: SalesOrderDetailView
    canSubmit?: boolean
    showSalesOrder?: boolean
    finalFocus?: React.ComponentProps<typeof DialogContent>["finalFocus"]
    initialFact?: AcceptanceEligibleFact | null
    acceptanceId?: string
    /** 从已确认验收记录点击「发起退货」时传入，自动切换为「退货」并预选对应批次。 */
    initialAcceptanceItem?: AcceptanceHistoryItem | null
    onCreated?: (row: SalesReturnCaseRow) => void
}) {
    const createMutation = useCreateSalesReturnCaseMutation()
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const [uploading, setUploading] = useState(false)
    const [autoPickedForOpen, setAutoPickedForOpen] = useState(false)
    const [creditAmountOverride, setCreditAmountOverride] = useState<
        string | null
    >(null)
    const submitModeRef = useRef<"draft" | "submit">("submit")
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<CreateSalesReturnCaseInput | null>(null)

    const effectiveAcceptanceId =
        acceptanceId || initialAcceptanceItem?.acceptanceId || undefined
    const acceptanceLabel = initialAcceptanceItem
        ? visibleAcceptanceNo(initialAcceptanceItem.acceptanceNo)
        : ""

    const batchQuery = useQuery({
        queryKey: salesOrderKeys.acceptance(order.id, {}),
        queryFn: () =>
            fetchCustomerAcceptanceWorkspace({ salesOrderId: order.id }, order),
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
        const fromAcceptance = Boolean(
            initialAcceptanceItem || effectiveAcceptanceId,
        )
        const initialCaseType = pickInitialCaseType(initialFact, fromAcceptance)
        const initialMode = defaultResolutionModeFor(initialCaseType)
        const initialFacts = initialFact ? [initialFact] : []
        const initialRoute = defaultReturnRouteFor(
            initialCaseType,
            initialMode,
            initialFacts,
        )
        const initialQty = initialFact
            ? formatQty(availableQuantity(initialFact, initialCaseType))
            : ""
        return {
            caseType: initialCaseType,
            resolutionMode: initialMode,
            returnRoute: initialRoute,
            selectedFactIds: initialFact ? [initialFact.fulfillmentLineId] : [],
            quantities: initialFact
                ? { [initialFact.fulfillmentLineId]: initialQty }
                : ({} as Record<string, string>),
            reason: "",
            amountAdjustmentReason: "",
            evidenceFiles: [] as File[],
        }
    }, [effectiveAcceptanceId, initialAcceptanceItem, initialFact])

    const busy = uploading || createMutation.isPending

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (busy || (!canSubmit && submitModeRef.current === "submit"))
                return
            setErrorMessage(null)

            const slot = `sales-return-create:${order.id}`

            if (attemptRef.current) {
                try {
                    const created = await createMutation.mutateAsync(
                        attemptRef.current,
                    )
                    ledgerRef.current.settle(slot, "succeeded")
                    attemptRef.current = null
                    setOutcomeUnknown(false)
                    onCreated?.(created)
                    onOpenChange(false)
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
                                ? "提交结果暂无法确认，已锁定本次建单指令，请点击「核对提交结果」重试以避免重复建单。"
                                : "登记履约异常 / 售后失败，请稍后重试。",
                        ),
                    )
                }
                return
            }

            const {
                caseType,
                resolutionMode,
                returnRoute,
                selectedFactIds,
                quantities,
                reason,
                amountAdjustmentReason,
                evidenceFiles,
            } = value
            const chosenFacts = selectedFactIds
                .map((id) =>
                    facts.find((batch) => batch.fulfillmentLineId === id),
                )
                .filter((batch): batch is AcceptanceEligibleFact =>
                    Boolean(
                        batch &&
                        isPositiveQty(availableQuantity(batch, caseType)),
                    ),
                )
            if (chosenFacts.length === 0) {
                setErrorMessage("请至少勾选一条还有可处理数量的原交付批次。")
                return
            }

            const allowedRoutes = allowedReturnRoutesFor(caseType, chosenFacts)
            const effectiveRoute = allowedRoutes.includes(returnRoute)
                ? returnRoute
                : defaultReturnRouteFor(caseType, resolutionMode, chosenFacts)

            const payloadLines: CreateSalesReturnCaseInput["lines"] = []
            for (const fact of chosenFacts) {
                const maxCap = availableQuantity(fact, caseType)
                const unitLabel =
                    fact.unitName ??
                    order.lineItems.find(
                        (line) => line.id === fact.salesOrderLineId,
                    )?.unitName
                const rawQty = quantities[fact.fulfillmentLineId] ?? ""
                const qtyError = validateQuantityText(rawQty, maxCap, unitLabel)
                if (qtyError) {
                    setErrorMessage(`${fact.itemSnapshot}：${qtyError}`)
                    return
                }
                payloadLines.push({
                    salesOrderLineId: fact.salesOrderLineId,
                    sourceFulfillmentFactType: mapFactTypeToBackend(
                        fact.fulfillmentFactType,
                    ),
                    sourceFulfillmentLineId: fact.fulfillmentLineId,
                    sourceDeliveryId: fact.deliveryId,
                    requestedQuantity: rawQty.trim(),
                })
            }

            const reasonError = validateReasonText(reason)
            if (reasonError) {
                setErrorMessage(reasonError)
                return
            }

            let creditAmountToSend: string | undefined
            let amountReasonToSend: string | undefined
            if (resolutionMode === "return_refund") {
                const effectiveCredit =
                    creditAmountOverride !== null
                        ? creditAmountOverride.trim()
                        : defaultCreditAmount
                if (!effectiveCredit) {
                    setErrorMessage("请填写拟红字冲减含税金额。")
                    return
                }
                try {
                    parseDecimal(effectiveCredit, { maxScale: 2 })
                } catch {
                    setErrorMessage("拟冲减金额格式不正确，最多保留 2 位小数。")
                    return
                }
                if (compareDecimal(effectiveCredit, "0", 2) < 0) {
                    setErrorMessage("拟冲减金额不能小于 0。")
                    return
                }
                const trimmedAmountReason = amountAdjustmentReason.trim()
                if (
                    defaultCreditAmount &&
                    compareDecimal(effectiveCredit, defaultCreditAmount, 2) !==
                        0 &&
                    !trimmedAmountReason
                ) {
                    setErrorMessage(
                        "微调后的拟冲减金额与原单价参考合计不一致，请填写金额调整说明。",
                    )
                    return
                }
                if (trimmedAmountReason.length > 500) {
                    setErrorMessage("金额调整说明不能超过 500 字。")
                    return
                }
                creditAmountToSend = effectiveCredit
                amountReasonToSend = trimmedAmountReason || undefined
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
                const payloadBase: Omit<
                    CreateSalesReturnCaseInput,
                    "idempotencyKey"
                > = {
                    salesOrderId: order.id,
                    acceptanceId: effectiveAcceptanceId,
                    caseType,
                    resolutionMode,
                    returnRoute: effectiveRoute,
                    reason,
                    discoveredAtSecs: Math.floor(Date.now() / 1000),
                    evidenceAttachmentIds,
                    submitForApproval: submitModeRef.current === "submit",
                    creditAmount: creditAmountToSend,
                    amountAdjustmentReason: amountReasonToSend,
                    lines: payloadLines,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `create-return-${order.id}`,
                    payloadBase,
                )
                const requestPayload: CreateSalesReturnCaseInput = {
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                }
                attemptRef.current = requestPayload
                const created = await createMutation.mutateAsync(requestPayload)
                ledgerRef.current.settle(slot, "succeeded")
                attemptRef.current = null
                setOutcomeUnknown(false)
                onCreated?.(created)
                onOpenChange(false)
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
                            ? "提交结果暂无法确认，已锁定本次建单指令，请点击「核对提交结果」重试以避免重复建单。"
                            : "登记履约异常 / 售后失败，请稍后重试。",
                    ),
                )
            } finally {
                setUploading(false)
            }
        },
    })

    useEffect(() => {
        const slot = `sales-return-create:${order.id}`
        if (!open) {
            setAutoPickedForOpen(false)
            setCreditAmountOverride(null)
            submitModeRef.current = "submit"
            setOutcomeUnknown(false)
            attemptRef.current = null
            ledgerRef.current.settle(slot, "failed")
            return
        }
        setErrorMessage(null)
        setCreditAmountOverride(null)
        submitModeRef.current = "submit"
        setOutcomeUnknown(false)
        attemptRef.current = null
        ledgerRef.current.settle(slot, "failed")
        form.reset(defaults)
    }, [defaults, form, open, order.id])

    // 激活工作台 iframe 内按 Escape 时，若未展开下拉菜单则稳定关闭弹窗（design-qa.md §5.4）。
    useEffect(() => {
        if (!open) return
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key !== "Escape" || event.isComposing || busy) return
            if (!isWorkspaceFrameActive()) return
            if (hasOpenComboboxPopup()) return
            event.preventDefault()
            event.stopPropagation()
            onOpenChange(false)
        }
        window.addEventListener("keydown", onKeyDown, true)
        return () => window.removeEventListener("keydown", onKeyDown, true)
    }, [busy, onOpenChange, open])

    const {
        caseType,
        resolutionMode,
        returnRoute,
        selectedFactIds,
        quantities,
        reason,
        amountAdjustmentReason,
        evidenceFiles,
    } = useStore(form.store, (state) => state.values)

    // 打开弹窗且未指定单个初始批次时，数据到达后自动预选（来自验收记录则预选对应批次，否则自动选首个可处理类型与批次）。
    useEffect(() => {
        if (!open || initialFact || autoPickedForOpen || !batchQuery.isSuccess)
            return
        setAutoPickedForOpen(true)

        if (initialAcceptanceItem) {
            const prefill = resolveAcceptancePrefill(
                initialAcceptanceItem,
                facts,
            )
            const matchedFacts = prefill.factIds
                .map((id) =>
                    facts.find((fact) => fact.fulfillmentLineId === id),
                )
                .filter((fact): fact is AcceptanceEligibleFact => Boolean(fact))
            if (matchedFacts.length > 0) {
                const nextMode: SalesReturnResolutionMode = "return_refund"
                const nextRoute = defaultReturnRouteFor(
                    "return",
                    nextMode,
                    matchedFacts,
                )
                form.setFieldValue("caseType", "return")
                form.setFieldValue("resolutionMode", nextMode)
                form.setFieldValue("returnRoute", nextRoute)
                form.setFieldValue("selectedFactIds", prefill.factIds)
                form.setFieldValue("quantities", prefill.quantities)
                return
            }
        }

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
        const nextMode =
            nextType === "return" ? "return_refund" : resolutionMode
        const nextRoute = defaultReturnRouteFor(nextType, nextMode, [firstFact])
        if (nextType !== caseType) form.setFieldValue("caseType", nextType)
        if (nextMode !== resolutionMode) {
            form.setFieldValue("resolutionMode", nextMode)
        }
        form.setFieldValue("returnRoute", nextRoute)
        form.setFieldValue("selectedFactIds", [firstFact.fulfillmentLineId])
        form.setFieldValue("quantities", {
            [firstFact.fulfillmentLineId]: formatQty(
                availableQuantity(firstFact, nextType),
            ),
        })
    }, [
        autoPickedForOpen,
        batchQuery.isSuccess,
        caseType,
        facts,
        form,
        initialAcceptanceItem,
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
    const selectedFacts = useMemo(
        () =>
            selectedFactIds
                .map((id) =>
                    selectable.find((fact) => fact.fulfillmentLineId === id),
                )
                .filter((fact): fact is AcceptanceEligibleFact =>
                    Boolean(fact),
                ),
        [selectable, selectedFactIds],
    )
    const singleMode = Boolean(initialFact) || selectable.length <= 1
    const primaryFact = selectedFacts[0] ?? selectable[0]
    const primaryMaxCap =
        primaryFact && availableQuantity(primaryFact, caseType)
    const unitForFact = useCallback(
        (fact: AcceptanceEligibleFact | undefined) =>
            fact?.unitName ??
            order.lineItems.find((line) => line.id === fact?.salesOrderLineId)
                ?.unitName,
        [order.lineItems],
    )

    const allowedCaseTypes = useMemo(
        () =>
            CASE_TYPES.filter(
                (value) =>
                    !initialFact ||
                    isPositiveQty(availableQuantity(initialFact, value)),
            ),
        [initialFact],
    )
    const allowedModes = useMemo(() => allowedResolutionModesFor(), [])
    const allowedRoutes = useMemo(
        () => allowedReturnRoutesFor(caseType, selectedFacts),
        [caseType, selectedFacts],
    )

    const reconcileRoute = (
        nextType: SalesReturnCaseType,
        nextMode: SalesReturnResolutionMode,
        nextFacts: readonly AcceptanceEligibleFact[],
        currentRoute: SalesReturnRoute,
    ) => {
        const nextAllowed = allowedReturnRoutesFor(nextType, nextFacts)
        if (!nextAllowed.includes(currentRoute)) {
            form.setFieldValue(
                "returnRoute",
                defaultReturnRouteFor(nextType, nextMode, nextFacts),
            )
        }
    }

    const setSingleBatch = (
        batch: AcceptanceEligibleFact | undefined,
        type: SalesReturnCaseType,
        mode: SalesReturnResolutionMode,
        currentRoute: SalesReturnRoute,
    ) => {
        const nextIds = batch ? [batch.fulfillmentLineId] : []
        form.setFieldValue("selectedFactIds", nextIds)
        form.setFieldValue(
            "quantities",
            batch
                ? {
                      [batch.fulfillmentLineId]: formatQty(
                          availableQuantity(batch, type),
                      ),
                  }
                : {},
        )
        reconcileRoute(type, mode, batch ? [batch] : [], currentRoute)
    }

    const toggleMultiBatch = (
        fact: AcceptanceEligibleFact,
        checked: boolean,
    ) => {
        const id = fact.fulfillmentLineId
        const nextIds = checked
            ? selectedFactIds.includes(id)
                ? selectedFactIds
                : [...selectedFactIds, id]
            : selectedFactIds.filter((item) => item !== id)
        const nextQuantities = { ...quantities }
        if (checked && !nextQuantities[id]) {
            nextQuantities[id] = formatQty(availableQuantity(fact, caseType))
        }
        const nextFacts = nextIds
            .map((factId) =>
                selectable.find((item) => item.fulfillmentLineId === factId),
            )
            .filter((item): item is AcceptanceEligibleFact => Boolean(item))
        form.setFieldValue("selectedFactIds", nextIds)
        form.setFieldValue("quantities", nextQuantities)
        reconcileRoute(caseType, resolutionMode, nextFacts, returnRoute)
    }

    const toggleAllBatches = (checked: boolean) => {
        if (!checked) {
            form.setFieldValue("selectedFactIds", [])
            reconcileRoute(caseType, resolutionMode, [], returnRoute)
            return
        }
        const nextIds = selectable.map((fact) => fact.fulfillmentLineId)
        const nextQuantities = { ...quantities }
        for (const fact of selectable) {
            if (!nextQuantities[fact.fulfillmentLineId]) {
                nextQuantities[fact.fulfillmentLineId] = formatQty(
                    availableQuantity(fact, caseType),
                )
            }
        }
        form.setFieldValue("selectedFactIds", nextIds)
        form.setFieldValue("quantities", nextQuantities)
        reconcileRoute(caseType, resolutionMode, selectable, returnRoute)
    }

    const handleCaseTypeChange = (next: SalesReturnCaseType) => {
        const nextMode = defaultResolutionModeFor(next)
        const nextSelectable = facts.filter((fact) =>
            isPositiveQty(availableQuantity(fact, next)),
        )
        const keptFacts = selectedFacts.filter((fact) =>
            isPositiveQty(availableQuantity(fact, next)),
        )
        const nextFacts =
            keptFacts.length > 0
                ? keptFacts
                : nextSelectable[0]
                  ? [nextSelectable[0]]
                  : []
        const nextRoute = defaultReturnRouteFor(next, nextMode, nextFacts)
        const nextQuantities: Record<string, string> = {}
        for (const fact of nextFacts) {
            nextQuantities[fact.fulfillmentLineId] = formatQty(
                availableQuantity(fact, next),
            )
        }
        form.setFieldValue("caseType", next)
        form.setFieldValue("resolutionMode", nextMode)
        form.setFieldValue("returnRoute", nextRoute)
        form.setFieldValue(
            "selectedFactIds",
            nextFacts.map((fact) => fact.fulfillmentLineId),
        )
        form.setFieldValue("quantities", nextQuantities)
    }

    const handleResolutionModeChange = (next: SalesReturnResolutionMode) => {
        form.setFieldValue("resolutionMode", next)
        const nextAllowed = allowedReturnRoutesFor(caseType, selectedFacts)
        if (
            !nextAllowed.includes(returnRoute) ||
            (caseType === "reject" &&
                next === "return_refund" &&
                returnRoute === "no_physical_return" &&
                nextAllowed.some((route) => route !== "no_physical_return"))
        ) {
            form.setFieldValue(
                "returnRoute",
                defaultReturnRouteFor(caseType, next, selectedFacts),
            )
        }
    }

    const lineErrors = useMemo(() => {
        const errors = new Map<string, string>()
        for (const fact of selectedFacts) {
            const err = validateQuantityText(
                quantities[fact.fulfillmentLineId] ?? "",
                availableQuantity(fact, caseType),
                unitForFact(fact),
            )
            if (err) errors.set(fact.fulfillmentLineId, err)
        }
        return errors
    }, [caseType, quantities, selectedFacts, unitForFact])

    const defaultCreditAmount = useMemo(() => {
        if (resolutionMode !== "return_refund") return ""
        const amounts: string[] = []
        for (const fact of selectedFacts) {
            const rawQty = (quantities[fact.fulfillmentLineId] ?? "").trim()
            if (!rawQty) continue
            const unitPrice = order.lineItems.find(
                (line) => line.id === fact.salesOrderLineId,
            )?.unitPriceGross
            if (!unitPrice) continue
            try {
                amounts.push(
                    multiplyFixed(rawQty, unitPrice, {
                        leftMaxScale: 6,
                        rightMaxScale: 4,
                        outputScale: 2,
                    }),
                )
            } catch {
                // 等待用户输入有效数量后再计算参考金额
            }
        }
        if (amounts.length === 0) return ""
        return sumFixed(amounts, { maxScale: 2, outputScale: 2 })
    }, [order.lineItems, quantities, resolutionMode, selectedFacts])

    const effectiveCreditAmount =
        creditAmountOverride !== null
            ? creditAmountOverride.trim()
            : defaultCreditAmount

    const creditAmountError = useMemo(() => {
        if (resolutionMode !== "return_refund") return undefined
        if (!effectiveCreditAmount) return "请填写拟红字冲减含税金额"
        try {
            parseDecimal(effectiveCreditAmount, { maxScale: 2 })
        } catch {
            return "金额格式不正确，最多保留 2 位小数"
        }
        if (compareDecimal(effectiveCreditAmount, "0", 2) < 0) {
            return "拟冲减金额不能小于 0"
        }
        return undefined
    }, [effectiveCreditAmount, resolutionMode])

    const isCreditAdjusted = useMemo(() => {
        if (
            resolutionMode !== "return_refund" ||
            !defaultCreditAmount ||
            !effectiveCreditAmount ||
            creditAmountError
        ) {
            return false
        }
        return (
            compareDecimal(effectiveCreditAmount, defaultCreditAmount, 2) !== 0
        )
    }, [
        creditAmountError,
        defaultCreditAmount,
        effectiveCreditAmount,
        resolutionMode,
    ])

    const amountAdjustmentReasonError = useMemo(() => {
        if (resolutionMode !== "return_refund") return undefined
        const trimmed = amountAdjustmentReason.trim()
        if (isCreditAdjusted && !trimmed) {
            return "微调金额与原单价参考合计不一致，请填写调整说明"
        }
        if (trimmed.length > 500) {
            return "金额调整说明不能超过 500 字"
        }
        return undefined
    }, [amountAdjustmentReason, isCreditAdjusted, resolutionMode])

    const primaryQuantityError = primaryFact
        ? lineErrors.get(primaryFact.fulfillmentLineId)
        : undefined
    const liveReasonError =
        reason.length > 0 ? validateReasonText(reason) : undefined
    const locked = busy || outcomeUnknown
    const allSelected =
        selectable.length > 0 && selectedFacts.length === selectable.length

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
                finalFocus={finalFocus}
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
                        <DetailFormGrid
                            layout="stack"
                            className="@container space-y-4"
                        >
                            {showSalesOrder ? (
                                <ReadOnlyField
                                    id="sales-return-create-sales-order"
                                    label="来源销售单"
                                    value={`${order.documentNumber} · ${order.customerName}`}
                                />
                            ) : null}
                            {effectiveAcceptanceId ? (
                                <ReadOnlyField
                                    id="sales-return-create-acceptance"
                                    label="来源验收记录"
                                    lockedLabel="已关联"
                                    value={
                                        acceptanceLabel || effectiveAcceptanceId
                                    }
                                />
                            ) : null}

                            <div className="grid grid-cols-1 gap-3 @sm:grid-cols-2">
                                <Field>
                                    <FieldLabel htmlFor="sales-return-create-case-type">
                                        异常类型
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-case-type"
                                        allowClear={false}
                                        disabled={locked}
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
                                        处置方式
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-resolution-mode"
                                        allowClear={false}
                                        disabled={locked}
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
                                            ? "由采购或仓库直接补发/重做（含验收后换货），不改销售单也不改应付。"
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
                            ) : singleMode ? (
                                <Field>
                                    <FieldLabel htmlFor="sales-return-create-batch">
                                        原交付批次
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-batch"
                                        allowClear={false}
                                        disabled={
                                            locked || batchQuery.isPending
                                        }
                                        value={
                                            primaryFact?.fulfillmentLineId ??
                                            null
                                        }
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
                                            setSingleBatch(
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
                                    ) : selectable.length === 0 &&
                                      batchQuery.isSuccess ? (
                                        <FieldDescription>
                                            {caseType === "return"
                                                ? "没有已验收的可退货交付批次。"
                                                : "没有可登记该异常的待验批次。已验收后实际退回请选择「退货」。"}
                                        </FieldDescription>
                                    ) : null}
                                </Field>
                            ) : (
                                <div className="space-y-2">
                                    <div className="flex flex-wrap items-baseline justify-between gap-2">
                                        <FieldLabel>
                                            选择异常 /
                                            退货明细（支持多行合并建单）
                                            <RequiredMark />
                                        </FieldLabel>
                                        <span className="num text-xs text-muted-foreground">
                                            已选 {selectedFacts.length} /{" "}
                                            {selectable.length} 批
                                        </span>
                                    </div>
                                    <DetailInlineTable
                                        frame="inline"
                                        inputStyle="bordered"
                                    >
                                        <Table>
                                            <TableHeader>
                                                <TableRow>
                                                    <TableHead className="w-9">
                                                        <NativeCheckbox
                                                            id="sales-return-create-select-all"
                                                            aria-label="全选可处理批次"
                                                            disabled={locked}
                                                            checked={
                                                                allSelected
                                                            }
                                                            onChange={(event) =>
                                                                toggleAllBatches(
                                                                    event.target
                                                                        .checked,
                                                                )
                                                            }
                                                        />
                                                    </TableHead>
                                                    <TableHead>
                                                        商品与原交付批次
                                                    </TableHead>
                                                    <TableHead data-align="end">
                                                        可处理上限
                                                    </TableHead>
                                                    <TableHead
                                                        data-align="end"
                                                        className="w-32"
                                                    >
                                                        申请数量
                                                    </TableHead>
                                                </TableRow>
                                            </TableHeader>
                                            <TableBody>
                                                {selectable.map(
                                                    (fact, index) => {
                                                        const factId =
                                                            fact.fulfillmentLineId
                                                        const seg =
                                                            toAutomationIdSegment(
                                                                factId,
                                                            )
                                                        const checked =
                                                            selectedFactIds.includes(
                                                                factId,
                                                            )
                                                        const cap =
                                                            availableQuantity(
                                                                fact,
                                                                caseType,
                                                            )
                                                        const unit =
                                                            unitForFact(fact)
                                                        const qtyErr = checked
                                                            ? lineErrors.get(
                                                                  factId,
                                                              )
                                                            : undefined
                                                        const isPrimaryQtyInput =
                                                            (selectedFactIds.length >
                                                                0 &&
                                                                selectedFactIds[0] ===
                                                                    factId) ||
                                                            (selectedFactIds.length ===
                                                                0 &&
                                                                index === 0)
                                                        return (
                                                            <TableRow
                                                                key={factId}
                                                            >
                                                                <TableCell className="align-top">
                                                                    <NativeCheckbox
                                                                        id={`sales-return-create-line-toggle-${seg}`}
                                                                        aria-label={`选择 ${fact.itemSnapshot}`}
                                                                        disabled={
                                                                            locked
                                                                        }
                                                                        checked={
                                                                            checked
                                                                        }
                                                                        onChange={(
                                                                            event,
                                                                        ) =>
                                                                            toggleMultiBatch(
                                                                                fact,
                                                                                event
                                                                                    .target
                                                                                    .checked,
                                                                            )
                                                                        }
                                                                    />
                                                                </TableCell>
                                                                <TableCell className="whitespace-normal">
                                                                    <div className="font-medium text-foreground">
                                                                        {
                                                                            fact.itemSnapshot
                                                                        }
                                                                    </div>
                                                                    <div className="num mt-0.5 text-xs text-muted-foreground">
                                                                        {visibleFulfillmentLabel(
                                                                            fact,
                                                                        )}
                                                                    </div>
                                                                </TableCell>
                                                                <TableCell data-align="end">
                                                                    <QuantityValue
                                                                        value={
                                                                            cap
                                                                        }
                                                                        unit={
                                                                            unit
                                                                        }
                                                                        className="text-muted-foreground"
                                                                    />
                                                                </TableCell>
                                                                <TableCell
                                                                    data-align="end"
                                                                    className="align-top"
                                                                >
                                                                    <div className="flex flex-col items-end gap-1">
                                                                        <Input
                                                                            id={
                                                                                isPrimaryQtyInput
                                                                                    ? "sales-return-create-quantity"
                                                                                    : `sales-return-create-quantity-${seg}`
                                                                            }
                                                                            aria-label={`${fact.itemSnapshot} 申请数量`}
                                                                            size="sm"
                                                                            className="num w-24 text-right"
                                                                            inputMode="decimal"
                                                                            disabled={
                                                                                locked ||
                                                                                !checked
                                                                            }
                                                                            aria-invalid={
                                                                                Boolean(
                                                                                    qtyErr,
                                                                                ) ||
                                                                                undefined
                                                                            }
                                                                            value={
                                                                                quantities[
                                                                                    factId
                                                                                ] ??
                                                                                ""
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
                                                                                        [factId]:
                                                                                            event
                                                                                                .target
                                                                                                .value,
                                                                                    }),
                                                                                )
                                                                            }
                                                                        />
                                                                        {qtyErr ? (
                                                                            <span className="text-xs text-destructive">
                                                                                {
                                                                                    qtyErr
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
                                    <FieldDescription>
                                        可同时勾选多条原交付批次合并提交；不同交付方式混选时系统自动匹配共同支持的退货路径。
                                    </FieldDescription>
                                </div>
                            )}

                            <div
                                className={
                                    singleMode
                                        ? "grid grid-cols-1 gap-3 @sm:grid-cols-2"
                                        : "grid grid-cols-1 gap-3"
                                }
                            >
                                <Field>
                                    <FieldLabel htmlFor="sales-return-create-route">
                                        退货路径
                                        <RequiredMark />
                                    </FieldLabel>
                                    <OptionCombobox
                                        id="sales-return-create-route"
                                        allowClear={false}
                                        disabled={locked}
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

                                {singleMode ? (
                                    <Field
                                        data-invalid={
                                            primaryQuantityError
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
                                            value={
                                                primaryFact
                                                    ? (quantities[
                                                          primaryFact
                                                              .fulfillmentLineId
                                                      ] ?? "")
                                                    : ""
                                            }
                                            disabled={locked || !primaryFact}
                                            aria-invalid={
                                                Boolean(primaryQuantityError) ||
                                                undefined
                                            }
                                            onChange={(event) => {
                                                if (!primaryFact) return
                                                const factId =
                                                    primaryFact.fulfillmentLineId
                                                form.setFieldValue(
                                                    "quantities",
                                                    (prev) => ({
                                                        ...prev,
                                                        [factId]:
                                                            event.target.value,
                                                    }),
                                                )
                                            }}
                                        />
                                        {primaryQuantityError ? (
                                            <FieldError>
                                                {primaryQuantityError}
                                            </FieldError>
                                        ) : primaryMaxCap ? (
                                            <FieldDescription>
                                                最多可填{" "}
                                                <QuantityValue
                                                    value={primaryMaxCap}
                                                    unit={unitForFact(
                                                        primaryFact,
                                                    )}
                                                    className="text-xs font-medium text-foreground"
                                                />
                                            </FieldDescription>
                                        ) : null}
                                    </Field>
                                ) : null}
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
                                        toFieldErrors(
                                            field.state.meta.errors,
                                        )[0]?.message ?? liveReasonError
                                    return (
                                        <ReasonTextareaField
                                            id="sales-return-create-reason"
                                            mode="chars"
                                            max={REASON_MAX_CHARS}
                                            label="异常 / 退货原因"
                                            required
                                            rows={3}
                                            disabled={locked}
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

                            {resolutionMode === "return_refund" ? (
                                <div className="grid grid-cols-1 gap-3 rounded-lg bg-surface-sunken p-3 @sm:grid-cols-2">
                                    <Field
                                        data-invalid={
                                            creditAmountError
                                                ? "true"
                                                : undefined
                                        }
                                    >
                                        <div className="flex items-center justify-between gap-2">
                                            <FieldLabel htmlFor="sales-return-create-credit-amount">
                                                拟红字冲减含税金额
                                                <RequiredMark />
                                            </FieldLabel>
                                            {creditAmountOverride !== null &&
                                            defaultCreditAmount ? (
                                                <Button
                                                    id="sales-return-create-reset-credit"
                                                    type="button"
                                                    size="xs"
                                                    variant="ghost"
                                                    disabled={locked}
                                                    onClick={() =>
                                                        setCreditAmountOverride(
                                                            null,
                                                        )
                                                    }
                                                >
                                                    恢复参考金额
                                                </Button>
                                            ) : null}
                                        </div>
                                        <Input
                                            id="sales-return-create-credit-amount"
                                            className="num bg-card text-right"
                                            inputMode="decimal"
                                            disabled={locked}
                                            value={
                                                creditAmountOverride ??
                                                defaultCreditAmount
                                            }
                                            aria-invalid={
                                                Boolean(creditAmountError) ||
                                                undefined
                                            }
                                            onChange={(event) =>
                                                setCreditAmountOverride(
                                                    event.target.value,
                                                )
                                            }
                                        />
                                        {creditAmountError ? (
                                            <FieldError>
                                                {creditAmountError}
                                            </FieldError>
                                        ) : defaultCreditAmount ? (
                                            <FieldDescription className="num">
                                                按原销售单价参考合计：
                                                {formatCurrencyFixed(
                                                    defaultCreditAmount,
                                                    {
                                                        maxScale: 2,
                                                        minimumFractionDigits: 2,
                                                        maximumFractionDigits: 2,
                                                    },
                                                )}
                                            </FieldDescription>
                                        ) : null}
                                    </Field>

                                    <form.Field name="amountAdjustmentReason">
                                        {(field) => (
                                            <ReasonTextareaField
                                                id="sales-return-create-amount-reason"
                                                mode="chars"
                                                max={500}
                                                label={
                                                    isCreditAdjusted
                                                        ? "金额调整说明"
                                                        : "金额调整说明（微调金额时必填）"
                                                }
                                                required={isCreditAdjusted}
                                                rows={2}
                                                disabled={locked}
                                                textareaClassName="bg-card"
                                                value={field.state.value}
                                                error={
                                                    amountAdjustmentReasonError
                                                }
                                                onBlur={field.handleBlur}
                                                onChange={(next) =>
                                                    field.handleChange(next)
                                                }
                                                placeholder="如因折让、扣费等微调冲减金额，请说明依据"
                                            />
                                        )}
                                    </form.Field>
                                </div>
                            ) : null}

                            <Field>
                                <FieldLabel htmlFor="sales-return-create-evidence-input">
                                    异常凭证（选填）
                                </FieldLabel>
                                <FileUpload
                                    idPrefix="sales-return-create-evidence"
                                    accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"
                                    multiple
                                    density="compact"
                                    disabled={locked}
                                    label="上传物流截图、破损照片或沟通记录"
                                    description={`选填，支持图片或 PDF（单份 ≤ 5 MB，最多 ${MAX_EVIDENCE_FILES} 份）`}
                                    selectedFiles={evidenceFiles}
                                    maxFileSize={MAX_EVIDENCE_BYTES}
                                    onFilesSelected={(files) => {
                                        form.setFieldValue(
                                            "evidenceFiles",
                                            (prev) => {
                                                const merged = [
                                                    ...prev,
                                                    ...files,
                                                ]
                                                if (
                                                    merged.length >
                                                    MAX_EVIDENCE_FILES
                                                ) {
                                                    toast.add({
                                                        type: "warning",
                                                        title: "超出凭证数量上限",
                                                        description: `每张售后处理单最多上传 ${MAX_EVIDENCE_FILES} 份凭证，超出部分未加入。`,
                                                    })
                                                }
                                                return merged.slice(
                                                    0,
                                                    MAX_EVIDENCE_FILES,
                                                )
                                            },
                                        )
                                    }}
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
                                            ? "提交结果待核对"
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
                            id="sales-return-create-cancel"
                            type="button"
                            variant="outline"
                            size="sm"
                            disabled={busy}
                            onClick={() => onOpenChange(false)}
                        >
                            取消
                        </Button>
                        {!outcomeUnknown ? (
                            <LoadingButton
                                id="sales-return-create-save-draft"
                                type="button"
                                variant="outline"
                                size="sm"
                                loading={
                                    busy && submitModeRef.current === "draft"
                                }
                                disabled={
                                    busy ||
                                    selectedFacts.length === 0 ||
                                    lineErrors.size > 0 ||
                                    !reason.trim() ||
                                    Boolean(liveReasonError) ||
                                    Boolean(creditAmountError) ||
                                    Boolean(amountAdjustmentReasonError)
                                }
                                onClick={() => {
                                    submitModeRef.current = "draft"
                                    void form.handleSubmit()
                                }}
                            >
                                保存草稿
                            </LoadingButton>
                        ) : null}
                        {canSubmit || outcomeUnknown ? (
                            <LoadingButton
                                id="sales-return-create-submit"
                                type="submit"
                                size="sm"
                                loading={
                                    busy &&
                                    (outcomeUnknown ||
                                        submitModeRef.current === "submit")
                                }
                                disabled={
                                    busy ||
                                    (!outcomeUnknown &&
                                        (selectedFacts.length === 0 ||
                                            lineErrors.size > 0 ||
                                            !reason.trim() ||
                                            Boolean(liveReasonError) ||
                                            Boolean(creditAmountError) ||
                                            Boolean(
                                                amountAdjustmentReasonError,
                                            )))
                                }
                                onClick={() => {
                                    if (!outcomeUnknown)
                                        submitModeRef.current = "submit"
                                }}
                            >
                                {busy
                                    ? "提交中…"
                                    : outcomeUnknown
                                      ? "核对提交结果"
                                      : "保存并提交审批"}
                            </LoadingButton>
                        ) : null}
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}
