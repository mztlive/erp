"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import { useStore } from "@tanstack/react-form"
import { useQuery } from "@tanstack/react-query"
import {
    ArrowUpRightIcon,
    CheckIcon,
    CircleAlertIcon,
    CopyIcon,
    TriangleAlertIcon,
} from "lucide-react"
import { z } from "zod"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailFormGrid,
    DetailInlineTable,
    FormalActionConfirmDialog,
    MoneyValue,
    OptionCombobox,
    QuickPreviewSheet,
    ReasonTextareaField,
    TableEmptyCell,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    detailWorkspaceStyles,
    type ComboboxOption,
} from "@/components/business"
import { toFieldErrors, useAppForm } from "@/components/form"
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
import { Input } from "@/components/ui/input"
import { LoadingButton } from "@/components/ui/loading-button"
import { RequiredMark } from "@/components/ui/required-mark"
import { Skeleton } from "@/components/ui/skeleton"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import { DocumentApprovalArea } from "@/features/approval-workflow/components/document-approval-area"
import { financialDocumentApprovalPhase } from "@/features/approval-workflow/financial-document"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { WarehouseSearchCombobox } from "@/features/entity-selectors/components/warehouse-search-combobox"
import {
    useCancelPurchaseReturnOrderApprovalMutation,
    useCompletePurchaseReturnOrderMutation,
    useCreatePurchaseReturnOrderMutation,
    useOutboundPurchaseReturnOrderMutation,
    usePurchaseReturnOrderQuery,
    usePurchaseReturnOrdersQuery,
    usePurchaseReturnOrdersQueueQuery,
    useSubmitPurchaseReturnOrderMutation,
    useUpdatePurchaseReturnOrderDraftMutation,
    useVoidPurchaseReturnOrderMutation,
} from "@/features/purchase-orders/hooks/use-purchase-return-orders-query"
import type {
    CancelPurchaseReturnOrderApprovalInput,
    SubmitPurchaseReturnOrderInput,
    UpdatePurchaseReturnOrderDraftInput,
} from "@/features/purchase-orders/api/purchase-return-orders"
import type {
    PurchaseOrderCenterView,
    PurchaseReturnOrderRow,
} from "@/features/purchase-orders/types"
import { listWorkItems } from "@/features/work-items/api"
import { workItemKeys } from "@/features/work-items/queries"
import type { WorkItemDto } from "@/features/work-items/types"
import { apiGet, type Page } from "@/lib/api"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime, unixSecondsToIsoOrEmpty } from "@/lib/datetime"
import {
    clampZeroFixed,
    compactFixed,
    compareDecimal,
    formatCurrencyFixed,
    multiplyFixed,
    parseDecimal,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
} from "@/lib/formal-command"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { buildWorkspaceDetailHref } from "@/lib/workspace-detail-href"
import { PurchaseOrderDetailSection as DetailRecordSection } from "./purchase-order-detail-section"

const NOTE_MAX_LENGTH = 500
const DEFAULT_QUEUE_PAGE_SIZE = 20

type EditablePurchaseReturnMode =
    | "company_warehouse_to_supplier"
    | "no_physical_return"

type LinkedSalesReturnCaseDto = {
    id: string
    return_no: string
    sales_order_id: string
    sales_order_no?: string | null
    customer_name?: string | null
    status: string
}

function summarizeReturnQuantity(row: PurchaseReturnOrderRow): string {
    if (row.lines.length === 0) return "0"
    try {
        return compactFixed(
            sumFixed(
                row.lines.map((line) => line.returnQuantity),
                { maxScale: 6, outputScale: 6 },
            ),
        )
    } catch {
        return String(row.lines.length)
    }
}

function canExecuteOutbound(row: PurchaseReturnOrderRow): boolean {
    return (
        row.returnMode === "company_warehouse_to_supplier" &&
        row.status === "pending_execution"
    )
}

function canCompleteReturn(row: PurchaseReturnOrderRow): boolean {
    return (
        row.returnMode === "company_warehouse_to_supplier" &&
        row.status === "returned" &&
        row.debitPostedAt == null
    )
}

function canVoidReturn(row: PurchaseReturnOrderRow): boolean {
    return (
        row.status === "draft" ||
        row.status === "rejected" ||
        (row.returnMode === "company_warehouse_to_supplier" &&
            row.status === "pending_execution")
    )
}

function isPositiveDecimal(value?: string | null): boolean {
    if (!value) return false
    try {
        return compareDecimal(value, "0", 6) > 0
    } catch {
        return false
    }
}

function hasWarehouseReceipts(order: PurchaseOrderCenterView): boolean {
    if (order.header.fulfillmentResponsibility !== "WAREHOUSE") return false
    if (isPositiveDecimal(order.fulfillmentSummary.inboundQty)) return true
    return (
        order.fulfillmentQuantities?.some((line) =>
            isPositiveDecimal(line.inboundQuantity),
        ) ?? false
    )
}

function computeLineMaxReturnable(
    order: PurchaseOrderCenterView,
    lineId: string,
    orderedQty: string,
    existingReturns: readonly PurchaseReturnOrderRow[],
    returnMode: EditablePurchaseReturnMode = "company_warehouse_to_supplier",
): string {
    let baseBound = orderedQty
    if (returnMode === "company_warehouse_to_supplier") {
        const fulfillmentLine = order.fulfillmentQuantities?.find(
            (item) => item.lineId === lineId,
        )
        if (fulfillmentLine?.inboundQuantity != null) {
            try {
                baseBound =
                    compareDecimal(
                        fulfillmentLine.inboundQuantity,
                        orderedQty,
                        6,
                    ) < 0
                        ? fulfillmentLine.inboundQuantity
                        : orderedQty
            } catch {
                baseBound = orderedQty
            }
        } else if (!isPositiveDecimal(order.fulfillmentSummary.inboundQty)) {
            return "0"
        }
    }

    const priorReturnedQuantities = existingReturns
        .filter((row) => row.status !== "voided" && row.status !== "rejected")
        .flatMap((row) =>
            row.lines
                .filter((line) => line.purchaseOrderRevisionLineId === lineId)
                .map((line) => line.returnQuantity),
        )
    if (priorReturnedQuantities.length === 0) {
        return clampZeroFixed(baseBound, { maxScale: 6, outputScale: 6 })
    }
    try {
        const priorTotal = sumFixed(priorReturnedQuantities, {
            maxScale: 6,
            outputScale: 6,
        })
        return clampZeroFixed(
            subtractFixed(baseBound, priorTotal, {
                maxScale: 6,
                outputScale: 6,
            }),
            { maxScale: 6, outputScale: 6 },
        )
    } catch {
        return clampZeroFixed(baseBound, { maxScale: 6, outputScale: 6 })
    }
}

function firstFieldError(errors: readonly unknown[]): string | undefined {
    return toFieldErrors([...errors]).find((item) => item?.message)?.message
}

