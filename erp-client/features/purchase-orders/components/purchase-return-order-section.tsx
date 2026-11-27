"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import { useStore } from "@tanstack/react-form"
import { useQuery } from "@tanstack/react-query"
import { TriangleAlertIcon } from "lucide-react"
import { z } from "zod"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailFormGrid,
    DetailInlineTable,
    FormalActionConfirmDialog,
    OptionCombobox,
    ReasonTextareaField,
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
import { useAccountProfileQuery } from "@/features/auth/queries"
import { WarehouseSearchCombobox } from "@/features/entity-selectors/components/warehouse-search-combobox"
import {
    useCompletePurchaseReturnOrderMutation,
    useCreatePurchaseReturnOrderMutation,
    useOutboundPurchaseReturnOrderMutation,
    usePurchaseReturnOrdersQuery,
    usePurchaseReturnOrdersQueueQuery,
    useVoidPurchaseReturnOrderMutation,
} from "@/features/purchase-orders/hooks/use-purchase-return-orders-query"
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
import { formatDateTime } from "@/lib/datetime"
import {
    clampZeroFixed,
    compactFixed,
    compareDecimal,
    parseDecimal,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { buildWorkspaceDetailHref } from "@/lib/workspace-detail-href"
import { PurchaseOrderDetailSection as DetailRecordSection } from "./purchase-order-detail-section"

const NOTE_MAX_LENGTH = 500
const DEFAULT_QUEUE_PAGE_SIZE = 20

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
        (row.status === "pending_execution" || row.status === "draft")
    )
}

function canCompleteReturn(row: PurchaseReturnOrderRow): boolean {
    return (
        row.returnMode === "company_warehouse_to_supplier" &&
        row.status === "returned"
    )
}

