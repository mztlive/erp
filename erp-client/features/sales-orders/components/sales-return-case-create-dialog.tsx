"use client"

import { useCallback, useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import { useStore } from "@tanstack/react-form"
import { useQuery } from "@tanstack/react-query"
import {
    ArrowUpRightIcon,
    CircleAlertIcon,
    CircleCheckIcon,
    TriangleAlertIcon,
} from "lucide-react"
import { z } from "zod"

import {
    BusinessStatusBadge,
    DetailFormGrid,
    DetailInlineTable,
    OptionCombobox,
    QuantityValue,
    ReasonTextareaField,
} from "@/components/business"
import { ReadOnlyField, toFieldErrors, useAppForm } from "@/components/form"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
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
import { uploadEvidenceFileAsset } from "@/features/file-assets/api/file-assets"
import { fetchCustomerAcceptanceWorkspace } from "@/features/sales-orders/api/acceptance"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import {
    SALES_RETURN_CASE_TYPE_LABEL,
    SALES_RETURN_RESOLUTION_MODE_LABEL,
    SALES_RETURN_ROUTE_LABEL,
    type BatchCreateSalesReturnCasesInput,
    type BatchCreateSalesReturnCasesResult,
    type CreateSalesReturnCaseInput,
    type SalesReturnCaseRow,
    type SalesReturnCaseType,
    type SalesReturnResolutionMode,
    type SalesReturnRoute,
} from "@/features/sales-orders/api/sales-return-cases"
import { salesOrderKeys } from "@/features/sales-orders/hooks/queries"
import {
    useCreateSalesReturnCaseMutation,
    useCreateSalesReturnCasesBatchMutation,
} from "@/features/sales-orders/hooks/use-sales-return-cases"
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
import { mergeSelectedFiles, removeSelectedFile } from "@/lib/file-selection"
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
const EVIDENCE_UPLOAD_ID = "sales-return-create-evidence"
const REASON_MAX_CHARS = 170
const REASON_MAX_BYTES = 512
const OWN_STOCK_GROUP_KEY = "__OWN_STOCK__"

type ReturnSplitGroup = {
    groupKey: string
    sourcePurchaseOrderId: string | null
    sourcePurchaseOrderNo?: string
    sourceSupplierName?: string
    sourceProcurementOwnerUserId?: string
    sourceProcurementOwnerName?: string
    facts: AcceptanceEligibleFact[]
    defaultCreditAmount: string
}

type CreditAdjustmentValidation = {
    effectiveCredit: string
    isAdjusted: boolean
    creditError?: string
    reasonError?: string
}

type PendingCreateAttempt =
    | { kind: "single"; payload: CreateSalesReturnCaseInput }
    | { kind: "batch"; payload: BatchCreateSalesReturnCasesInput }

function compareAscii(left: string, right: string): number {
    if (left < right) return -1
    if (left > right) return 1
    return 0
}

function formatFactSourceSummary(fact: {
    sourcePurchaseOrderId?: string | null
    sourcePurchaseOrderNo?: string
    sourceSupplierName?: string
    sourceProcurementOwnerUserId?: string
    sourceProcurementOwnerName?: string
}): string {
    if (!fact.sourcePurchaseOrderId) {
        return "公司自有库存"
    }
    const parts = [`采购单 ${fact.sourcePurchaseOrderNo || "待补充单号"}`]
    if (fact.sourceSupplierName) {
        parts.push(fact.sourceSupplierName)
    }
    if (fact.sourceProcurementOwnerName) {
        parts.push(`采购：${fact.sourceProcurementOwnerName}`)
    } else if (!fact.sourceProcurementOwnerUserId) {
        parts.push("未指派采购负责人")
    }
    return parts.join(" · ")
}

function computeFactLineReferenceGross(
    fact: AcceptanceEligibleFact,
    rawQty: string | undefined,
    orderLineItems: SalesOrderDetailView["lineItems"],
): string | undefined {
    const trimmed = rawQty?.trim()
    if (!trimmed) return undefined
    const unitPrice = orderLineItems.find(
        (line) => line.id === fact.salesOrderLineId,
    )?.unitPriceGross
    if (!unitPrice) return undefined
    try {
        return multiplyFixed(trimmed, unitPrice, {
            leftMaxScale: 6,
            rightMaxScale: 4,
            outputScale: 2,
        })
    } catch {
        return undefined
    }
}

function computeDefaultCreditAmount(
    facts: readonly AcceptanceEligibleFact[],
    quantities: Readonly<Record<string, string>>,
    orderLineItems: SalesOrderDetailView["lineItems"],
): string {
    const amounts: string[] = []
    for (const fact of facts) {
        const lineAmount = computeFactLineReferenceGross(
            fact,
            quantities[fact.fulfillmentLineId],
            orderLineItems,
        )
        if (lineAmount !== undefined) {
            amounts.push(lineAmount)
        }
    }
    if (amounts.length === 0) return ""
    return sumFixed(amounts, { maxScale: 2, outputScale: 2 })
}

function groupReturnFacts(
    selectedFacts: readonly AcceptanceEligibleFact[],
    quantities: Readonly<Record<string, string>>,
    orderLineItems: SalesOrderDetailView["lineItems"],
): ReturnSplitGroup[] {
    const map = new Map<string, Omit<ReturnSplitGroup, "defaultCreditAmount">>()
    for (const fact of selectedFacts) {
        const poId = fact.sourcePurchaseOrderId ?? null
        const groupKey = poId ?? OWN_STOCK_GROUP_KEY
        const existing = map.get(groupKey)
        if (existing) {
            existing.facts.push(fact)
            continue
        }
        map.set(groupKey, {
            groupKey,
            sourcePurchaseOrderId: poId,
            sourcePurchaseOrderNo: fact.sourcePurchaseOrderNo,
            sourceSupplierName: fact.sourceSupplierName,
            sourceProcurementOwnerUserId: fact.sourceProcurementOwnerUserId,
            sourceProcurementOwnerName: fact.sourceProcurementOwnerName,
            facts: [fact],
        })
    }

    const groups: ReturnSplitGroup[] = Array.from(map.values()).map(
        (group) => ({
            ...group,
            defaultCreditAmount: computeDefaultCreditAmount(
                group.facts,
                quantities,
                orderLineItems,
            ),
        }),
    )

    groups.sort((left, right) => {
        if (
            left.sourcePurchaseOrderId === null &&
            right.sourcePurchaseOrderId === null
        ) {
            return 0
        }
        if (left.sourcePurchaseOrderId === null) return 1
        if (right.sourcePurchaseOrderId === null) return -1
        const byNo = compareAscii(
            left.sourcePurchaseOrderNo || left.sourcePurchaseOrderId,
            right.sourcePurchaseOrderNo || right.sourcePurchaseOrderId,
        )
        if (byNo !== 0) return byNo
        return compareAscii(
            left.sourcePurchaseOrderId,
            right.sourcePurchaseOrderId,
        )
    })
    return groups
}

function validateCreditAdjustment(
    effectiveCreditRaw: string,
    defaultCreditAmount: string,
    adjustmentReason: string,
): CreditAdjustmentValidation {
    const effectiveCredit = effectiveCreditRaw.trim()
    let creditError: string | undefined
    if (!effectiveCredit) {
        creditError = "请填写拟红字冲减含税金额"
    } else {
        try {
            parseDecimal(effectiveCredit, { maxScale: 2 })
            if (compareDecimal(effectiveCredit, "0", 2) < 0) {
                creditError = "拟冲减金额不能小于 0"
            } else if (
                defaultCreditAmount &&
                compareDecimal(effectiveCredit, defaultCreditAmount, 2) > 0
            ) {
                creditError = `拟冲减金额不能超过参考合计 ${formatCurrencyFixed(
                    defaultCreditAmount,
                    {
                        maxScale: 2,
                        minimumFractionDigits: 2,
                        maximumFractionDigits: 2,
                    },
                )}`
            }
        } catch {
            creditError = "金额格式不正确，最多保留 2 位小数"
        }
    }

    const isAdjusted = Boolean(
        defaultCreditAmount &&
        effectiveCredit &&
        !creditError &&
        compareDecimal(effectiveCredit, defaultCreditAmount, 2) !== 0,
    )

    const trimmedReason = adjustmentReason.trim()
    let reasonError: string | undefined
    if (isAdjusted && !trimmedReason) {
        reasonError = "微调金额与原单价参考合计不一致，请填写调整说明"
    } else if (trimmedReason.length > 500) {
        reasonError = "金额调整说明不能超过 500 字"
    }

    return {
        effectiveCredit,
        isAdjusted,
        creditError,
        reasonError,
    }
}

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
        if (fact.sourcePurchaseResolutionError) return false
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
    onBatchCreated,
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
    onBatchCreated?: (result: BatchCreateSalesReturnCasesResult) => void
}) {
    const createMutation = useCreateSalesReturnCaseMutation()
    const batchMutation = useCreateSalesReturnCasesBatchMutation()
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const [uploading, setUploading] = useState(false)
    const [autoPickedForOpen, setAutoPickedForOpen] = useState(false)
    const [creditAmountOverride, setCreditAmountOverride] = useState<
        string | null
    >(null)
    const [groupCreditOverrides, setGroupCreditOverrides] = useState<
        Record<string, string>
    >({})
    const [groupAdjustmentReasons, setGroupAdjustmentReasons] = useState<
        Record<string, string>
    >({})
    const [batchResult, setBatchResult] =
        useState<BatchCreateSalesReturnCasesResult | null>(null)
    const submitModeRef = useRef<"draft" | "submit">("submit")
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<PendingCreateAttempt | null>(null)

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
        const initialFacts =
            initialFact && !initialFact.sourcePurchaseResolutionError
                ? [initialFact]
                : []
        const initialRoute = defaultReturnRouteFor(
            initialCaseType,
            initialMode,
            initialFacts,
        )
        const initialQty =
            initialFact && !initialFact.sourcePurchaseResolutionError
                ? formatQty(availableQuantity(initialFact, initialCaseType))
                : ""
        return {
            caseType: initialCaseType,
            resolutionMode: initialMode,
            returnRoute: initialRoute,
            selectedFactIds:
                initialFact && !initialFact.sourcePurchaseResolutionError
                    ? [initialFact.fulfillmentLineId]
                    : [],
            quantities:
                initialFact && !initialFact.sourcePurchaseResolutionError
                    ? { [initialFact.fulfillmentLineId]: initialQty }
                    : ({} as Record<string, string>),
            reason: "",
            amountAdjustmentReason: "",
            evidenceFiles: [] as File[],
        }
    }, [effectiveAcceptanceId, initialAcceptanceItem, initialFact])

    const busy =
        uploading || createMutation.isPending || batchMutation.isPending

    const finalizeBatchSuccess = useCallback(
        (result: BatchCreateSalesReturnCasesResult) => {
            if (result.cases.length >= 2) {
                const returnNos = result.cases
                    .map((item) => item.returnNo)
                    .join("、")
                toast.add({
                    type: "success",
                    title: `已自动拆分为 ${result.cases.length} 张售后处理单`,
                    description: `已生成处理单号：${returnNos}。`,
                })
                onBatchCreated?.(result)
                setBatchResult(result)
                return
            }
            if (result.cases.length === 1) {
                onCreated?.(result.cases[0])
            }
            onOpenChange(false)
        },
        [onBatchCreated, onCreated, onOpenChange],
    )

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (busy || (!canSubmit && submitModeRef.current === "submit"))
                return
            setErrorMessage(null)

            const slot = `sales-return-create:${order.id}`

            if (attemptRef.current) {
                try {
                    if (attemptRef.current.kind === "batch") {
                        const createdBatch = await batchMutation.mutateAsync(
                            attemptRef.current.payload,
                        )
                        ledgerRef.current.settle(slot, "succeeded")
                        attemptRef.current = null
                        setOutcomeUnknown(false)
                        finalizeBatchSuccess(createdBatch)
                    } else {
                        const created = await createMutation.mutateAsync(
                            attemptRef.current.payload,
                        )
                        ledgerRef.current.settle(slot, "succeeded")
                        attemptRef.current = null
                        setOutcomeUnknown(false)
                        onCreated?.(created)
                        onOpenChange(false)
                    }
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
                        !batch.sourcePurchaseResolutionError &&
                        isPositiveQty(availableQuantity(batch, caseType)),
                    ),
                )
            if (chosenFacts.length === 0) {
                setErrorMessage("请至少勾选一条可处理的原交付批次。")
                return
            }

            const allowedRoutes = allowedReturnRoutesFor(caseType, chosenFacts)
            const effectiveRoute = allowedRoutes.includes(returnRoute)
                ? returnRoute
                : defaultReturnRouteFor(caseType, resolutionMode, chosenFacts)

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
            }

            const reasonError = validateReasonText(reason)
            if (reasonError) {
                setErrorMessage(reasonError)
                return
            }

            const submittedGroups = groupReturnFacts(
                chosenFacts,
                quantities,
                order.lineItems,
            )

            if (submittedGroups.length >= 2) {
                const groupPayloads: BatchCreateSalesReturnCasesInput["groups"] =
                    []
                for (const group of submittedGroups) {
                    let creditAmountToSend: string | undefined
                    let amountReasonToSend: string | undefined
                    if (resolutionMode === "return_refund") {
                        const override = groupCreditOverrides[group.groupKey]
                        const groupReason =
                            groupAdjustmentReasons[group.groupKey] ?? ""
                        const validation = validateCreditAdjustment(
                            override !== undefined
                                ? override
                                : group.defaultCreditAmount,
                            group.defaultCreditAmount,
                            groupReason,
                        )
                        if (validation.creditError) {
                            setErrorMessage(
                                `${formatFactSourceSummary(group)}：${validation.creditError}。`,
                            )
                            return
                        }
                        if (validation.reasonError) {
                            setErrorMessage(
                                `${formatFactSourceSummary(group)}：${validation.reasonError}。`,
                            )
                            return
                        }
                        creditAmountToSend = validation.effectiveCredit
                        amountReasonToSend = groupReason.trim() || undefined
                    }
                    groupPayloads.push({
                        sourcePurchaseOrderId: group.sourcePurchaseOrderId,
                        returnNo: undefined,
                        creditAmount: creditAmountToSend,
                        amountAdjustmentReason: amountReasonToSend,
                        lines: group.facts.map((fact) => ({
                            salesOrderLineId: fact.salesOrderLineId,
                            sourceFulfillmentFactType: mapFactTypeToBackend(
                                fact.fulfillmentFactType,
                            ),
                            sourceFulfillmentLineId: fact.fulfillmentLineId,
                            sourceDeliveryId: fact.deliveryId,
                            requestedQuantity: (
                                quantities[fact.fulfillmentLineId] ?? ""
                            ).trim(),
                        })),
                    })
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
                        BatchCreateSalesReturnCasesInput,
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
                        groups: groupPayloads,
                    }
                    const identity = ledgerRef.current.acquire(
                        slot,
                        `create-return-batch-${order.id}`,
                        payloadBase,
                    )
                    const requestPayload: BatchCreateSalesReturnCasesInput = {
                        ...identity.payload,
                        idempotencyKey: identity.idempotencyKey,
                    }
                    attemptRef.current = {
                        kind: "batch",
                        payload: requestPayload,
                    }
                    const createdBatch =
                        await batchMutation.mutateAsync(requestPayload)
                    ledgerRef.current.settle(slot, "succeeded")
                    attemptRef.current = null
                    setOutcomeUnknown(false)
                    finalizeBatchSuccess(createdBatch)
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
                                : "批量拆单创建售后处理单失败，请稍后重试。",
                        ),
                    )
                } finally {
                    setUploading(false)
                }
                return
            }

            const payloadLines: CreateSalesReturnCaseInput["lines"] =
                chosenFacts.map((fact) => ({
                    salesOrderLineId: fact.salesOrderLineId,
                    sourceFulfillmentFactType: mapFactTypeToBackend(
                        fact.fulfillmentFactType,
                    ),
                    sourceFulfillmentLineId: fact.fulfillmentLineId,
                    sourceDeliveryId: fact.deliveryId,
                    requestedQuantity: (
                        quantities[fact.fulfillmentLineId] ?? ""
                    ).trim(),
                }))

            let creditAmountToSend: string | undefined
            let amountReasonToSend: string | undefined
            if (resolutionMode === "return_refund") {
                const singleDefaultCredit =
                    submittedGroups[0]?.defaultCreditAmount ?? ""
                const validation = validateCreditAdjustment(
                    creditAmountOverride !== null
                        ? creditAmountOverride
                        : singleDefaultCredit,
                    singleDefaultCredit,
                    amountAdjustmentReason,
                )
                if (validation.creditError) {
                    setErrorMessage(`${validation.creditError}。`)
                    return
                }
                if (validation.reasonError) {
                    setErrorMessage(`${validation.reasonError}。`)
                    return
                }
                creditAmountToSend = validation.effectiveCredit
                amountReasonToSend = amountAdjustmentReason.trim() || undefined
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
                attemptRef.current = {
                    kind: "single",
                    payload: requestPayload,
                }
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
            setGroupCreditOverrides({})
            setGroupAdjustmentReasons({})
            setBatchResult(null)
            submitModeRef.current = "submit"
            setOutcomeUnknown(false)
            attemptRef.current = null
            ledgerRef.current.settle(slot, "failed")
            return
        }
        setErrorMessage(null)
        setCreditAmountOverride(null)
        setGroupCreditOverrides({})
        setGroupAdjustmentReasons({})
        setBatchResult(null)
        submitModeRef.current = "submit"
        setOutcomeUnknown(false)
        attemptRef.current = null
        ledgerRef.current.settle(slot, "failed")
        form.reset(defaults)
    }, [defaults, form, open, order.id])

    // Escape 先交给打开的下拉菜单或凭证预览。
    useEffect(() => {
        if (!open) return
        const onKeyDown = (event: KeyboardEvent) => {
            if (event.key !== "Escape" || event.isComposing || busy) return
            if (!isWorkspaceFrameActive()) return
            if (hasOpenComboboxPopup()) return
            if (
                document
                    .getElementById(`${EVIDENCE_UPLOAD_ID}-preview-close`)
                    ?.closest('[data-slot="dialog-content"][data-open]')
            ) {
                return
            }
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

    // 打开弹窗且未指定单个初始批次时，数据到达后自动预选（来自验收记录则预选对应批次，否则自动选首个可处理类型与批次；溯源异常行自动排除）。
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
                .filter((fact): fact is AcceptanceEligibleFact =>
                    Boolean(fact && !fact.sourcePurchaseResolutionError),
                )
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

        const pickableFacts = facts.filter(
            (fact) => !fact.sourcePurchaseResolutionError,
        )
        const hasForCurrent = pickableFacts.some((fact) =>
            isPositiveQty(availableQuantity(fact, caseType)),
        )
        const nextType = hasForCurrent
            ? caseType
            : (CASE_TYPES.find((candidate) =>
                  pickableFacts.some((fact) =>
                      isPositiveQty(availableQuantity(fact, candidate)),
                  ),
              ) ?? caseType)
        const firstFact = pickableFacts.find((fact) =>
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
    const eligibleFacts = useMemo(
        () => selectable.filter((fact) => !fact.sourcePurchaseResolutionError),
        [selectable],
    )
    const blockedCount = selectable.length - eligibleFacts.length
    const selectedFacts = useMemo(
        () =>
            selectedFactIds
                .map((id) =>
                    eligibleFacts.find((fact) => fact.fulfillmentLineId === id),
                )
                .filter((fact): fact is AcceptanceEligibleFact =>
                    Boolean(fact),
                ),
        [eligibleFacts, selectedFactIds],
    )
    const singleMode = Boolean(initialFact) || selectable.length <= 1
    const primaryFact = selectedFacts[0] ?? eligibleFacts[0]
    const blockedSingleFact = initialFact?.sourcePurchaseResolutionError
        ? initialFact
        : !initialFact &&
            selectable.length === 1 &&
            selectable[0]?.sourcePurchaseResolutionError
          ? selectable[0]
          : undefined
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
        if (batch?.sourcePurchaseResolutionError) return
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
        if (fact.sourcePurchaseResolutionError) return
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
                eligibleFacts.find((item) => item.fulfillmentLineId === factId),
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
        const nextIds = eligibleFacts.map((fact) => fact.fulfillmentLineId)
        const nextQuantities = { ...quantities }
        for (const fact of eligibleFacts) {
            if (!nextQuantities[fact.fulfillmentLineId]) {
                nextQuantities[fact.fulfillmentLineId] = formatQty(
                    availableQuantity(fact, caseType),
                )
            }
        }
        form.setFieldValue("selectedFactIds", nextIds)
        form.setFieldValue("quantities", nextQuantities)
        reconcileRoute(caseType, resolutionMode, eligibleFacts, returnRoute)
    }

    const handleCaseTypeChange = (next: SalesReturnCaseType) => {
        const nextMode = defaultResolutionModeFor(next)
        const nextSelectable = facts.filter(
            (fact) =>
                !fact.sourcePurchaseResolutionError &&
                isPositiveQty(availableQuantity(fact, next)),
        )
        const keptFacts = selectedFacts.filter(
            (fact) =>
                !fact.sourcePurchaseResolutionError &&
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

    const splitGroups = useMemo(
        () => groupReturnFacts(selectedFacts, quantities, order.lineItems),
        [order.lineItems, quantities, selectedFacts],
    )
    const isMultiGroup = splitGroups.length >= 2
    const singleGroup = splitGroups.length === 1 ? splitGroups[0] : undefined
    const defaultCreditAmount =
        resolutionMode === "return_refund"
            ? (singleGroup?.defaultCreditAmount ?? "")
            : ""

    const singleCreditValidation = useMemo(() => {
        if (resolutionMode !== "return_refund" || isMultiGroup) {
            return {
                effectiveCredit: "",
                isAdjusted: false,
            } satisfies CreditAdjustmentValidation
        }
        return validateCreditAdjustment(
            creditAmountOverride !== null
                ? creditAmountOverride
                : defaultCreditAmount,
            defaultCreditAmount,
            amountAdjustmentReason,
        )
    }, [
        amountAdjustmentReason,
        creditAmountOverride,
        defaultCreditAmount,
        isMultiGroup,
        resolutionMode,
    ])

    const creditAmountError = singleCreditValidation.creditError
    const isCreditAdjusted = singleCreditValidation.isAdjusted
    const amountAdjustmentReasonError = singleCreditValidation.reasonError

    const groupValidations = useMemo(() => {
        const map = new Map<string, CreditAdjustmentValidation>()
        if (resolutionMode !== "return_refund" || !isMultiGroup) return map
        for (const group of splitGroups) {
            const override = groupCreditOverrides[group.groupKey]
            const groupReason = groupAdjustmentReasons[group.groupKey] ?? ""
            map.set(
                group.groupKey,
                validateCreditAdjustment(
                    override !== undefined
                        ? override
                        : group.defaultCreditAmount,
                    group.defaultCreditAmount,
                    groupReason,
                ),
            )
        }
        return map
    }, [
        groupAdjustmentReasons,
        groupCreditOverrides,
        isMultiGroup,
        resolutionMode,
        splitGroups,
    ])

    const hasGroupValidationErrors = useMemo(() => {
        if (!isMultiGroup || resolutionMode !== "return_refund") return false
        for (const validation of groupValidations.values()) {
            if (validation.creditError || validation.reasonError) return true
        }
        return false
    }, [groupValidations, isMultiGroup, resolutionMode])

    const hasCreditErrors = isMultiGroup
        ? hasGroupValidationErrors
        : Boolean(creditAmountError) || Boolean(amountAdjustmentReasonError)

    const primaryQuantityError = primaryFact
        ? lineErrors.get(primaryFact.fulfillmentLineId)
        : undefined
    const liveReasonError =
        reason.length > 0 ? validateReasonText(reason) : undefined
    const locked = busy || outcomeUnknown
    const allSelected =
        eligibleFacts.length > 0 &&
        selectedFacts.length === eligibleFacts.length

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
                {batchResult ? (
                    <>
                        <DialogHeader>
                            <DialogTitle>
                                已自动拆分为 {batchResult.cases.length}{" "}
                                张售后处理单
                            </DialogTitle>
                            <DialogDescription>
                                系统已按原采购来源自动拆分并生成以下售后单，可点击任一处理单前往售后工作台查看详情。
                            </DialogDescription>
                        </DialogHeader>
                        <DialogBody>
                            <div className="space-y-3">
                                <Alert variant="success">
                                    <CircleCheckIcon aria-hidden="true" />
                                    <AlertTitle>
                                        {submitModeRef.current === "submit"
                                            ? "拆单并提交审批成功"
                                            : "拆单草稿保存成功"}
                                    </AlertTitle>
                                    <AlertDescription>
                                        本次共生成 {batchResult.cases.length}{" "}
                                        张售后处理单
                                        {batchResult.applicationBatchId
                                            ? `（关联批次 ${batchResult.applicationBatchId}）`
                                            : ""}
                                        ，可在下方逐一查看或跳转。
                                    </AlertDescription>
                                </Alert>

                                <ul
                                    id="sales-return-create-batch-result-list"
                                    className="space-y-2"
                                >
                                    {batchResult.cases.map((createdCase) => {
                                        const caseSeg = toAutomationIdSegment(
                                            createdCase.id,
                                        )
                                        const creditLabel =
                                            createdCase.resolutionMode ===
                                                "return_refund" &&
                                            createdCase.creditAmount
                                                ? formatCurrencyFixed(
                                                      createdCase.creditAmount,
                                                      {
                                                          maxScale: 2,
                                                          minimumFractionDigits: 2,
                                                          maximumFractionDigits: 2,
                                                      },
                                                  )
                                                : null
                                        return (
                                            <li
                                                key={createdCase.id}
                                                id={`sales-return-create-batch-result-item-${caseSeg}`}
                                                className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-card px-3.5 py-2.5"
                                            >
                                                <div className="min-w-0 space-y-1">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <span className="num text-body-compact font-semibold text-foreground">
                                                            {
                                                                createdCase.returnNo
                                                            }
                                                        </span>
                                                        <BusinessStatusBadge
                                                            tone={
                                                                createdCase.statusTone
                                                            }
                                                            label={
                                                                createdCase.statusLabel
                                                            }
                                                        />
                                                    </div>
                                                    <div className="text-xs text-muted-foreground">
                                                        {formatFactSourceSummary(
                                                            createdCase,
                                                        )}
                                                        {creditLabel
                                                            ? ` · 拟红字冲减 ${creditLabel}`
                                                            : ""}
                                                    </div>
                                                </div>
                                                <Link
                                                    id={`sales-return-create-batch-result-link-${caseSeg}`}
                                                    href={`/sales/returns?tab=sales&q=${encodeURIComponent(createdCase.returnNo)}`}
                                                    onClick={() =>
                                                        onOpenChange(false)
                                                    }
                                                    className="inline-flex items-center gap-1 rounded-md border border-border px-2.5 py-1 text-xs font-medium text-primary transition-colors hover:bg-muted"
                                                >
                                                    查看处理单
                                                    <ArrowUpRightIcon
                                                        aria-hidden="true"
                                                        className="size-3.5"
                                                    />
                                                </Link>
                                            </li>
                                        )
                                    })}
                                </ul>
                            </div>
                        </DialogBody>
                        <DialogFooter>
                            <Button
                                id="sales-return-create-batch-result-close"
                                type="button"
                                size="sm"
                                onClick={() => onOpenChange(false)}
                            >
                                完成并关闭
                            </Button>
                        </DialogFooter>
                    </>
                ) : (
                    <>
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
                                                acceptanceLabel ||
                                                effectiveAcceptanceId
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
                                                options={allowedModes.map(
                                                    (value) => ({
                                                        value,
                                                        label: SALES_RETURN_RESOLUTION_MODE_LABEL[
                                                            value
                                                        ],
                                                    }),
                                                )}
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
                                        <div className="space-y-2">
                                            <ReadOnlyField
                                                id="sales-return-create-batch"
                                                label="原交付批次"
                                                lockedLabel="已选批次"
                                                value={`${initialFact.itemSnapshot} · ${visibleFulfillmentLabel(initialFact)}`}
                                            />
                                            {initialFact.sourcePurchaseResolutionError ? (
                                                <Alert
                                                    id="sales-return-create-blocked-fact-alert"
                                                    variant="destructive"
                                                    role="alert"
                                                >
                                                    <CircleAlertIcon aria-hidden="true" />
                                                    <AlertTitle>
                                                        原采购来源校验失败
                                                    </AlertTitle>
                                                    <AlertDescription>
                                                        {
                                                            initialFact.sourcePurchaseResolutionError
                                                        }
                                                    </AlertDescription>
                                                </Alert>
                                            ) : null}
                                        </div>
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
                                                    locked ||
                                                    batchQuery.isPending ||
                                                    eligibleFacts.length === 0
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
                                                options={eligibleFacts.map(
                                                    (fact) => ({
                                                        value: fact.fulfillmentLineId,
                                                        label: `${fact.itemSnapshot} · ${visibleFulfillmentLabel(fact)}`,
                                                    }),
                                                )}
                                                onValueChange={(value) =>
                                                    setSingleBatch(
                                                        eligibleFacts.find(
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
                                            ) : blockedSingleFact?.sourcePurchaseResolutionError ? (
                                                <Alert
                                                    id="sales-return-create-blocked-fact-alert"
                                                    variant="destructive"
                                                    role="alert"
                                                >
                                                    <CircleAlertIcon aria-hidden="true" />
                                                    <AlertTitle>
                                                        原采购来源校验失败，暂不可发起售后
                                                    </AlertTitle>
                                                    <AlertDescription>
                                                        {
                                                            blockedSingleFact.sourcePurchaseResolutionError
                                                        }
                                                    </AlertDescription>
                                                </Alert>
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
                                                    已选 {
                                                        selectedFacts.length
                                                    }{" "}
                                                    / {eligibleFacts.length} 批
                                                    {blockedCount > 0
                                                        ? `（另有 ${blockedCount} 批来源异常不可选）`
                                                        : ""}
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
                                                                    disabled={
                                                                        locked ||
                                                                        eligibleFacts.length ===
                                                                            0
                                                                    }
                                                                    checked={
                                                                        allSelected
                                                                    }
                                                                    onChange={(
                                                                        event,
                                                                    ) =>
                                                                        toggleAllBatches(
                                                                            event
                                                                                .target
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
                                                                const resolutionError =
                                                                    fact.sourcePurchaseResolutionError
                                                                const checked =
                                                                    !resolutionError &&
                                                                    selectedFactIds.includes(
                                                                        factId,
                                                                    )
                                                                const cap =
                                                                    availableQuantity(
                                                                        fact,
                                                                        caseType,
                                                                    )
                                                                const unit =
                                                                    unitForFact(
                                                                        fact,
                                                                    )
                                                                const qtyErr =
                                                                    checked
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
                                                                        index ===
                                                                            0)
                                                                return (
                                                                    <TableRow
                                                                        key={
                                                                            factId
                                                                        }
                                                                    >
                                                                        <TableCell className="align-top">
                                                                            <NativeCheckbox
                                                                                id={`sales-return-create-line-toggle-${seg}`}
                                                                                aria-label={`选择 ${fact.itemSnapshot}`}
                                                                                disabled={
                                                                                    locked ||
                                                                                    Boolean(
                                                                                        resolutionError,
                                                                                    )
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
                                                                            {resolutionError ? (
                                                                                <div
                                                                                    id={`sales-return-create-line-error-${seg}`}
                                                                                    className="mt-1.5 flex flex-wrap items-center gap-1.5 text-xs text-destructive"
                                                                                >
                                                                                    <BusinessStatusBadge
                                                                                        tone="destructive"
                                                                                        label="不可选择"
                                                                                    />
                                                                                    <span>
                                                                                        {
                                                                                            resolutionError
                                                                                        }
                                                                                    </span>
                                                                                </div>
                                                                            ) : (
                                                                                <div className="mt-1 flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
                                                                                    <span>
                                                                                        {formatFactSourceSummary(
                                                                                            fact,
                                                                                        )}
                                                                                    </span>
                                                                                    {fact.sourcePurchaseOrderId &&
                                                                                    !fact.sourceProcurementOwnerUserId ? (
                                                                                        <BusinessStatusBadge
                                                                                            tone="warning"
                                                                                            label="缺少采购负责人"
                                                                                        />
                                                                                    ) : null}
                                                                                </div>
                                                                            )}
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
                                                                                        !checked ||
                                                                                        Boolean(
                                                                                            resolutionError,
                                                                                        )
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
                                                可同时勾选多条原交付批次；不同原采购单或自有库存混选时，系统按采购单自动拆分并分别走对应采购审批。
                                            </FieldDescription>
                                        </div>
                                    )}

                                    {singleGroup ? (
                                        <div
                                            id="sales-return-create-single-source-hint"
                                            className="space-y-2"
                                        >
                                            {singleGroup.sourcePurchaseOrderId ? (
                                                <>
                                                    <div className="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-surface-sunken px-3 py-2 text-xs text-foreground">
                                                        <Badge variant="outline">
                                                            采购单{" "}
                                                            {singleGroup.sourcePurchaseOrderNo ||
                                                                "待补充单号"}
                                                        </Badge>
                                                        {singleGroup.sourceSupplierName ? (
                                                            <span className="text-muted-foreground">
                                                                供应商：
                                                                {
                                                                    singleGroup.sourceSupplierName
                                                                }
                                                            </span>
                                                        ) : null}
                                                        <span className="text-muted-foreground">
                                                            预计采购审批人：
                                                            <strong className="font-medium text-foreground">
                                                                {singleGroup.sourceProcurementOwnerName ||
                                                                    "未指派"}
                                                            </strong>
                                                        </span>
                                                    </div>
                                                    {!singleGroup.sourceProcurementOwnerUserId ? (
                                                        <Alert
                                                            id="sales-return-create-single-owner-warning"
                                                            variant="warning"
                                                            role="alert"
                                                        >
                                                            <TriangleAlertIcon aria-hidden="true" />
                                                            <AlertTitle>
                                                                来源采购单尚未维护采购负责人
                                                            </AlertTitle>
                                                            <AlertDescription>
                                                                采购单{" "}
                                                                {singleGroup.sourcePurchaseOrderNo ||
                                                                    ""}{" "}
                                                                当前未指派采购负责人；若审批流需要按原采购负责人审批，提交审批将被拒绝，请先在采购单维护负责人。
                                                            </AlertDescription>
                                                        </Alert>
                                                    ) : null}
                                                </>
                                            ) : (
                                                <div className="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-surface-sunken px-3 py-2 text-xs text-muted-foreground">
                                                    <Badge variant="secondary">
                                                        公司自有库存
                                                    </Badge>
                                                    <span>
                                                        公司自有库存 ·
                                                        将按审批流程配置跳过或转交兜底审批人
                                                    </span>
                                                </div>
                                            )}
                                        </div>
                                    ) : null}

                                    {isMultiGroup ? (
                                        <div
                                            id="sales-return-create-split-preview"
                                            className="space-y-3 rounded-lg border border-border bg-surface-sunken p-3"
                                        >
                                            <div className="flex flex-wrap items-center justify-between gap-2">
                                                <div className="flex items-center gap-2">
                                                    <BusinessStatusBadge
                                                        tone="info"
                                                        label={`将自动拆分为 ${splitGroups.length} 张售后审批单`}
                                                    />
                                                </div>
                                                <span className="text-xs text-muted-foreground">
                                                    按原采购单号升序排列，自有库存排在最后
                                                </span>
                                            </div>

                                            <div className="space-y-3">
                                                {splitGroups.map(
                                                    (group, groupIndex) => {
                                                        const groupSeg =
                                                            toAutomationIdSegment(
                                                                group.groupKey,
                                                            )
                                                        const validation =
                                                            groupValidations.get(
                                                                group.groupKey,
                                                            )
                                                        const groupCreditOverride =
                                                            groupCreditOverrides[
                                                                group.groupKey
                                                            ]
                                                        const groupReason =
                                                            groupAdjustmentReasons[
                                                                group.groupKey
                                                            ] ?? ""
                                                        const creditInputId = `sales-return-create-group-credit-${groupSeg}`
                                                        const creditDescId = `sales-return-create-group-credit-desc-${groupSeg}`
                                                        const creditErrorId = `sales-return-create-group-credit-error-${groupSeg}`
                                                        const reasonInputId = `sales-return-create-group-amount-reason-${groupSeg}`
                                                        const hasOwnStock =
                                                            group.sourcePurchaseOrderId ===
                                                            null
                                                        return (
                                                            <div
                                                                key={
                                                                    group.groupKey
                                                                }
                                                                id={`sales-return-create-group-${groupSeg}`}
                                                                className="space-y-3 rounded-lg border border-border bg-card p-3"
                                                            >
                                                                <div className="flex flex-wrap items-start justify-between gap-2">
                                                                    <div className="flex flex-wrap items-center gap-2">
                                                                        <Badge variant="outline">
                                                                            拆分单{" "}
                                                                            {groupIndex +
                                                                                1}
                                                                        </Badge>
                                                                        <span className="text-xs font-medium text-foreground">
                                                                            {hasOwnStock
                                                                                ? "公司自有库存 · 无关联原采购单（按流程配置跳过/兜底）"
                                                                                : `采购单 ${group.sourcePurchaseOrderNo || "待补充单号"}${group.sourceSupplierName ? ` · ${group.sourceSupplierName}` : ""} · 采购审批人：${group.sourceProcurementOwnerName || "未指派"}`}
                                                                        </span>
                                                                    </div>
                                                                    {group.defaultCreditAmount ? (
                                                                        <span className="num text-xs text-muted-foreground">
                                                                            参考合计：
                                                                            <strong className="font-medium text-foreground">
                                                                                {formatCurrencyFixed(
                                                                                    group.defaultCreditAmount,
                                                                                    {
                                                                                        maxScale: 2,
                                                                                        minimumFractionDigits: 2,
                                                                                        maximumFractionDigits: 2,
                                                                                    },
                                                                                )}
                                                                            </strong>
                                                                        </span>
                                                                    ) : null}
                                                                </div>

                                                                {!hasOwnStock &&
                                                                !group.sourceProcurementOwnerUserId ? (
                                                                    <Alert
                                                                        id={`sales-return-create-group-owner-warning-${groupSeg}`}
                                                                        variant="warning"
                                                                        role="alert"
                                                                    >
                                                                        <TriangleAlertIcon aria-hidden="true" />
                                                                        <AlertTitle>
                                                                            该采购单未指派采购负责人
                                                                        </AlertTitle>
                                                                        <AlertDescription>
                                                                            请先在采购单{" "}
                                                                            {group.sourcePurchaseOrderNo ||
                                                                                ""}{" "}
                                                                            维护采购负责人，否则送审可能被拒绝。
                                                                        </AlertDescription>
                                                                    </Alert>
                                                                ) : null}

                                                                <ul className="space-y-1 rounded-md bg-surface-sunken px-3 py-2 text-xs">
                                                                    {group.facts.map(
                                                                        (
                                                                            fact,
                                                                        ) => {
                                                                            const qtyRaw =
                                                                                (
                                                                                    quantities[
                                                                                        fact
                                                                                            .fulfillmentLineId
                                                                                    ] ??
                                                                                    ""
                                                                                ).trim()
                                                                            const lineRefGross =
                                                                                computeFactLineReferenceGross(
                                                                                    fact,
                                                                                    qtyRaw,
                                                                                    order.lineItems,
                                                                                )
                                                                            return (
                                                                                <li
                                                                                    key={
                                                                                        fact.fulfillmentLineId
                                                                                    }
                                                                                    className="flex flex-wrap items-center justify-between gap-2"
                                                                                >
                                                                                    <span className="min-w-0 text-foreground">
                                                                                        {
                                                                                            fact.itemSnapshot
                                                                                        }
                                                                                        <span className="ml-1.5 text-muted-foreground">
                                                                                            （
                                                                                            {visibleFulfillmentLabel(
                                                                                                fact,
                                                                                            )}
                                                                                            ）
                                                                                        </span>
                                                                                    </span>
                                                                                    <span className="num shrink-0 text-muted-foreground">
                                                                                        {qtyRaw
                                                                                            ? qtyWithUnit(
                                                                                                  qtyRaw,
                                                                                                  unitForFact(
                                                                                                      fact,
                                                                                                  ),
                                                                                              )
                                                                                            : "待填数量"}
                                                                                        {lineRefGross
                                                                                            ? ` · ${formatCurrencyFixed(
                                                                                                  lineRefGross,
                                                                                                  {
                                                                                                      maxScale: 2,
                                                                                                      minimumFractionDigits: 2,
                                                                                                      maximumFractionDigits: 2,
                                                                                                  },
                                                                                              )}`
                                                                                            : ""}
                                                                                    </span>
                                                                                </li>
                                                                            )
                                                                        },
                                                                    )}
                                                                </ul>

                                                                {resolutionMode ===
                                                                "return_refund" ? (
                                                                    <div className="grid grid-cols-1 gap-3 @sm:grid-cols-2">
                                                                        <Field
                                                                            data-invalid={
                                                                                validation?.creditError
                                                                                    ? "true"
                                                                                    : undefined
                                                                            }
                                                                        >
                                                                            <div className="flex items-center justify-between gap-2">
                                                                                <FieldLabel
                                                                                    htmlFor={
                                                                                        creditInputId
                                                                                    }
                                                                                >
                                                                                    本组拟红字冲减含税金额
                                                                                    <RequiredMark />
                                                                                </FieldLabel>
                                                                                {groupCreditOverride !==
                                                                                    undefined &&
                                                                                group.defaultCreditAmount ? (
                                                                                    <Button
                                                                                        id={`sales-return-create-group-reset-credit-${groupSeg}`}
                                                                                        type="button"
                                                                                        size="xs"
                                                                                        variant="ghost"
                                                                                        disabled={
                                                                                            locked
                                                                                        }
                                                                                        onClick={() =>
                                                                                            setGroupCreditOverrides(
                                                                                                (
                                                                                                    prev,
                                                                                                ) => {
                                                                                                    const next =
                                                                                                        {
                                                                                                            ...prev,
                                                                                                        }
                                                                                                    delete next[
                                                                                                        group
                                                                                                            .groupKey
                                                                                                    ]
                                                                                                    return next
                                                                                                },
                                                                                            )
                                                                                        }
                                                                                    >
                                                                                        恢复参考金额
                                                                                    </Button>
                                                                                ) : null}
                                                                            </div>
                                                                            <Input
                                                                                id={
                                                                                    creditInputId
                                                                                }
                                                                                className="num bg-card text-right"
                                                                                inputMode="decimal"
                                                                                disabled={
                                                                                    locked
                                                                                }
                                                                                value={
                                                                                    groupCreditOverride ??
                                                                                    group.defaultCreditAmount
                                                                                }
                                                                                aria-invalid={
                                                                                    Boolean(
                                                                                        validation?.creditError,
                                                                                    ) ||
                                                                                    undefined
                                                                                }
                                                                                aria-describedby={
                                                                                    validation?.creditError
                                                                                        ? creditErrorId
                                                                                        : group.defaultCreditAmount
                                                                                          ? creditDescId
                                                                                          : undefined
                                                                                }
                                                                                onChange={(
                                                                                    event,
                                                                                ) => {
                                                                                    const nextValue =
                                                                                        event
                                                                                            .target
                                                                                            .value
                                                                                    setGroupCreditOverrides(
                                                                                        (
                                                                                            prev,
                                                                                        ) => ({
                                                                                            ...prev,
                                                                                            [group.groupKey]:
                                                                                                nextValue,
                                                                                        }),
                                                                                    )
                                                                                }}
                                                                            />
                                                                            {validation?.creditError ? (
                                                                                <FieldError
                                                                                    id={
                                                                                        creditErrorId
                                                                                    }
                                                                                >
                                                                                    {
                                                                                        validation.creditError
                                                                                    }
                                                                                </FieldError>
                                                                            ) : group.defaultCreditAmount ? (
                                                                                <FieldDescription
                                                                                    id={
                                                                                        creditDescId
                                                                                    }
                                                                                    className="num"
                                                                                >
                                                                                    本组参考含税合计：
                                                                                    {formatCurrencyFixed(
                                                                                        group.defaultCreditAmount,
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
                                                                            id={
                                                                                reasonInputId
                                                                            }
                                                                            mode="chars"
                                                                            max={
                                                                                500
                                                                            }
                                                                            label={
                                                                                validation?.isAdjusted
                                                                                    ? "本组金额调整说明"
                                                                                    : "本组金额调整说明（微调金额时必填）"
                                                                            }
                                                                            required={Boolean(
                                                                                validation?.isAdjusted,
                                                                            )}
                                                                            rows={
                                                                                2
                                                                            }
                                                                            disabled={
                                                                                locked
                                                                            }
                                                                            textareaClassName="bg-card"
                                                                            value={
                                                                                groupReason
                                                                            }
                                                                            error={
                                                                                validation?.reasonError
                                                                            }
                                                                            onChange={(
                                                                                next,
                                                                            ) =>
                                                                                setGroupAdjustmentReasons(
                                                                                    (
                                                                                        prev,
                                                                                    ) => ({
                                                                                        ...prev,
                                                                                        [group.groupKey]:
                                                                                            next,
                                                                                    }),
                                                                                )
                                                                            }
                                                                            placeholder="如本组需折让或扣费调整，请说明原因"
                                                                        />
                                                                    </div>
                                                                ) : null}
                                                            </div>
                                                        )
                                                    },
                                                )}
                                            </div>
                                        </div>
                                    ) : null}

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
                                                    allowedRoutes.includes(
                                                        returnRoute,
                                                    )
                                                        ? returnRoute
                                                        : (allowedRoutes[0] ??
                                                          null)
                                                }
                                                options={allowedRoutes.map(
                                                    (value) => ({
                                                        value,
                                                        label: SALES_RETURN_ROUTE_LABEL[
                                                            value
                                                        ],
                                                    }),
                                                )}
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
                                                    disabled={
                                                        locked || !primaryFact
                                                    }
                                                    aria-invalid={
                                                        Boolean(
                                                            primaryQuantityError,
                                                        ) || undefined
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
                                                                    event.target
                                                                        .value,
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
                                                            value={
                                                                primaryMaxCap
                                                            }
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
                                                        field.handleChange(
                                                            value,
                                                        )
                                                    }
                                                    placeholder="说明客户反馈的短少数量、破损或拒收详情"
                                                />
                                            )
                                        }}
                                    </form.Field>

                                    {resolutionMode === "return_refund" &&
                                    !isMultiGroup ? (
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
                                                    {creditAmountOverride !==
                                                        null &&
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
                                                        Boolean(
                                                            creditAmountError,
                                                        ) || undefined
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
                                                        required={
                                                            isCreditAdjusted
                                                        }
                                                        rows={2}
                                                        disabled={locked}
                                                        textareaClassName="bg-card"
                                                        value={
                                                            field.state.value
                                                        }
                                                        error={
                                                            amountAdjustmentReasonError
                                                        }
                                                        onBlur={
                                                            field.handleBlur
                                                        }
                                                        onChange={(next) =>
                                                            field.handleChange(
                                                                next,
                                                            )
                                                        }
                                                        placeholder="如因折让、扣费等微调冲减金额，请说明依据"
                                                    />
                                                )}
                                            </form.Field>
                                        </div>
                                    ) : null}

                                    <Field>
                                        <FieldLabel
                                            htmlFor={`${EVIDENCE_UPLOAD_ID}-input`}
                                        >
                                            异常凭证（选填）
                                        </FieldLabel>
                                        <FileUpload
                                            idPrefix={EVIDENCE_UPLOAD_ID}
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
                                                        const merged =
                                                            mergeSelectedFiles(
                                                                prev,
                                                                files,
                                                            )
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
                                                        removeSelectedFile(
                                                            prev,
                                                            file,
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
                                            busy &&
                                            submitModeRef.current === "draft"
                                        }
                                        disabled={
                                            busy ||
                                            selectedFacts.length === 0 ||
                                            lineErrors.size > 0 ||
                                            !reason.trim() ||
                                            Boolean(liveReasonError) ||
                                            hasCreditErrors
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
                                                submitModeRef.current ===
                                                    "submit")
                                        }
                                        disabled={
                                            busy ||
                                            (!outcomeUnknown &&
                                                (selectedFacts.length === 0 ||
                                                    lineErrors.size > 0 ||
                                                    !reason.trim() ||
                                                    Boolean(liveReasonError) ||
                                                    hasCreditErrors))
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
                                              : isMultiGroup
                                                ? `拆分并提交（${splitGroups.length} 张）`
                                                : "保存并提交审批"}
                                    </LoadingButton>
                                ) : null}
                            </DialogFooter>
                        </form>
                    </>
                )}
            </DialogContent>
        </Dialog>
    )
}