function CreatePurchaseReturnOrderDialog({
    open,
    order,
    existingReturns,
    onClose,
    onSucceeded,
}: {
    open: boolean
    order: PurchaseOrderCenterView
    existingReturns: readonly PurchaseReturnOrderRow[]
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useCreatePurchaseReturnOrderMutation()
    const profileQuery = useAccountProfileQuery()
    const canListSalesReturns = hasPermission(
        profileQuery.data?.permissions,
        "sales_return_case:list",
    )
    const [submitError, setSubmitError] = useState<string | null>(null)
    const [debitAmountOverride, setDebitAmountOverride] = useState<
        string | null
    >(null)
    const submitModeRef = useRef<"draft" | "submit">("submit")

    const supportsWarehouseMode =
        order.header.fulfillmentResponsibility === "WAREHOUSE" &&
        hasWarehouseReceipts(order)
    const defaultReturnMode: EditablePurchaseReturnMode = supportsWarehouseMode
        ? "company_warehouse_to_supplier"
        : "no_physical_return"

    const [selectedMode, setSelectedMode] =
        useState<EditablePurchaseReturnMode>(defaultReturnMode)

    const eligibleLines = useMemo(
        () =>
            order.currentContent.lines
                .filter(
                    (line) =>
                        line.lineType === "ITEM_SERVICE" &&
                        Boolean(line.skuId) &&
                        Boolean(line.quantity),
                )
                .map((line) => ({
                    ...line,
                    maxReturnable: computeLineMaxReturnable(
                        order,
                        line.lineId,
                        line.quantity!,
                        existingReturns,
                        selectedMode,
                    ),
                })),
        [order, existingReturns, selectedMode],
    )

    const salesCasesQuery = useQuery({
        queryKey: [
            ...queryKeyRoots.salesReturnCases,
            "purchase-return-create-selector",
            order.header.salesOrderId,
        ],
        queryFn: () =>
            apiGet<Page<LinkedSalesReturnCaseDto>>(
                "/admin/sales-return-cases",
                {
                    sales_order_id: order.header.salesOrderId,
                    page: 1,
                    page_size: 50,
                    sort_by: "created_at",
                    sort_dir: "desc",
                },
            ),
        enabled:
            open && canListSalesReturns && Boolean(order.header.salesOrderId),
        staleTime: 30_000,
    })

    const salesCaseOptions = useMemo<ComboboxOption[]>(() => {
        return (salesCasesQuery.data?.items ?? [])
            .filter((item) => item.status !== "voided")
            .map((item) => {
                const detail = [item.sales_order_no, item.customer_name]
                    .filter(Boolean)
                    .join(" · ")
                return {
                    value: item.id,
                    label: detail
                        ? `${item.return_no} · ${detail}`
                        : item.return_no,
                    keywords: [
                        item.return_no,
                        item.sales_order_no ?? "",
                        item.customer_name ?? "",
                    ]
                        .filter(Boolean)
                        .join(" "),
                }
            })
    }, [salesCasesQuery.data?.items])

    const formSchema = useMemo(
        () =>
            z
                .object({
                    returnMode: z.enum([
                        "company_warehouse_to_supplier",
                        "no_physical_return",
                    ]),
                    warehouseId: z.string(),
                    salesReturnCaseId: z.string(),
                    salesReturnNo: z
                        .string()
                        .max(64, "关联销售售后单号不能超过 64 位"),
                    amountAdjustmentReason: z
                        .string()
                        .max(500, "金额调整说明不能超过 500 字"),
                    supplierConfirmation: z
                        .string()
                        .max(500, "供应商确认凭据不能超过 500 字"),
                    quantities: z.array(
                        z.object({
                            lineId: z.string(),
                            quantity: z.string(),
                        }),
                    ),
                })
                .superRefine((value, ctx) => {
                    if (
                        value.returnMode === "company_warehouse_to_supplier" &&
                        !value.warehouseId.trim()
                    ) {
                        ctx.addIssue({
                            code: "custom",
                            path: ["warehouseId"],
                            message: "请选择退货出库的公司仓库",
                        })
                    }
                    let positiveCount = 0
                    value.quantities.forEach((entry, index) => {
                        const raw = entry.quantity.trim()
                        if (!raw) return
                        const line = eligibleLines[index]
                        if (!line) return
                        try {
                            parseDecimal(raw, { maxScale: 6 })
                        } catch {
                            ctx.addIssue({
                                code: "custom",
                                path: ["quantities", index, "quantity"],
                                message: "数量格式不正确",
                            })
                            return
                        }
                        if (compareDecimal(raw, "0", 6) <= 0) {
                            ctx.addIssue({
                                code: "custom",
                                path: ["quantities", index, "quantity"],
                                message: "退货数量须大于 0",
                            })
                            return
                        }
                        if (compareDecimal(raw, line.maxReturnable, 6) > 0) {
                            ctx.addIssue({
                                code: "custom",
                                path: ["quantities", index, "quantity"],
                                message: `不能超过当前可退上限 ${compactFixed(line.maxReturnable)}`,
                            })
                            return
                        }
                        positiveCount += 1
                    })
                    if (positiveCount === 0) {
                        ctx.addIssue({
                            code: "custom",
                            path: ["quantities"],
                            message:
                                "请至少为一条商品明细填写大于 0 的退货数量。",
                        })
                    }
                }),
        [eligibleLines],
    )

    const form = useAppForm({
        defaultValues: {
            returnMode: defaultReturnMode,
            warehouseId: order.header.targetWarehouseId ?? "",
            salesReturnCaseId: "",
            salesReturnNo: "",
            amountAdjustmentReason: "",
            supplierConfirmation: "",
            quantities: eligibleLines.map((line) => ({
                lineId: line.lineId,
                quantity: "",
            })),
        },
        validators: {
            onSubmit: formSchema,
        },
        onSubmit: async ({ value }) => {
            setSubmitError(null)
            const linesToSubmit = value.quantities
                .filter((entry) => entry.quantity.trim().length > 0)
                .map((entry) => ({
                    purchaseOrderRevisionLineId: entry.lineId,
                    returnQuantity: entry.quantity.trim(),
                    warehouseId:
                        value.returnMode === "company_warehouse_to_supplier"
                            ? value.warehouseId.trim()
                            : undefined,
                }))

            let debitToSend: string | undefined
            if (effectiveDebitAmount) {
                try {
                    parseDecimal(effectiveDebitAmount, { maxScale: 2 })
                } catch {
                    setSubmitError("拟冲减金额格式不正确，最多保留 2 位小数。")
                    return
                }
                if (compareDecimal(effectiveDebitAmount, "0", 2) < 0) {
                    setSubmitError("拟冲减金额不能小于 0。")
                    return
                }
                if (
                    defaultDebitAmount &&
                    compareDecimal(
                        effectiveDebitAmount,
                        defaultDebitAmount,
                        2,
                    ) !== 0 &&
                    !value.amountAdjustmentReason.trim()
                ) {
                    setSubmitError(
                        "微调后的拟冲减金额与参考合计不一致，请填写金额调整说明。",
                    )
                    return
                }
                debitToSend = effectiveDebitAmount
            }

            try {
                const created = await mutation.mutateAsync({
                    purchaseOrderId: order.identity.purchaseOrderId,
                    salesReturnCaseId:
                        value.salesReturnCaseId.trim() || undefined,
                    salesReturnNo: value.salesReturnCaseId.trim()
                        ? undefined
                        : value.salesReturnNo.trim() || undefined,
                    returnMode: value.returnMode,
                    submitForApproval: submitModeRef.current === "submit",
                    debitAmount: debitToSend,
                    amountAdjustmentReason:
                        value.amountAdjustmentReason.trim() || undefined,
                    supplierConfirmation:
                        value.supplierConfirmation.trim() || undefined,
                    lines: linesToSubmit,
                })
                onSucceeded?.(created)
                onClose()
            } catch (error) {
                setSubmitError(getErrorMessage(error))
            }
        },
    })

    const wasOpenRef = useRef(false)

    useEffect(() => {
        const justOpened = open && !wasOpenRef.current
        wasOpenRef.current = open
        if (!justOpened) return
        setSelectedMode(defaultReturnMode)
        setDebitAmountOverride(null)
        submitModeRef.current = "submit"
        form.reset({
            returnMode: defaultReturnMode,
            warehouseId: order.header.targetWarehouseId ?? "",
            salesReturnCaseId: "",
            salesReturnNo: "",
            amountAdjustmentReason: "",
            supplierConfirmation: "",
            quantities: eligibleLines.map((line) => ({
                lineId: line.lineId,
                quantity: "",
            })),
        })
        setSubmitError(null)
    }, [
        defaultReturnMode,
        open,
        order.header.targetWarehouseId,
        eligibleLines,
        form,
    ])

    const formValues = useStore(form.store, (state) => state.values)

    const defaultDebitAmount = useMemo(() => {
        const amounts: string[] = []
        formValues.quantities.forEach((entry, index) => {
            const rawQty = entry.quantity.trim()
            if (!rawQty) return
            const line = eligibleLines[index]
            if (!line?.unitCostGross) return
            try {
                amounts.push(
                    multiplyFixed(rawQty, line.unitCostGross, {
                        leftMaxScale: 6,
                        rightMaxScale: 4,
                        outputScale: 2,
                    }),
                )
            } catch {
                // 等待有效数量输入
            }
        })
        if (amounts.length === 0) return ""
        return sumFixed(amounts, { maxScale: 2, outputScale: 2 })
    }, [eligibleLines, formValues.quantities])

    const effectiveDebitAmount =
        debitAmountOverride !== null
            ? debitAmountOverride.trim()
            : defaultDebitAmount

    const isDebitAdjusted = Boolean(
        defaultDebitAmount &&
        effectiveDebitAmount &&
        (() => {
            try {
                parseDecimal(effectiveDebitAmount, { maxScale: 2 })
                return (
                    compareDecimal(
                        effectiveDebitAmount,
                        defaultDebitAmount,
                        2,
                    ) !== 0
                )
            } catch {
                return false
            }
        })(),
    )

    const busy = mutation.isPending

    return (
        <Dialog
            open={open}
            onOpenChange={(next) => {
                if (!next && !busy) onClose()
            }}
        >
            <DialogContent
                size="lg"
                scroll="body"
                closeButtonId="purchase-return-create-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>新建采购退货单</DialogTitle>
                    <DialogDescription>
                        采购单{" "}
                        <span className="num">
                            {order.identity.purchaseNo ?? "当前采购单"}
                        </span>{" "}
                        · 支持保存草稿或提交 BPM
                        审批，审批通过后再执行出库或财务冲减。
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="purchase-return-create-form"
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody className="space-y-4">
                        <DetailFormGrid layout="stack">
                            <form.AppField name="returnMode">
                                {(field) => (
                                    <Field>
                                        <FieldLabel htmlFor="purchase-return-create-mode">
                                            退货模式
                                            <RequiredMark />
                                        </FieldLabel>
                                        <OptionCombobox
                                            id="purchase-return-create-mode"
                                            allowClear={false}
                                            disabled={busy}
                                            value={field.state.value}
                                            options={
                                                supportsWarehouseMode
                                                    ? [
                                                          {
                                                              value: "company_warehouse_to_supplier",
                                                              label: "公司仓退供应商",
                                                          },
                                                          {
                                                              value: "no_physical_return",
                                                              label: "不发生实物退回",
                                                          },
                                                      ]
                                                    : [
                                                          {
                                                              value: "no_physical_return",
                                                              label: "不发生实物退回",
                                                          },
                                                      ]
                                            }
                                            onValueChange={(next) => {
                                                if (!next) return
                                                const typed =
                                                    next as EditablePurchaseReturnMode
                                                field.handleChange(typed)
                                                setSelectedMode(typed)
                                            }}
                                        />
                                    </Field>
                                )}
                            </form.AppField>

                            {formValues.returnMode ===
                            "company_warehouse_to_supplier" ? (
                                <form.AppField name="warehouseId">
                                    {(field) => {
                                        const errors = toFieldErrors(
                                            field.state.meta.errors,
                                        )
                                        const isInvalid = errors.length > 0
                                        return (
                                            <Field data-invalid={isInvalid}>
                                                <FieldLabel htmlFor="purchase-return-create-warehouse">
                                                    退货出库仓库
                                                    <RequiredMark />
                                                </FieldLabel>
                                                <WarehouseSearchCombobox
                                                    id="purchase-return-create-warehouse"
                                                    value={field.state.value}
                                                    onValueChange={(next) => {
                                                        field.handleChange(
                                                            next ?? "",
                                                        )
                                                        field.handleBlur()
                                                    }}
                                                    disabled={busy}
                                                    placeholder="搜索并选择退货出库仓库"
                                                />
                                                <FieldDescription>
                                                    审批通过并执行退货出库时，将从此仓库扣减对应商品可用库存。
                                                </FieldDescription>
                                                {isInvalid ? (
                                                    <FieldError
                                                        errors={errors}
                                                    />
                                                ) : null}
                                            </Field>
                                        )
                                    }}
                                </form.AppField>
                            ) : null}

                            <div className="space-y-2">
                                <FieldLabel>
                                    退货商品明细（留空表示本行不退）
                                    <RequiredMark />
                                </FieldLabel>
                                <DetailInlineTable frame="scroll">
                                    <Table>
                                        <TableHeader>
                                            <TableRow>
                                                <TableHead>商品</TableHead>
                                                <TableHead data-align="end">
                                                    采购数量
                                                </TableHead>
                                                <TableHead data-align="end">
                                                    可退上限
                                                </TableHead>
                                                <TableHead
                                                    data-align="end"
                                                    className="w-36"
                                                >
                                                    本次退货数量
                                                </TableHead>
                                            </TableRow>
                                        </TableHeader>
                                        <TableBody>
                                            {eligibleLines.map(
                                                (line, index) => {
                                                    const seg =
                                                        toAutomationIdSegment(
                                                            line.lineId,
                                                        )
                                                    const unitLabel =
                                                        line.unitName ||
                                                        line.unit ||
                                                        ""
                                                    const noQuota =
                                                        !isPositiveDecimal(
                                                            line.maxReturnable,
                                                        )
                                                    return (
                                                        <TableRow
                                                            key={line.lineId}
                                                        >
                                                            <TableCell className="min-w-44 whitespace-normal">
                                                                <p className="text-body-compact font-medium text-foreground">
                                                                    {
                                                                        line.itemName
                                                                    }
                                                                </p>
                                                                {line.itemSku ? (
                                                                    <p className="num text-xs text-muted-foreground">
                                                                        {
                                                                            line.itemSku
                                                                        }
                                                                    </p>
                                                                ) : null}
                                                            </TableCell>
                                                            <TableCell
                                                                data-align="end"
                                                                className="num text-body-compact text-muted-foreground"
                                                            >
                                                                {line.quantity
                                                                    ? compactFixed(
                                                                          line.quantity,
                                                                      )
                                                                    : "—"}
                                                                {unitLabel
                                                                    ? ` ${unitLabel}`
                                                                    : ""}
                                                            </TableCell>
                                                            <TableCell
                                                                data-align="end"
                                                                className="num text-body-compact"
                                                            >
                                                                {compactFixed(
                                                                    line.maxReturnable,
                                                                )}
                                                                {unitLabel
                                                                    ? ` ${unitLabel}`
                                                                    : ""}
                                                            </TableCell>
                                                            <TableCell data-align="end">
                                                                <form.AppField
                                                                    name={`quantities[${index}].quantity`}
                                                                >
                                                                    {(
                                                                        field,
                                                                    ) => {
                                                                        const errors =
                                                                            toFieldErrors(
                                                                                field
                                                                                    .state
                                                                                    .meta
                                                                                    .errors,
                                                                            )
                                                                        const isInvalid =
                                                                            errors.length >
                                                                            0
                                                                        const errorId = `purchase-return-create-qty-${seg}-error`
                                                                        return (
                                                                            <div className="space-y-1">
                                                                                <Input
                                                                                    id={`purchase-return-create-qty-${seg}`}
                                                                                    size="sm"
                                                                                    className="num text-right"
                                                                                    aria-label={`${line.itemName}退货数量`}
                                                                                    aria-invalid={
                                                                                        isInvalid ||
                                                                                        undefined
                                                                                    }
                                                                                    aria-describedby={
                                                                                        isInvalid
                                                                                            ? errorId
                                                                                            : undefined
                                                                                    }
                                                                                    value={
                                                                                        field
                                                                                            .state
                                                                                            .value
                                                                                    }
                                                                                    disabled={
                                                                                        busy ||
                                                                                        noQuota
                                                                                    }
                                                                                    placeholder={
                                                                                        noQuota
                                                                                            ? "无可退量"
                                                                                            : "0"
                                                                                    }
                                                                                    inputMode="decimal"
                                                                                    onBlur={
                                                                                        field.handleBlur
                                                                                    }
                                                                                    onChange={(
                                                                                        event,
                                                                                    ) =>
                                                                                        field.handleChange(
                                                                                            event
                                                                                                .target
                                                                                                .value,
                                                                                        )
                                                                                    }
                                                                                />
                                                                                {isInvalid ? (
                                                                                    <FieldError
                                                                                        id={
                                                                                            errorId
                                                                                        }
                                                                                        errors={
                                                                                            errors
                                                                                        }
                                                                                        className="text-right"
                                                                                    />
                                                                                ) : null}
                                                                            </div>
                                                                        )
                                                                    }}
                                                                </form.AppField>
                                                            </TableCell>
                                                        </TableRow>
                                                    )
                                                },
                                            )}
                                        </TableBody>
                                    </Table>
                                </DetailInlineTable>
                                <form.Subscribe
                                    selector={(state) =>
                                        state.fieldMeta.quantities?.errors
                                    }
                                >
                                    {(quantityErrors) => {
                                        const msg = firstFieldError(
                                            quantityErrors ?? [],
                                        )
                                        return msg ? (
                                            <p
                                                role="alert"
                                                className="text-xs text-destructive"
                                            >
                                                {msg}
                                            </p>
                                        ) : null
                                    }}
                                </form.Subscribe>
                            </div>

                            {canListSalesReturns ? (
                                <form.AppField name="salesReturnCaseId">
                                    {(field) => (
                                        <Field>
                                            <FieldLabel htmlFor="purchase-return-create-sales-case">
                                                关联销售售后单（选填）
                                            </FieldLabel>
                                            <OptionCombobox
                                                id="purchase-return-create-sales-case"
                                                options={salesCaseOptions}
                                                value={
                                                    field.state.value || null
                                                }
                                                onValueChange={(next) =>
                                                    field.handleChange(
                                                        next ?? "",
                                                    )
                                                }
                                                disabled={busy}
                                                loading={
                                                    salesCasesQuery.isPending
                                                }
                                                allowClear
                                                placeholder="如由客户退货引发，按销售售后单号选择"
                                                emptyLabel="本销售单暂无可关联的销售售后单"
                                            />
                                            <FieldDescription>
                                                仅展示同一销售单下未作废的销售售后单。
                                            </FieldDescription>
                                        </Field>
                                    )}
                                </form.AppField>
                            ) : (
                                <form.AppField name="salesReturnNo">
                                    {(field) => (
                                        <field.TextField
                                            id="purchase-return-create-sales-case"
                                            label="关联销售售后单号（选填）"
                                            disabled={busy}
                                            placeholder="如由客户退货引发，可填入销售售后单号"
                                            description="服务端将校验该售后单属于同一销售单且未作废。"
                                        />
                                    )}
                                </form.AppField>
                            )}
                            <div className="grid grid-cols-1 gap-3 rounded-lg bg-surface-sunken p-3 @sm:grid-cols-2">
                                <Field>
                                    <div className="flex items-center justify-between gap-2">
                                        <FieldLabel htmlFor="purchase-return-create-debit-amount">
                                            拟红字应付冲减含税金额
                                        </FieldLabel>
                                        {debitAmountOverride !== null &&
                                        defaultDebitAmount ? (
                                            <Button
                                                id="purchase-return-create-reset-debit"
                                                type="button"
                                                size="xs"
                                                variant="ghost"
                                                disabled={busy}
                                                onClick={() =>
                                                    setDebitAmountOverride(null)
                                                }
                                            >
                                                恢复参考金额
                                            </Button>
                                        ) : null}
                                    </div>
                                    <Input
                                        id="purchase-return-create-debit-amount"
                                        className="num bg-card text-right"
                                        inputMode="decimal"
                                        disabled={busy}
                                        value={
                                            debitAmountOverride ??
                                            defaultDebitAmount
                                        }
                                        placeholder={
                                            defaultDebitAmount ||
                                            "留空按原采购单价合计计算"
                                        }
                                        onChange={(event) =>
                                            setDebitAmountOverride(
                                                event.target.value,
                                            )
                                        }
                                    />
                                    {defaultDebitAmount ? (
                                        <FieldDescription className="num">
                                            按原采购单价参考合计：
                                            {formatCurrencyFixed(
                                                defaultDebitAmount,
                                                {
                                                    maxScale: 2,
                                                    minimumFractionDigits: 2,
                                                    maximumFractionDigits: 2,
                                                },
                                            )}
                                        </FieldDescription>
                                    ) : null}
                                </Field>
                                <form.AppField name="amountAdjustmentReason">
                                    {(field) => (
                                        <ReasonTextareaField
                                            id="purchase-return-create-amount-reason"
                                            mode="chars"
                                            max={500}
                                            label={
                                                isDebitAdjusted
                                                    ? "金额调整说明"
                                                    : "金额调整说明（微调金额时必填）"
                                            }
                                            required={isDebitAdjusted}
                                            rows={2}
                                            disabled={busy}
                                            textareaClassName="bg-card"
                                            value={field.state.value}
                                            onChange={field.handleChange}
                                            placeholder="如与供应商协商折让或扣费，请说明原因"
                                        />
                                    )}
                                </form.AppField>
                            </div>

                            <form.AppField name="supplierConfirmation">
                                {(field) => (
                                    <field.TextField
                                        id="purchase-return-create-supplier-confirmation"
                                        label="供应商退货确认凭据（选填）"
                                        disabled={busy}
                                        placeholder="如供应商确认单号、沟通记录说明等"
                                    />
                                )}
                            </form.AppField>
                        </DetailFormGrid>

                        {submitError ? (
                            <Alert variant="destructive" role="alert">
                                <TriangleAlertIcon aria-hidden="true" />
                                <AlertTitle>创建失败</AlertTitle>
                                <AlertDescription>
                                    {submitError}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="purchase-return-create-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="purchase-return-create-save-draft"
                            type="button"
                            size="sm"
                            variant="outline"
                            loading={busy && submitModeRef.current === "draft"}
                            disabled={busy}
                            onClick={() => {
                                submitModeRef.current = "draft"
                                void form.handleSubmit()
                            }}
                        >
                            保存草稿
                        </LoadingButton>
                        <LoadingButton
                            id="purchase-return-create-submit"
                            type="submit"
                            size="sm"
                            loading={busy && submitModeRef.current === "submit"}
                            disabled={busy}
                            onClick={() => {
                                submitModeRef.current = "submit"
                            }}
                        >
                            保存并提交审批
                        </LoadingButton>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

const outboundSchema = z.object({
    note: z
        .string()
        .max(NOTE_MAX_LENGTH, `出库备注不能超过 ${NOTE_MAX_LENGTH} 字`),
    supplierConfirmation: z
        .string()
        .max(NOTE_MAX_LENGTH, `供应商确认凭据不能超过 ${NOTE_MAX_LENGTH} 字`),
})

export function OutboundPurchaseReturnOrderDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useOutboundPurchaseReturnOrderMutation()
    const [submitError, setSubmitError] = useState<string | null>(null)

    const form = useAppForm({
        defaultValues: { note: "", supplierConfirmation: "" },
        validators: { onChange: outboundSchema },
        onSubmit: async ({ value }) => {
            if (!target) return
            setSubmitError(null)
            try {
                const updated = await mutation.mutateAsync({
                    id: target.purchaseReturnOrderId,
                    expectedVersion: target.version,
                    note: value.note.trim() || undefined,
                    supplierConfirmation:
                        value.supplierConfirmation.trim() || undefined,
                })
                onSucceeded?.(updated)
                onClose()
            } catch (error) {
                setSubmitError(getErrorMessage(error))
            }
        },
    })

    useEffect(() => {
        if (!target) return
        form.reset({ note: "", supplierConfirmation: "" })
        setSubmitError(null)
    }, [target, form])

    const busy = mutation.isPending

    return (
        <Dialog
            open={target !== null}
            onOpenChange={(next) => {
                if (!next && !busy) onClose()
            }}
        >
            <DialogContent
                size="sm"
                scroll="body"
                closeButtonId="purchase-return-outbound-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>确认执行采购退货出库</DialogTitle>
                    <DialogDescription>
                        退货单{" "}
                        <span className="num">
                            {target?.purchaseReturnNo ?? ""}
                        </span>{" "}
                        · 共{" "}
                        <span className="num">{target?.lines.length ?? 0}</span>{" "}
                        行，退货总数{" "}
                        <span className="num">
                            {target ? summarizeReturnQuantity(target) : "0"}
                        </span>
                        。确认后将立即扣减仓库可用库存并写入采购退货出库流水，若仓库可用库存不足将拦截出库。
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="purchase-return-outbound-form"
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => {
                        event.preventDefault()
                        void form.handleSubmit()
                    }}
                >
                    <DialogBody className="space-y-4">
                        <DetailFormGrid layout="stack">
                            {target?.supplierConfirmation ? (
                                <p className="rounded-md bg-surface-sunken px-3 py-2 text-xs text-muted-foreground wrap-anywhere">
                                    已登记供应商确认凭据：
                                    <span className="text-foreground">
                                        {target.supplierConfirmation}
                                    </span>
                                </p>
                            ) : (
                                <form.AppField name="supplierConfirmation">
                                    {(field) => (
                                        <field.TextareaField
                                            id="purchase-return-outbound-supplier-confirmation"
                                            label="供应商确认凭据（如已产生超付则必填）"
                                            rows={2}
                                            maxLength={NOTE_MAX_LENGTH}
                                            counterMode="chars"
                                            disabled={busy}
                                            placeholder="如：供应商签收单号、对账确认回执等（留空则暂不补录）"
                                        />
                                    )}
                                </form.AppField>
                            )}
                            <form.AppField name="note">
                                {(field) => (
                                    <field.TextareaField
                                        id="purchase-return-outbound-note"
                                        label="出库备注（选填）"
                                        rows={3}
                                        maxLength={NOTE_MAX_LENGTH}
                                        counterMode="chars"
                                        disabled={busy}
                                        placeholder="如：物流单号、供应商自提经办人等"
                                    />
                                )}
                            </form.AppField>
                        </DetailFormGrid>

                        {submitError ? (
                            <Alert variant="destructive" role="alert">
                                <TriangleAlertIcon aria-hidden="true" />
                                <AlertTitle>退货出库失败</AlertTitle>
                                <AlertDescription>
                                    {submitError}
                                </AlertDescription>
                            </Alert>
                        ) : null}
                    </DialogBody>
                    <DialogFooter>
                        <Button
                            id="purchase-return-outbound-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <form.AppForm>
                            <form.SubmitButton
                                id="purchase-return-outbound-submit"
                                size="sm"
                                loading={busy}
                                label="确认退货出库"
                            />
                        </form.AppForm>
                    </DialogFooter>
                </form>
            </DialogContent>
        </Dialog>
    )
}

export function CompletePurchaseReturnOrderDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useCompletePurchaseReturnOrderMutation()
    const form = useAppForm({
        defaultValues: { note: "" },
    })
    const note = useStore(form.store, (state) => state.values.note)

    useEffect(() => {
        if (target) form.reset({ note: "" })
    }, [target, form])

    const handleConfirm = async () => {
        if (!target) return
        const updated = await mutation.mutateAsync({
            id: target.purchaseReturnOrderId,
            expectedVersion: target.version,
            note: note.trim() || undefined,
        })
        onSucceeded?.(updated)
        onClose()
    }

    return (
        <FormalActionConfirmDialog
            layout="compact"
            idPrefix="purchase-return-complete"
            open={target !== null}
            onOpenChange={(next) => {
                if (!next && !mutation.isPending) onClose()
            }}
            title="完成采购退货单"
            actionLabel="完成采购退货单"
            confirmLabel="确认完成"
            cancelLabel="取消"
            fromStatus={{ label: "已退货", tone: "success" }}
            toStatus={{ label: "已完成", tone: "success" }}
            description={
                target
                    ? `确认采购退货单 ${target.purchaseReturnNo} 的供应商退货与结算事项已全部办结。`
                    : "确认完成当前采购退货单。"
            }
            effects={[
                "退货单状态转为已完成并结束后续处理",
                "已出库扣减的仓库库存与流水记录保持不变",
            ]}
            pending={mutation.isPending}
            confirmDisabled={note.length > NOTE_MAX_LENGTH}
            onConfirm={handleConfirm}
            formContent={
                <form.AppField name="note">
                    {(field) => (
                        <field.TextareaField
                            id="purchase-return-complete-note"
                            label="办结说明（选填）"
                            rows={2}
                            maxLength={NOTE_MAX_LENGTH}
                            counterMode="chars"
                            disabled={mutation.isPending}
                            placeholder="如：供应商已确认签收并完成对账/冲账"
                        />
                    )}
                </form.AppField>
            }
        />
    )
}

const voidReasonSchema = z.string().superRefine((raw, ctx) => {
    const trimmed = raw.trim()
    if (!trimmed) {
        ctx.addIssue({ code: "custom", message: "请填写作废原因" })
        return
    }
    if (Array.from(trimmed).length > NOTE_MAX_LENGTH) {
        ctx.addIssue({
            code: "custom",
            message: `作废原因不能超过 ${NOTE_MAX_LENGTH} 个字符`,
        })
    }
})

export function VoidPurchaseReturnOrderDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useVoidPurchaseReturnOrderMutation()
    const form = useAppForm({
        defaultValues: { reason: "" },
    })
    const reason = useStore(form.store, (state) => state.values.reason)
    const trimmedReason = reason.trim()
    const reasonValid =
        trimmedReason.length > 0 &&
        Array.from(trimmedReason).length <= NOTE_MAX_LENGTH

    useEffect(() => {
        if (target) form.reset({ reason: "" })
    }, [target, form])

    const handleConfirm = async () => {
        if (!target || !reasonValid) {
            throw new Error("请填写作废原因")
        }
        const updated = await mutation.mutateAsync({
            id: target.purchaseReturnOrderId,
            expectedVersion: target.version,
            reason: trimmedReason,
        })
        onSucceeded?.(updated)
        onClose()
    }

    return (
        <FormalActionConfirmDialog
            layout="compact"
            actionVariant="destructive"
            idPrefix="purchase-return-void"
            open={target !== null}
            onOpenChange={(next) => {
                if (!next && !mutation.isPending) onClose()
            }}
            title="作废采购退货单"
            actionLabel="作废采购退货单"
            confirmLabel="确认作废"
            cancelLabel="取消"
            fromStatus={{
                label: target?.statusLabel ?? "待执行",
                tone: target?.statusTone ?? "warning",
            }}
            toStatus={{ label: "已作废", tone: "void" }}
            description={
                target
                    ? `作废采购退货单 ${target.purchaseReturnNo}，作废后不可再执行退货出库。`
                    : "作废当前采购退货单。"
            }
            effects={[
                "未出库的采购退货单将终止执行，不会扣减仓库库存",
                "作废后不可恢复，如需退货请重新建立退货单",
            ]}
            pending={mutation.isPending}
            confirmDisabled={!reasonValid}
            onConfirm={handleConfirm}
            formContent={
                <form.AppField
                    name="reason"
                    validators={{
                        onChange: voidReasonSchema,
                        onBlur: voidReasonSchema,
                    }}
                >
                    {(field) => {
                        const showError =
                            field.state.meta.isTouched ||
                            field.state.meta.errors.length > 0
                        const error = showError
                            ? firstFieldError(field.state.meta.errors)
                            : undefined
                        return (
                            <ReasonTextareaField
                                id="purchase-return-void-reason"
                                name={field.name}
                                mode="chars"
                                max={NOTE_MAX_LENGTH}
                                label="作废原因"
                                required
                                value={field.state.value}
                                onChange={field.handleChange}
                                onBlur={field.handleBlur}
                                placeholder="例如：退货数量录入有误，需重新发起"
                                rows={3}
                                disabled={mutation.isPending}
                                error={error}
                                invalid={Boolean(error)}
                            />
                        )
                    }}
                </form.AppField>
            }
        />
    )
}

export function PurchaseReturnDraftEditDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useUpdatePurchaseReturnOrderDraftMutation()
    const [debitAmount, setDebitAmount] = useState("")
    const [amountAdjustmentReason, setAmountAdjustmentReason] = useState("")
    const [supplierConfirmation, setSupplierConfirmation] = useState("")
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<UpdatePurchaseReturnOrderDraftInput | null>(null)

    useEffect(() => {
        if (!target) {
            attemptRef.current = null
            setOutcomeUnknown(false)
            setErrorMessage(null)
            return
        }
        setDebitAmount(target.debitAmount ?? "")
        setAmountAdjustmentReason(target.amountAdjustmentReason ?? "")
        setSupplierConfirmation(target.supplierConfirmation ?? "")
        setOutcomeUnknown(false)
        setErrorMessage(null)
        attemptRef.current = null
    }, [target])

    const debitError = useMemo(() => {
        const trimmed = debitAmount.trim()
        if (!trimmed) return undefined
        try {
            parseDecimal(trimmed, { maxScale: 2 })
        } catch {
            return "金额格式不正确，最多保留 2 位小数"
        }
        if (compareDecimal(trimmed, "0", 2) < 0) {
            return "拟冲减金额不能小于 0"
        }
        return undefined
    }, [debitAmount])

    const busy = mutation.isPending

    const handleSubmit = async (event: React.FormEvent) => {
        event.preventDefault()
        if (!target || busy || debitError) return
        setErrorMessage(null)
        const slot = `purchase-return-edit:${target.purchaseReturnOrderId}:v${target.version}`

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

        const payloadBase: Omit<
            UpdatePurchaseReturnOrderDraftInput,
            "idempotencyKey"
        > = {
            id: target.purchaseReturnOrderId,
            expectedVersion: target.version,
            debitAmount: debitAmount.trim() || undefined,
            amountAdjustmentReason: amountAdjustmentReason.trim(),
            supplierConfirmation: supplierConfirmation.trim(),
        }
        const identity = ledgerRef.current.acquire(
            slot,
            `draft-edit-${target.purchaseReturnOrderId}`,
            payloadBase,
        )
        const requestPayload: UpdatePurchaseReturnOrderDraftInput = {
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
                closeButtonId="purchase-return-draft-edit-close"
                showCloseButton={!busy}
            >
                <DialogHeader>
                    <DialogTitle>编辑采购退货草稿</DialogTitle>
                    <DialogDescription>
                        {target ? (
                            <>
                                退货单{" "}
                                <span className="num font-medium text-foreground">
                                    {target.purchaseReturnNo}
                                </span>{" "}
                                · 修改后保存草稿，再提交审批。
                            </>
                        ) : null}
                    </DialogDescription>
                </DialogHeader>
                <form
                    id="purchase-return-draft-edit-form"
                    className="flex min-h-0 flex-1 flex-col overflow-hidden"
                    onSubmit={(event) => void handleSubmit(event)}
                >
                    <DialogBody className="space-y-4">
                        <DetailFormGrid layout="stack">
                            <Field
                                data-invalid={debitError ? "true" : undefined}
                            >
                                <FieldLabel htmlFor="purchase-return-draft-edit-debit-amount">
                                    拟红字应付冲减含税金额
                                </FieldLabel>
                                <Input
                                    id="purchase-return-draft-edit-debit-amount"
                                    className="num text-right"
                                    inputMode="decimal"
                                    disabled={busy || outcomeUnknown}
                                    value={debitAmount}
                                    aria-invalid={
                                        Boolean(debitError) || undefined
                                    }
                                    onChange={(event) =>
                                        setDebitAmount(event.target.value)
                                    }
                                />
                                {debitError ? (
                                    <FieldError>{debitError}</FieldError>
                                ) : null}
                            </Field>
                            <ReasonTextareaField
                                id="purchase-return-draft-edit-amount-reason"
                                mode="chars"
                                max={500}
                                label="金额调整说明"
                                rows={2}
                                disabled={busy || outcomeUnknown}
                                value={amountAdjustmentReason}
                                onChange={setAmountAdjustmentReason}
                                placeholder="微调金额与参考合计不一致时请填写调整依据"
                            />
                            <ReasonTextareaField
                                id="purchase-return-draft-edit-supplier-confirmation"
                                mode="chars"
                                max={500}
                                label="供应商确认凭据（选填）"
                                rows={2}
                                disabled={busy || outcomeUnknown}
                                value={supplierConfirmation}
                                onChange={setSupplierConfirmation}
                                placeholder="供应商收货或退款确认信息"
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
                            id="purchase-return-draft-edit-cancel"
                            type="button"
                            size="sm"
                            variant="outline"
                            disabled={busy}
                            onClick={onClose}
                        >
                            取消
                        </Button>
                        <LoadingButton
                            id="purchase-return-draft-edit-submit"
                            type="submit"
                            size="sm"
                            loading={busy}
                            disabled={busy || Boolean(debitError)}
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

export function PurchaseReturnSubmitDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useSubmitPurchaseReturnOrderMutation()
    const [resubmissionReason, setResubmissionReason] = useState("")
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const isRejected = target?.status === "rejected"
    const noteError =
        resubmissionReason.length > NOTE_MAX_LENGTH
            ? `说明不能超过 ${NOTE_MAX_LENGTH} 字`
            : undefined

    const summary = target
        ? [
              <span key="no">
                  退货单号：
                  <span className="num font-medium text-foreground">
                      {target.purchaseReturnNo}
                  </span>
              </span>,
              <span key="mode">退货模式：{target.returnModeLabel}</span>,
              target.debitAmount ? (
                  <span key="debit" className="num">
                      拟红字应付冲减：
                      {formatCurrencyFixed(target.debitAmount, {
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
            id="purchase-return-submit"
            layout="compact"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    if (target) {
                        ledgerRef.current.settle(
                            `purchase-return-submit:${target.purchaseReturnOrderId}:v${target.version}`,
                            "failed",
                        )
                    }
                    setResubmissionReason("")
                    onClose()
                }
            }}
            title={isRejected ? "重新提交采购退货审批？" : "提交采购退货审批？"}
            description="提交后将按 BPM 审批配置流转审批；审批通过后才可执行仓库出库或财务冲减。"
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
                        id="purchase-return-submit-resubmission-reason"
                        mode="chars"
                        max={NOTE_MAX_LENGTH}
                        label="重新提交说明（选填）"
                        rows={2}
                        value={resubmissionReason}
                        error={noteError}
                        onChange={setResubmissionReason}
                        placeholder="可补充修改说明"
                    />
                ) : undefined
            }
            onConfirm={async () => {
                if (!target || noteError) return
                const slot = `purchase-return-submit:${target.purchaseReturnOrderId}:v${target.version}`
                const payloadBase: Omit<
                    SubmitPurchaseReturnOrderInput,
                    "idempotencyKey"
                > = {
                    id: target.purchaseReturnOrderId,
                    expectedVersion: target.version,
                    resubmissionReason:
                        isRejected && resubmissionReason.trim()
                            ? resubmissionReason.trim()
                            : undefined,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `submit-${target.purchaseReturnOrderId}`,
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

export function PurchaseReturnCancelApprovalDialog({
    target,
    onClose,
    onSucceeded,
}: {
    target: PurchaseReturnOrderRow | null
    onClose: () => void
    onSucceeded?: (row: PurchaseReturnOrderRow) => void
}) {
    const mutation = useCancelPurchaseReturnOrderApprovalMutation()
    const [reason, setReason] = useState("")
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const reasonValid =
        reason.trim().length > 0 && reason.trim().length <= NOTE_MAX_LENGTH

    const summary = target
        ? [
              <span key="no">
                  退货单号：
                  <span className="num font-medium text-foreground">
                      {target.purchaseReturnNo}
                  </span>
              </span>,
              <span key="mode">退货模式：{target.returnModeLabel}</span>,
          ]
        : []

    return (
        <FormalActionConfirmDialog
            id="purchase-return-cancel-approval"
            layout="compact"
            actionVariant="destructive"
            open={Boolean(target)}
            onOpenChange={(open) => {
                if (!open) {
                    if (target) {
                        ledgerRef.current.settle(
                            `purchase-return-cancel-approval:${target.purchaseReturnOrderId}:v${target.version}`,
                            "failed",
                        )
                    }
                    setReason("")
                    onClose()
                }
            }}
            title="撤回采购退货审批？"
            description="撤回后采购退货单将回到草稿状态，可修改或作废。"
            actionLabel="撤回审批"
            confirmLabel="确认撤回"
            fromStatus={{
                label: target?.statusLabel ?? "审批中",
                tone: target?.statusTone ?? "info",
            }}
            toStatus={{ label: "草稿", tone: "neutral" }}
            summary={summary}
            confirmDisabled={!reasonValid}
            formContent={
                <ReasonTextareaField
                    id="purchase-return-cancel-approval-reason"
                    mode="chars"
                    max={NOTE_MAX_LENGTH}
                    label="撤回原因"
                    required
                    rows={2}
                    value={reason}
                    onChange={setReason}
                    placeholder="请填写撤回审批的原因"
                />
            }
            onConfirm={async () => {
                if (!target || !reasonValid) return
                const slot = `purchase-return-cancel-approval:${target.purchaseReturnOrderId}:v${target.version}`
                const payloadBase: Omit<
                    CancelPurchaseReturnOrderApprovalInput,
                    "idempotencyKey"
                > = {
                    id: target.purchaseReturnOrderId,
                    expectedVersion: target.version,
                    reason,
                }
                const identity = ledgerRef.current.acquire(
                    slot,
                    `cancel-approval-${target.purchaseReturnOrderId}`,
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

export function PurchaseReturnOrderPreviewSheet({
    row,
    open,
    onOpenChange,
    canSubmit = false,
    canCancelApproval = false,
    canOutbound = false,
    canComplete = false,
    canVoid = false,
    onEditDraft,
    onSubmitApproval,
    onCancelApproval,
    onOutbound,
    onComplete,
    onVoid,
}: {
    row: PurchaseReturnOrderRow | null
    open: boolean
    onOpenChange: (open: boolean) => void
    canSubmit?: boolean
    canCancelApproval?: boolean
    canOutbound?: boolean
    canComplete?: boolean
    canVoid?: boolean
    onEditDraft?: (row: PurchaseReturnOrderRow) => void
    onSubmitApproval?: (row: PurchaseReturnOrderRow) => void
    onCancelApproval?: (row: PurchaseReturnOrderRow) => void
    onOutbound?: (row: PurchaseReturnOrderRow) => void
    onComplete?: (row: PurchaseReturnOrderRow) => void
    onVoid?: (row: PurchaseReturnOrderRow) => void
}) {
    const detailQuery = usePurchaseReturnOrderQuery(
        row?.purchaseReturnOrderId ?? "",
        open && Boolean(row?.purchaseReturnOrderId),
    )
    const [copied, setCopied] = useState(false)
    const detail = detailQuery.data ?? row

    if (!detail) {
        return (
            <QuickPreviewSheet
                idPrefix="purchase-return-preview"
                open={open}
                onOpenChange={onOpenChange}
                size="detail"
                title="采购退货单详情"
            >
                <div className="px-sheet-inline py-6 text-xs text-muted-foreground">
                    请选择一条采购退货单查看详情。
                </div>
            </QuickPreviewSheet>
        )
    }

    const seg = toAutomationIdSegment(detail.purchaseReturnOrderId)
    const showEditDraft =
        Boolean(onEditDraft) &&
        canSubmit &&
        (detail.status === "draft" || detail.status === "rejected")
    const showSubmit =
        Boolean(onSubmitApproval) &&
        canSubmit &&
        (detail.status === "draft" || detail.status === "rejected")
    const showCancelApproval =
        Boolean(onCancelApproval) &&
        canCancelApproval &&
        detail.status === "in_approval"
    const showOutbound =
        Boolean(onOutbound) && canOutbound && canExecuteOutbound(detail)
    const showComplete =
        Boolean(onComplete) && canComplete && canCompleteReturn(detail)
    const showVoid = Boolean(onVoid) && canVoid && canVoidReturn(detail)

    const copyNo = async () => {
        try {
            await navigator.clipboard.writeText(detail.purchaseReturnNo)
            setCopied(true)
            toast.add({
                type: "success",
                title: "已复制采购退货单号",
                description: detail.purchaseReturnNo,
            })
            window.setTimeout(() => setCopied(false), 1800)
        } catch {
            toast.add({
                type: "error",
                title: "复制失败",
                description: "请手动选中单号复制。",
            })
        }
    }

    const footerActions =
        showEditDraft ||
        showSubmit ||
        showCancelApproval ||
        showOutbound ||
        showComplete ||
        showVoid ? (
            <>
                {showVoid && onVoid ? (
                    <Button
                        id={`purchase-return-preview-${seg}-void`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        className={detailWorkspaceStyles.quietDangerButton}
                        onClick={() => onVoid(detail)}
                    >
                        作废
                    </Button>
                ) : null}
                {showCancelApproval && onCancelApproval ? (
                    <Button
                        id={`purchase-return-preview-${seg}-cancel-approval`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        className={detailWorkspaceStyles.quietDangerButton}
                        onClick={() => onCancelApproval(detail)}
                    >
                        撤回审批
                    </Button>
                ) : null}
                {showEditDraft && onEditDraft ? (
                    <Button
                        id={`purchase-return-preview-${seg}-edit-draft`}
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => onEditDraft(detail)}
                    >
                        编辑草稿
                    </Button>
                ) : null}
                {showSubmit && onSubmitApproval ? (
                    <Button
                        id={`purchase-return-preview-${seg}-submit`}
                        type="button"
                        size="sm"
                        variant="default"
                        onClick={() => onSubmitApproval(detail)}
                    >
                        {detail.status === "rejected"
                            ? "重新提交审批"
                            : "提交审批"}
                    </Button>
                ) : null}
                {showOutbound && onOutbound ? (
                    <Button
                        id={`purchase-return-preview-${seg}-outbound`}
                        type="button"
                        size="sm"
                        variant="default"
                        onClick={() => onOutbound(detail)}
                    >
                        执行退货出库
                    </Button>
                ) : null}
                {showComplete && onComplete ? (
                    <Button
                        id={`purchase-return-preview-${seg}-complete`}
                        type="button"
                        size="sm"
                        variant="default"
                        onClick={() => onComplete(detail)}
                    >
                        完成退货单
                    </Button>
                ) : null}
            </>
        ) : undefined

    return (
        <QuickPreviewSheet
            idPrefix="purchase-return-preview"
            open={open}
            onOpenChange={onOpenChange}
            size="detail"
            identity={detail.returnModeLabel}
            title={
                <span className="inline-flex min-w-0 items-center gap-1.5">
                    <span className="num truncate select-all">
                        {detail.purchaseReturnNo}
                    </span>
                    <Button
                        id={`purchase-return-preview-${seg}-copy`}
                        type="button"
                        variant="ghost"
                        size="icon-xs"
                        className="size-control-xs shrink-0 text-muted-foreground hover:text-foreground"
                        aria-label="复制采购退货单号"
                        onClick={() => void copyNo()}
                    >
                        {copied ? (
                            <CheckIcon aria-hidden="true" />
                        ) : (
                            <CopyIcon aria-hidden="true" />
                        )}
                    </Button>
                </span>
            }
            summary={
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-xs text-muted-foreground">
                    <BusinessStatusBadge
                        context="preview"
                        label={detail.statusLabel}
                        tone={detail.statusTone}
                    />
                    {detail.createdAt ? (
                        <span className="num">
                            创建于 {formatDateTime(detail.createdAt, "default")}
                        </span>
                    ) : null}
                </div>
            }
            footer={footerActions}
        >
            <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-sheet-inline py-5">
                <WorkspaceFactGroup title="业务信息">
                    <WorkspaceFactGrid columns={2}>
                        <WorkspaceFactItem
                            label="原采购单"
                            value={
                                <Link
                                    id={`purchase-return-preview-${seg}-po`}
                                    href={`/procurement/orders/${encodeURIComponent(detail.purchaseOrderId)}`}
                                    className="num inline-flex items-center gap-1 font-medium text-primary underline-offset-2 hover:underline"
                                >
                                    <span>
                                        {detail.purchaseOrderNo ||
                                            "查看原采购单"}
                                    </span>
                                    <ArrowUpRightIcon
                                        className="size-3.5 shrink-0"
                                        aria-hidden="true"
                                    />
                                </Link>
                            }
                        />
                        <WorkspaceFactItem
                            label="供应商"
                            value={detail.supplierName}
                        />
                        <WorkspaceFactItem
                            label="退货模式"
                            value={detail.returnModeLabel}
                        />
                        {detail.salesReturnNo ? (
                            <WorkspaceFactItem
                                label="关联售后单"
                                value={detail.salesReturnNo}
                            />
                        ) : null}
                        {detail.debitAmount ? (
                            <WorkspaceFactItem
                                label="拟红字应付冲减"
                                value={
                                    <span className="num">
                                        {formatCurrencyFixed(
                                            detail.debitAmount,
                                            {
                                                maxScale: 2,
                                                minimumFractionDigits: 2,
                                                maximumFractionDigits: 2,
                                            },
                                        )}
                                    </span>
                                }
                            />
                        ) : null}
                        {detail.debitPostedAmount != null ? (
                            <WorkspaceFactItem
                                label="已过账红字应付冲减"
                                value={
                                    <MoneyValue
                                        value={detail.debitPostedAmount}
                                    />
                                }
                            />
                        ) : null}
                        {detail.debitPostedAt != null ? (
                            <WorkspaceFactItem
                                label="红字过账时间"
                                value={formatDateTime(
                                    unixSecondsToIsoOrEmpty(
                                        detail.debitPostedAt,
                                    ),
                                    "default",
                                )}
                                numeric
                            />
                        ) : null}
                        {detail.status === "returned" &&
                        detail.debitPostedAt != null ? (
                            <WorkspaceFactItem
                                label="结案"
                                value="退货款票处理完成后自动结案"
                            />
                        ) : null}
                        {detail.amountAdjustmentReason ? (
                            <WorkspaceFactItem
                                label="金额调整说明"
                                value={detail.amountAdjustmentReason}
                            />
                        ) : null}
                        {detail.supplierConfirmation ? (
                            <WorkspaceFactItem
                                label="供应商确认凭据"
                                value={detail.supplierConfirmation}
                                span="full"
                            />
                        ) : null}
                        {detail.outboundNote ? (
                            <WorkspaceFactItem
                                label="出库备注"
                                value={detail.outboundNote}
                                span="full"
                            />
                        ) : null}
                        {detail.completionNote ? (
                            <WorkspaceFactItem
                                label="结案备注"
                                value={detail.completionNote}
                                span="full"
                            />
                        ) : null}
                        {detail.voidReason ? (
                            <WorkspaceFactItem
                                label="作废原因"
                                value={detail.voidReason}
                                span="full"
                            />
                        ) : null}
                    </WorkspaceFactGrid>
                </WorkspaceFactGroup>

                <DocumentApprovalArea
                    phase={financialDocumentApprovalPhase(
                        detail.approval,
                        detail.status,
                    )}
                    approval={detail.approval}
                    surface="purchase-return-order-preview"
                    documentType="PurchaseReturnOrder"
                    documentId={detail.purchaseReturnOrderId}
                    documentVersion={detail.version}
                    compact
                    historyInDraft
                />

                <WorkspaceFactGroup
                    title={`退货明细（${detail.lines.length}）`}
                    divider
                >
                    <Table
                        aria-label="采购退货明细"
                        className="text-body-compact"
                    >
                        <TableHeader className="bg-transparent [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                            <TableRow>
                                <TableHead>行标识</TableHead>
                                <TableHead data-align="end">退货数量</TableHead>
                                <TableHead data-align="end">
                                    参考采购单价
                                </TableHead>
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {detail.lines.map((line) => (
                                <TableRow key={line.id}>
                                    <TableCell className="num text-muted-foreground">
                                        {line.purchaseOrderRevisionLineId}
                                    </TableCell>
                                    <TableCell data-align="end" className="num">
                                        {compactFixed(line.returnQuantity)}
                                    </TableCell>
                                    <TableCell data-align="end" className="num">
                                        {line.referenceUnitCostGross ? (
                                            formatCurrencyFixed(
                                                line.referenceUnitCostGross,
                                                {
                                                    maxScale: 4,
                                                    minimumFractionDigits: 2,
                                                    maximumFractionDigits: 4,
                                                },
                                            )
                                        ) : (
                                            <TableEmptyCell />
                                        )}
                                    </TableCell>
                                </TableRow>
                            ))}
                        </TableBody>
                    </Table>
                </WorkspaceFactGroup>
            </div>
        </QuickPreviewSheet>
    )
}

/**
 * 采购退货列表（含 BPM 审批状态、草稿编辑、提交/撤回审批与仓储执行入口）。
 */
export function PurchaseReturnOrderSection({
    returns,
    canOutbound = false,
    canComplete = false,
    canVoid = false,
    canSubmit = false,
    canCancelApproval = false,
    showPurchaseOrderLink = false,
    canViewSalesReturns = false,
    onPreview,
    onEditDraft,
    onSubmitApproval,
    onCancelApproval,
    onOutbound,
    onComplete,
    onVoid,
}: {
    returns: readonly PurchaseReturnOrderRow[]
    canOutbound?: boolean
    canComplete?: boolean
    canVoid?: boolean
    canSubmit?: boolean
    canCancelApproval?: boolean
    showPurchaseOrderLink?: boolean
    canViewSalesReturns?: boolean
    onPreview?: (row: PurchaseReturnOrderRow) => void
    onEditDraft?: (row: PurchaseReturnOrderRow) => void
    onSubmitApproval?: (row: PurchaseReturnOrderRow) => void
    onCancelApproval?: (row: PurchaseReturnOrderRow) => void
    onOutbound?: (row: PurchaseReturnOrderRow) => void
    onComplete?: (row: PurchaseReturnOrderRow) => void
    onVoid?: (row: PurchaseReturnOrderRow) => void
}) {
    if (returns.length === 0) {
        return (
            <BusinessEmptyState
                kind="no-data"
                title="暂无采购退货单"
                description="公司仓退供应商、不发生实物退回或客户直退供应商记录会汇总在此。"
            />
        )
    }

    return (
        <ul className="divide-y divide-border/60 border-y border-border/60">
            {returns.map((row) => {
                const seg = toAutomationIdSegment(row.purchaseReturnOrderId)
                const totalQty = summarizeReturnQuantity(row)
                const debit = row.debitPostedAmount ?? row.debitAmount
                const showEditDraft =
                    Boolean(onEditDraft) &&
                    canSubmit &&
                    (row.status === "draft" || row.status === "rejected")
                const showSubmit =
                    Boolean(onSubmitApproval) &&
                    canSubmit &&
                    (row.status === "draft" || row.status === "rejected")
                const showCancelApproval =
                    Boolean(onCancelApproval) &&
                    canCancelApproval &&
                    row.status === "in_approval"
                const showOutbound = canOutbound && canExecuteOutbound(row)
                const showComplete = canComplete && canCompleteReturn(row)
                const showVoid = canVoid && canVoidReturn(row)
                return (
                    <li
                        key={row.purchaseReturnOrderId}
                        className="flex flex-wrap items-center justify-between gap-3 py-3 text-body-compact"
                    >
                        <div className="min-w-0 space-y-0.5">
                            <div className="flex flex-wrap items-center gap-2">
                                <span className="num font-medium text-foreground">
                                    {row.purchaseReturnNo}
                                </span>
                                {row.returnModeLabel ? (
                                    <span className="text-xs text-muted-foreground">
                                        · {row.returnModeLabel}
                                    </span>
                                ) : null}
                                {row.supplierName ? (
                                    <span className="text-xs text-muted-foreground">
                                        · {row.supplierName}
                                    </span>
                                ) : null}
                                {showPurchaseOrderLink ? (
                                    <Link
                                        id={`purchase-return-order-link-${seg}`}
                                        href={`/procurement/orders/${encodeURIComponent(row.purchaseOrderId)}`}
                                        className="num text-xs text-primary underline-offset-2 hover:underline"
                                    >
                                        {row.purchaseOrderNo
                                            ? `采购单 ${row.purchaseOrderNo}`
                                            : "查看原采购单"}
                                    </Link>
                                ) : null}
                                {row.salesReturnNo ? (
                                    canViewSalesReturns ? (
                                        <Link
                                            id={`purchase-return-sales-case-link-${seg}`}
                                            href={`/sales/returns?tab=sales&q=${encodeURIComponent(row.salesReturnNo)}`}
                                            className="num text-xs text-primary underline-offset-2 hover:underline"
                                        >
                                            · 关联售后 {row.salesReturnNo}
                                        </Link>
                                    ) : (
                                        <span className="num text-xs text-muted-foreground">
                                            · 关联售后 {row.salesReturnNo}
                                        </span>
                                    )
                                ) : null}
                            </div>
                            <p className="num text-xs text-muted-foreground">
                                共 {row.lines.length} 条明细 · 退货数量{" "}
                                {totalQty}
                                {debit != null ? (
                                    <>
                                        {row.debitPostedAmount != null
                                            ? " · 已冲减 "
                                            : " · 拟冲减 "}
                                        <MoneyValue value={debit} />
                                    </>
                                ) : null}
                                {row.createdAt
                                    ? ` · 创建于 ${formatDateTime(row.createdAt, "default")}`
                                    : ""}
                            </p>
                        </div>
                        <div className="flex flex-wrap items-center gap-2">
                            <BusinessStatusBadge
                                context="list"
                                label={row.statusLabel}
                                tone={row.statusTone}
                            />
                            {onPreview ? (
                                <Button
                                    id={`purchase-return-preview-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.subtleButton
                                    }
                                    onClick={() => onPreview(row)}
                                >
                                    详情
                                </Button>
                            ) : null}
                            {showEditDraft && onEditDraft ? (
                                <Button
                                    id={`purchase-return-edit-draft-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.subtleButton
                                    }
                                    onClick={() => onEditDraft(row)}
                                >
                                    编辑草稿
                                </Button>
                            ) : null}
                            {showSubmit && onSubmitApproval ? (
                                <Button
                                    id={`purchase-return-submit-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => onSubmitApproval(row)}
                                >
                                    {row.status === "rejected"
                                        ? "重新提交审批"
                                        : "提交审批"}
                                </Button>
                            ) : null}
                            {showCancelApproval && onCancelApproval ? (
                                <Button
                                    id={`purchase-return-cancel-approval-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.quietDangerButton
                                    }
                                    onClick={() => onCancelApproval(row)}
                                >
                                    撤回审批
                                </Button>
                            ) : null}
                            {showOutbound ? (
                                <Button
                                    id={`purchase-return-outbound-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => onOutbound?.(row)}
                                >
                                    执行退货出库
                                </Button>
                            ) : null}
                            {showComplete ? (
                                <Button
                                    id={`purchase-return-complete-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="outline"
                                    onClick={() => onComplete?.(row)}
                                >
                                    完成退货单
                                </Button>
                            ) : null}
                            {showVoid ? (
                                <Button
                                    id={`purchase-return-void-open-${seg}`}
                                    type="button"
                                    size="sm"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.quietDangerButton
                                    }
                                    onClick={() => onVoid?.(row)}
                                >
                                    作废
                                </Button>
                            ) : null}
                        </div>
                    </li>
                )
            })}
        </ul>
    )
}

function mergeDirectReturnTasks(
    mine: readonly WorkItemDto[] | undefined,
    managed: readonly WorkItemDto[] | undefined,
): WorkItemDto[] {
    const seen = new Set<string>()
    const merged: WorkItemDto[] = []
    for (const item of [...(mine ?? []), ...(managed ?? [])]) {
        if (seen.has(item.id)) continue
        seen.add(item.id)
        merged.push(item)
    }
    return merged
}

/**
 * 采购单详情的关联采购退货。按原采购单查询，
 * 支持新建采购退货、审批提交/撤回、编辑草稿、仓储出库与完成/作废。
 */
export function PurchaseReturnOrderRelatedSection({
    purchaseOrderId,
    order,
}: {
    purchaseOrderId: string
    order?: PurchaseOrderCenterView
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "purchase_return_order:list")
    const canCreate = hasPermission(permissions, "purchase_return_order:create")
    const canSubmit = hasPermission(permissions, "purchase_return_order:submit")
    const canCancelApproval = hasPermission(
        permissions,
        "purchase_return_order:cancel_approval",
    )
    const canOutbound = hasPermission(
        permissions,
        "purchase_return_order:outbound",
    )
    const canComplete = hasPermission(
        permissions,
        "purchase_return_order:complete",
    )
    const canVoid = hasPermission(permissions, "purchase_return_order:void")
    const canListTasks = hasPermission(permissions, "work_item:list")
    const hasPendingDirectReturns = Boolean(
        order?.pendingDirectReturnNumbers?.length,
    )

    const mineTaskParams = {
        scope: "mine",
        purchaseOrderIds: purchaseOrderId,
        workItemType: "PURCHASE_DIRECT_RETURN",
        timezone: "Asia/Shanghai",
        pageSize: 10,
    } as const
    const managedTaskParams = {
        scope: "managed",
        purchaseOrderIds: purchaseOrderId,
        workItemType: "PURCHASE_DIRECT_RETURN",
        timezone: "Asia/Shanghai",
        pageSize: 10,
    } as const
    const directMineTasks = useQuery({
        queryKey: workItemKeys.list(mineTaskParams),
        queryFn: () => listWorkItems(mineTaskParams),
        enabled: hasPendingDirectReturns && canListTasks,
    })
    const directManagedTasks = useQuery({
        queryKey: workItemKeys.list(managedTaskParams),
        queryFn: () => listWorkItems(managedTaskParams),
        enabled: hasPendingDirectReturns && canListTasks,
        retry: false,
    })
    const directTasks = useMemo(
        () =>
            mergeDirectReturnTasks(
                directMineTasks.data?.items,
                directManagedTasks.data?.items,
            ),
        [directMineTasks.data?.items, directManagedTasks.data?.items],
    )

    const query = usePurchaseReturnOrdersQuery(purchaseOrderId, canList)
    const [createOpen, setCreateOpen] = useState(false)
    const [previewTarget, setPreviewTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [editDraftTarget, setEditDraftTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [submitTarget, setSubmitTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [cancelApprovalTarget, setCancelApprovalTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [outboundTarget, setOutboundTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<PurchaseReturnOrderRow | null>(
        null,
    )

    const isWarehousePo =
        order?.header.fulfillmentResponsibility === "WAREHOUSE"
    const canCreateForOrder = Boolean(
        order &&
        canCreate &&
        order.currentContent.source === "REVISION" &&
        (order.identity.status === "EFFECTIVE" ||
            order.identity.status === "PARTIAL" ||
            order.identity.status === "COMPLETED") &&
        order.currentContent.lines.some(
            (line) =>
                line.lineType === "ITEM_SERVICE" &&
                Boolean(line.skuId) &&
                Boolean(line.quantity),
        ),
    )

    return (
        <DetailRecordSection
            width="form"
            title="采购退货"
            count={canList ? query.data?.length : undefined}
            description={
                isWarehousePo
                    ? "采购退货单需经审批流程通过后方可执行公司仓出库或财务冲减。"
                    : "供应商直发或不发生实物退回的采购退货单需经审批流程通过后生效。"
            }
            action={
                canCreateForOrder ? (
                    <Button
                        id="purchase-return-create-open"
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => setCreateOpen(true)}
                    >
                        新建采购退货单
                    </Button>
                ) : undefined
            }
        >
            {hasPendingDirectReturns && order?.pendingDirectReturnNumbers ? (
                <Alert variant="warning">
                    <AlertTitle>待核实供应商收货</AlertTitle>
                    <AlertDescription className="space-y-2">
                        <ul className="flex flex-wrap gap-x-3 gap-y-1">
                            {order.pendingDirectReturnNumbers.map((number) => (
                                <li
                                    key={number}
                                    className="num text-body-compact font-medium"
                                >
                                    {number}
                                </li>
                            ))}
                        </ul>
                        {directTasks.length > 0 ? (
                            <div className="flex flex-wrap items-center gap-2 pt-0.5">
                                {directTasks.map((task) => {
                                    const ownerLabel =
                                        task.owner_user?.display_name ??
                                        task.owner_role_label ??
                                        undefined
                                    return (
                                        <Button
                                            key={task.id}
                                            id={`purchase-direct-return-task-${toAutomationIdSegment(task.id)}`}
                                            size="sm"
                                            variant="outline"
                                            render={
                                                <Link
                                                    href={buildWorkspaceDetailHref(
                                                        "tasks",
                                                        task.id,
                                                    )}
                                                />
                                            }
                                        >
                                            {task.impact_summary ||
                                                "核实供应商收货"}
                                            {ownerLabel
                                                ? `（${ownerLabel}）`
                                                : ""}
                                        </Button>
                                    )
                                })}
                            </div>
                        ) : null}
                    </AlertDescription>
                </Alert>
            ) : null}
            {profileQuery.isPending || (canList && query.isPending) ? (
                <div
                    role="status"
                    aria-label="正在加载采购退货"
                    className="space-y-2 py-2"
                >
                    <Skeleton className="h-10 w-full" />
                    <Skeleton className="h-10 w-4/5" />
                </div>
            ) : null}
            {!profileQuery.isPending && canList && query.isError ? (
                <BusinessFailureState
                    title="采购退货暂无法加载"
                    error={query.error}
                    action={
                        <Button
                            id="procurement-orders-detail-returns-retry"
                            type="button"
                            variant="ghost"
                            size="sm"
                            className={detailWorkspaceStyles.subtleButton}
                            onClick={() => void query.refetch()}
                        >
                            重新加载
                        </Button>
                    }
                />
            ) : null}
            {!profileQuery.isPending && canList && query.isSuccess ? (
                <PurchaseReturnOrderSection
                    returns={query.data}
                    canOutbound={canOutbound}
                    canComplete={canComplete}
                    canVoid={canVoid}
                    canSubmit={canSubmit}
                    canCancelApproval={canCancelApproval}
                    canViewSalesReturns={hasPermission(
                        permissions,
                        "sales_return_case:list",
                    )}
                    onPreview={setPreviewTarget}
                    onEditDraft={setEditDraftTarget}
                    onSubmitApproval={setSubmitTarget}
                    onCancelApproval={setCancelApprovalTarget}
                    onOutbound={setOutboundTarget}
                    onComplete={setCompleteTarget}
                    onVoid={setVoidTarget}
                />
            ) : null}

            <PurchaseReturnOrderPreviewSheet
                row={previewTarget}
                open={previewTarget !== null}
                onOpenChange={(nextOpen) => {
                    if (!nextOpen) setPreviewTarget(null)
                }}
                canSubmit={canSubmit}
                canCancelApproval={canCancelApproval}
                canOutbound={canOutbound}
                canComplete={canComplete}
                canVoid={canVoid}
                onEditDraft={(target) => {
                    setPreviewTarget(null)
                    setEditDraftTarget(target)
                }}
                onSubmitApproval={(target) => {
                    setPreviewTarget(null)
                    setSubmitTarget(target)
                }}
                onCancelApproval={(target) => {
                    setPreviewTarget(null)
                    setCancelApprovalTarget(target)
                }}
                onOutbound={(target) => {
                    setPreviewTarget(null)
                    setOutboundTarget(target)
                }}
                onComplete={(target) => {
                    setPreviewTarget(null)
                    setCompleteTarget(target)
                }}
                onVoid={(target) => {
                    setPreviewTarget(null)
                    setVoidTarget(target)
                }}
            />

            <PurchaseReturnDraftEditDialog
                target={editDraftTarget}
                onClose={() => setEditDraftTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货草稿已更新",
                        description: `${row.purchaseReturnNo} 草稿修改已保存。`,
                    })
                }
            />

            <PurchaseReturnSubmitDialog
                target={submitTarget}
                onClose={() => setSubmitTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已提交审批",
                        description: `${row.purchaseReturnNo} 已进入审批流程。`,
                    })
                }
            />

            <PurchaseReturnCancelApprovalDialog
                target={cancelApprovalTarget}
                onClose={() => setCancelApprovalTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货审批已撤回",
                        description: `${row.purchaseReturnNo} 已退回草稿。`,
                    })
                }
            />

            {order ? (
                <CreatePurchaseReturnOrderDialog
                    open={createOpen}
                    order={order}
                    existingReturns={query.data ?? []}
                    onClose={() => setCreateOpen(false)}
                    onSucceeded={(row) =>
                        toast.add({
                            type: "success",
                            title: "已创建采购退货单",
                            description: `${row.purchaseReturnNo}（${row.statusLabel}）`,
                        })
                    }
                />
            ) : null}

            <OutboundPurchaseReturnOrderDialog
                target={outboundTarget}
                onClose={() => setOutboundTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "退货出库已完成",
                        description: `${row.purchaseReturnNo} 已扣减仓库可用库存。`,
                    })
                }
            />

            <CompletePurchaseReturnOrderDialog
                target={completeTarget}
                onClose={() => setCompleteTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已完成",
                        description: `${row.purchaseReturnNo} 已办结。`,
                    })
                }
            />

            <VoidPurchaseReturnOrderDialog
                target={voidTarget}
                onClose={() => setVoidTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已作废",
                        description: `${row.purchaseReturnNo} 已作废。`,
                    })
                }
            />
        </DetailRecordSection>
    )
}

/** 全局采购退货队列（用于售后与异常工作台）。 */
export function PurchaseReturnOrdersQueueSection({
    statusFilter,
    purchaseReturnNoSearch,
    page: controlledPage,
    pageSize = DEFAULT_QUEUE_PAGE_SIZE,
    onPageChange,
}: {
    statusFilter?: string
    purchaseReturnNoSearch?: string
    page?: number
    pageSize?: number
    onPageChange?: (page: number) => void
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "purchase_return_order:list")
    const canSubmit = hasPermission(permissions, "purchase_return_order:submit")
    const canCancelApproval = hasPermission(
        permissions,
        "purchase_return_order:cancel_approval",
    )
    const canOutbound = hasPermission(
        permissions,
        "purchase_return_order:outbound",
    )
    const canComplete = hasPermission(
        permissions,
        "purchase_return_order:complete",
    )
    const canVoid = hasPermission(permissions, "purchase_return_order:void")

    const [internalPage, setInternalPage] = useState(1)
    useEffect(() => {
        setInternalPage(1)
    }, [statusFilter, purchaseReturnNoSearch])

    const currentPage = controlledPage ?? internalPage
    const setPage = (next: number) => {
        if (onPageChange) {
            onPageChange(next)
        } else {
            setInternalPage(next)
        }
    }

    const query = usePurchaseReturnOrdersQueueQuery(
        {
            status: statusFilter || undefined,
            purchaseReturnNo: purchaseReturnNoSearch || undefined,
            page: currentPage,
            pageSize,
        },
        !profileQuery.isPending && canList,
    )
    const [previewTarget, setPreviewTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [editDraftTarget, setEditDraftTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [submitTarget, setSubmitTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [cancelApprovalTarget, setCancelApprovalTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [outboundTarget, setOutboundTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<PurchaseReturnOrderRow | null>(
        null,
    )

    if (profileQuery.isPending) {
        return (
            <div
                role="status"
                aria-label="正在加载采购退货权限与队列"
                className="space-y-2 py-2"
            >
                <Skeleton className="h-10 w-full" />
                <Skeleton className="h-10 w-4/5" />
            </div>
        )
    }

    if (!canList) {
        return (
            <p className="py-4 text-xs text-muted-foreground">
                当前账号没有查看采购退货单的权限。
            </p>
        )
    }

    const rows = query.data?.rows ?? []
    const total = query.data?.total ?? rows.length
    const totalPages = Math.max(1, Math.ceil(total / pageSize))

    return (
        <div className="space-y-3">
            {query.isPending ? (
                <div
                    role="status"
                    aria-label="正在加载采购退货队列"
                    className="space-y-2 py-2"
                >
                    <Skeleton className="h-10 w-full" />
                    <Skeleton className="h-10 w-4/5" />
                    <Skeleton className="h-10 w-3/4" />
                </div>
            ) : null}
            {query.isError ? (
                <BusinessFailureState
                    title="采购退货队列暂无法加载"
                    error={query.error}
                    action={
                        <Button
                            id="purchase-return-queue-retry"
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => void query.refetch()}
                        >
                            重新加载
                        </Button>
                    }
                />
            ) : null}
            {query.isSuccess ? (
                <>
                    <PurchaseReturnOrderSection
                        returns={rows}
                        canOutbound={canOutbound}
                        canComplete={canComplete}
                        canVoid={canVoid}
                        canSubmit={canSubmit}
                        canCancelApproval={canCancelApproval}
                        showPurchaseOrderLink
                        canViewSalesReturns={hasPermission(
                            permissions,
                            "sales_return_case:list",
                        )}
                        onPreview={setPreviewTarget}
                        onEditDraft={setEditDraftTarget}
                        onSubmitApproval={setSubmitTarget}
                        onCancelApproval={setCancelApprovalTarget}
                        onOutbound={setOutboundTarget}
                        onComplete={setCompleteTarget}
                        onVoid={setVoidTarget}
                    />
                    {total > pageSize || currentPage > 1 ? (
                        <div className="flex flex-wrap items-center justify-end gap-2 text-xs text-muted-foreground">
                            <span className="num">共 {total} 单</span>
                            <Button
                                id="purchase-return-queue-previous"
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={detailWorkspaceStyles.subtleButton}
                                disabled={currentPage <= 1}
                                onClick={() => setPage(currentPage - 1)}
                            >
                                上一页
                            </Button>
                            <span className="num">
                                第 {currentPage} / {totalPages} 页
                            </span>
                            <Button
                                id="purchase-return-queue-next"
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={detailWorkspaceStyles.subtleButton}
                                disabled={currentPage >= totalPages}
                                onClick={() => setPage(currentPage + 1)}
                            >
                                下一页
                            </Button>
                        </div>
                    ) : null}
                </>
            ) : null}

            <PurchaseReturnOrderPreviewSheet
                row={previewTarget}
                open={previewTarget !== null}
                onOpenChange={(nextOpen) => {
                    if (!nextOpen) setPreviewTarget(null)
                }}
                canSubmit={canSubmit}
                canCancelApproval={canCancelApproval}
                canOutbound={canOutbound}
                canComplete={canComplete}
                canVoid={canVoid}
                onEditDraft={(target) => {
                    setPreviewTarget(null)
                    setEditDraftTarget(target)
                }}
                onSubmitApproval={(target) => {
                    setPreviewTarget(null)
                    setSubmitTarget(target)
                }}
                onCancelApproval={(target) => {
                    setPreviewTarget(null)
                    setCancelApprovalTarget(target)
                }}
                onOutbound={(target) => {
                    setPreviewTarget(null)
                    setOutboundTarget(target)
                }}
                onComplete={(target) => {
                    setPreviewTarget(null)
                    setCompleteTarget(target)
                }}
                onVoid={(target) => {
                    setPreviewTarget(null)
                    setVoidTarget(target)
                }}
            />

            <PurchaseReturnDraftEditDialog
                target={editDraftTarget}
                onClose={() => setEditDraftTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货草稿已更新",
                        description: `${row.purchaseReturnNo} 草稿修改已保存。`,
                    })
                }
            />

            <PurchaseReturnSubmitDialog
                target={submitTarget}
                onClose={() => setSubmitTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已提交审批",
                        description: `${row.purchaseReturnNo} 已进入审批流程。`,
                    })
                }
            />

            <PurchaseReturnCancelApprovalDialog
                target={cancelApprovalTarget}
                onClose={() => setCancelApprovalTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货审批已撤回",
                        description: `${row.purchaseReturnNo} 已退回草稿。`,
                    })
                }
            />

            <OutboundPurchaseReturnOrderDialog
                target={outboundTarget}
                onClose={() => setOutboundTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "退货出库已完成",
                        description: `${row.purchaseReturnNo} 已扣减仓库可用库存。`,
                    })
                }
            />

            <CompletePurchaseReturnOrderDialog
                target={completeTarget}
                onClose={() => setCompleteTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已完成",
                        description: `${row.purchaseReturnNo} 已办结。`,
                    })
                }
            />

            <VoidPurchaseReturnOrderDialog
                target={voidTarget}
                onClose={() => setVoidTarget(null)}
                onSucceeded={(row) =>
                    toast.add({
                        type: "success",
                        title: "采购退货单已作废",
                        description: `${row.purchaseReturnNo} 已作废。`,
                    })
                }
            />
        </div>
    )
}