function canVoidReturn(row: PurchaseReturnOrderRow): boolean {
    return (
        row.returnMode === "company_warehouse_to_supplier" &&
        (row.status === "draft" || row.status === "pending_execution")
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
): string {
    const fulfillmentLine = order.fulfillmentQuantities?.find(
        (item) => item.lineId === lineId,
    )
    let baseBound = orderedQty
    if (fulfillmentLine?.inboundQuantity != null) {
        try {
            baseBound =
                compareDecimal(fulfillmentLine.inboundQuantity, orderedQty, 6) <
                0
                    ? fulfillmentLine.inboundQuantity
                    : orderedQty
        } catch {
            baseBound = orderedQty
        }
    } else if (!isPositiveDecimal(order.fulfillmentSummary.inboundQty)) {
        return "0"
    }

    const priorReturnedQuantities = existingReturns
        .filter((row) => row.status !== "voided")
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
                    ),
                })),
        [order, existingReturns],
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
                    warehouseId: z
                        .string()
                        .trim()
                        .min(1, "请选择退货出库的公司仓库"),
                    salesReturnCaseId: z.string(),
                    salesReturnNo: z
                        .string()
                        .max(64, "关联销售售后单号不能超过 64 位"),
                    quantities: z.array(
                        z.object({
                            lineId: z.string(),
                            quantity: z.string(),
                        }),
                    ),
                })
                .superRefine((value, ctx) => {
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
            warehouseId: order.header.targetWarehouseId ?? "",
            salesReturnCaseId: "",
            salesReturnNo: "",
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
                    warehouseId: value.warehouseId.trim(),
                }))

            try {
                const created = await mutation.mutateAsync({
                    purchaseOrderId: order.identity.purchaseOrderId,
                    salesReturnCaseId:
                        value.salesReturnCaseId.trim() || undefined,
                    salesReturnNo: value.salesReturnCaseId.trim()
                        ? undefined
                        : value.salesReturnNo.trim() || undefined,
                    returnMode: "company_warehouse_to_supplier",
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
        form.reset({
            warehouseId: order.header.targetWarehouseId ?? "",
            salesReturnCaseId: "",
            salesReturnNo: "",
            quantities: eligibleLines.map((line) => ({
                lineId: line.lineId,
                quantity: "",
            })),
        })
        setSubmitError(null)
    }, [open, order.header.targetWarehouseId, eligibleLines, form])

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
                    <DialogTitle>新建公司仓退供应商单</DialogTitle>
                    <DialogDescription>
                        采购单{" "}
                        <span className="num">
                            {order.identity.purchaseNo ?? "当前采购单"}
                        </span>{" "}
                        ·
                        提交后自动进入「待执行」，由仓储执行退货出库并扣减仓库可用库存。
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
                                                仓储执行退货出库时将从此仓库扣减对应商品可用库存。
                                            </FieldDescription>
                                            {isInvalid ? (
                                                <FieldError errors={errors} />
                                            ) : null}
                                        </Field>
                                    )
                                }}
                            </form.AppField>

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
                        <form.AppForm>
                            <form.SubmitButton
                                id="purchase-return-create-submit"
                                size="sm"
                                loading={busy}
                                label="确认创建"
                            />
                        </form.AppForm>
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
        defaultValues: { note: "" },
        validators: { onChange: outboundSchema },
        onSubmit: async ({ value }) => {
            if (!target) return
            setSubmitError(null)
            try {
                const updated = await mutation.mutateAsync({
                    id: target.purchaseReturnOrderId,
                    expectedVersion: target.version,
                    note: value.note.trim() || undefined,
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
        form.reset({ note: "" })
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

/**
 * 采购退货列表。PurchaseReturnOrder 为 NO_APPROVAL，
 * 只展示退货事实、执行分工态与仓储退货出库/完成/作废动作，不接入通用审批区。
 * PENDING_EXECUTION 渲染为「待执行」，不得当作审批复核。
 */
export function PurchaseReturnOrderSection({
    returns,
    canOutbound = false,
    canComplete = false,
    canVoid = false,
    showPurchaseOrderLink = false,
    canViewSalesReturns = false,
    onOutbound,
    onComplete,
    onVoid,
}: {
    returns: readonly PurchaseReturnOrderRow[]
    canOutbound?: boolean
    canComplete?: boolean
    canVoid?: boolean
    showPurchaseOrderLink?: boolean
    canViewSalesReturns?: boolean
    onOutbound?: (row: PurchaseReturnOrderRow) => void
    onComplete?: (row: PurchaseReturnOrderRow) => void
    onVoid?: (row: PurchaseReturnOrderRow) => void
}) {
    if (returns.length === 0) {
        return (
            <BusinessEmptyState
                kind="no-data"
                title="暂无采购退货单"
                description="公司仓退供应商或客户直退供应商记录会汇总在此。"
            />
        )
    }

    return (
        <ul className="divide-y divide-border/60 border-y border-border/60">
            {returns.map((row) => {
                const seg = toAutomationIdSegment(row.purchaseReturnOrderId)
                const totalQty = summarizeReturnQuantity(row)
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
 * 支持发起公司仓退供应商单、仓储执行退货出库与完成/作废；不嵌入通用审批区。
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
    const [outboundTarget, setOutboundTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<PurchaseReturnOrderRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<PurchaseReturnOrderRow | null>(
        null,
    )

    const isWarehousePo =
        order?.header.fulfillmentResponsibility === "WAREHOUSE"
    const warehouseHasStock = order ? hasWarehouseReceipts(order) : false
    const canCreateForOrder = Boolean(
        order &&
        canCreate &&
        isWarehousePo &&
        warehouseHasStock &&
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
                    ? "公司仓退供应商单由采购在已入库数量内建立并进入待执行，仓储执行出库后扣减可用库存。"
                    : "供应商直发采购单不走公司仓退库，相关客户直退供应商记录与待核实任务会汇总在此。"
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
                        新建公司仓退供应商单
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
                    canViewSalesReturns={hasPermission(
                        permissions,
                        "sales_return_case:list",
                    )}
                    onOutbound={setOutboundTarget}
                    onComplete={setCompleteTarget}
                    onVoid={setVoidTarget}
                />
            ) : null}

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

/** 全局采购退货出库队列（用于售后与异常工作台）。 */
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
                        showPurchaseOrderLink
                        canViewSalesReturns={hasPermission(
                            permissions,
                            "sales_return_case:list",
                        )}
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
