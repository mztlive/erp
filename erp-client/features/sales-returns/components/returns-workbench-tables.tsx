"use client"

import Link from "next/link"
import type { ColumnDef } from "@tanstack/react-table"
import {
    BanIcon,
    CheckCircle2Icon,
    EyeIcon,
    PackageCheckIcon,
    PencilIcon,
    SendIcon,
    TruckIcon,
    Undo2Icon,
} from "lucide-react"

import {
    BusinessStatusBadge,
    QuantityValue,
    TableEmptyCell,
    TableIdentityCell,
    TableRowActions,
    TableTextCell,
    type TableRowAction,
} from "@/components/business"
import { StatusBadge } from "@/components/ui/status-badge"
import type { PurchaseReturnOrderRow } from "@/features/purchase-orders/types"
import type { SalesReturnCaseRow } from "@/features/sales-orders/api/sales-return-cases"
import { isPositiveQty } from "@/features/sales-orders/lib/acceptance-model"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { compactFixed, compareDecimal, sumFixed } from "@/lib/fixed-decimal"
import {
    hasPendingWarehouseInspection,
    isLegacySalesReturnCase,
    type SalesReturnWorkbenchRow,
} from "../api/sales-returns-workbench"

function summarizeRequestedQty(row: SalesReturnWorkbenchRow): {
    total: string
    unit: string
    multiUnit: boolean
} {
    if (row.lines.length === 0) {
        return { total: "0", unit: "", multiUnit: false }
    }
    const units = new Set(row.lines.map((line) => (line.unit ?? "").trim()))
    const singleUnit = units.size === 1 ? [...units][0] : ""
    try {
        const total = compactFixed(
            sumFixed(
                row.lines.map((line) => line.requestedQuantity),
                { maxScale: 6, outputScale: 6 },
            ),
        )
        return { total, unit: singleUnit, multiUnit: units.size > 1 }
    } catch {
        return { total: String(row.lines.length), unit: "行", multiUnit: true }
    }
}

function summarizePurchaseReturnQty(row: PurchaseReturnOrderRow): string {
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

export function buildSalesReturnColumns({
    canInspect,
    canReship,
    canComplete,
    canVoid,
    canSubmit = false,
    canCancelApproval = false,
    canViewPurchaseOrder = false,
    onPreview,
    onEditDraft,
    onSubmitApproval,
    onCancelApproval,
    onInspect,
    onReship,
    onComplete,
    onVoid,
}: {
    canInspect: boolean
    canReship: boolean
    canComplete: boolean
    canVoid: boolean
    canSubmit?: boolean
    canCancelApproval?: boolean
    canViewPurchaseOrder?: boolean
    onPreview: (row: SalesReturnWorkbenchRow) => void
    onEditDraft?: (row: SalesReturnCaseRow) => void
    onSubmitApproval?: (row: SalesReturnCaseRow) => void
    onCancelApproval?: (row: SalesReturnCaseRow) => void
    onInspect: (row: SalesReturnCaseRow) => void
    onReship: (row: SalesReturnCaseRow) => void
    onComplete: (row: SalesReturnCaseRow) => void
    onVoid: (row: SalesReturnCaseRow) => void
}): ColumnDef<SalesReturnWorkbenchRow>[] {
    return [
        {
            id: "returnNo",
            header: "售后处理单",
            meta: { label: "售后处理单", width: "default" },
            cell: ({ row }) => {
                const item = row.original
                const batchLabel = item.applicationBatchId
                    ? item.siblingCases.length > 0
                        ? `同批 ${item.siblingCases.length + 1} 单`
                        : "同批拆单"
                    : null
                return (
                    <TableIdentityCell
                        className="max-w-52"
                        primary={
                            <span className="inline-flex min-w-0 items-center gap-1.5">
                                <span className="num truncate">
                                    {item.returnNo}
                                </span>
                                {batchLabel ? (
                                    <StatusBadge
                                        tone="info"
                                        label={batchLabel}
                                        className="shrink-0"
                                    />
                                ) : null}
                            </span>
                        }
                        primaryTitle={
                            batchLabel
                                ? `${item.returnNo}（${batchLabel}）`
                                : item.returnNo
                        }
                        secondary={`${item.caseTypeLabel} · ${item.resolutionModeLabel}`}
                    />
                )
            },
        },
        {
            id: "status",
            header: "状态",
            meta: { label: "状态", width: "status" },
            cell: ({ row }) => (
                <BusinessStatusBadge
                    context="list"
                    label={row.original.statusLabel}
                    tone={row.original.statusTone}
                />
            ),
        },
        {
            id: "salesOrder",
            header: "原销售单 / 客户",
            meta: { label: "原销售单 / 客户", width: "default" },
            cell: ({ row }) => {
                const item = row.original
                const seg = toAutomationIdSegment(item.id)
                const primary = item.canViewSalesOrder ? (
                    <Link
                        id={`sales-return-case-${seg}-order-link`}
                        href={`/sales/orders/${encodeURIComponent(item.salesOrderId)}?section=returns`}
                        onClick={(event) => event.stopPropagation()}
                        className="num text-primary underline-offset-2 hover:underline"
                    >
                        {item.salesOrderNo || "查看原销售单"}
                    </Link>
                ) : (
                    <span
                        id={`sales-return-case-${seg}-order-no`}
                        className="num text-foreground/90"
                    >
                        {item.salesOrderNo || "—"}
                    </span>
                )
                return (
                    <TableIdentityCell
                        className="max-w-40"
                        primary={primary}
                        primaryTitle={item.salesOrderNo || undefined}
                        secondary={item.customerName || undefined}
                        secondaryTitle={item.customerName || undefined}
                    />
                )
            },
        },
        {
            id: "procurementSource",
            header: "采购来源",
            meta: { label: "采购来源", width: "default" },
            cell: ({ row }) => {
                const item = row.original
                if (
                    !item.sourcePurchaseOrderId &&
                    !item.sourcePurchaseOrderNo
                ) {
                    return (
                        <TableIdentityCell
                            className="max-w-40"
                            primary={
                                <span className="text-muted-foreground">
                                    自有库存
                                </span>
                            }
                            primaryTitle="自有库存"
                        />
                    )
                }
                const seg = toAutomationIdSegment(item.id)
                const primary =
                    canViewPurchaseOrder && item.sourcePurchaseOrderId ? (
                        <Link
                            id={`sales-return-case-${seg}-po-link`}
                            href={`/procurement/orders/${encodeURIComponent(item.sourcePurchaseOrderId)}`}
                            onClick={(event) => event.stopPropagation()}
                            className="num text-primary underline-offset-2 hover:underline"
                        >
                            {item.sourcePurchaseOrderNo || "查看原采购单"}
                        </Link>
                    ) : (
                        <span
                            id={`sales-return-case-${seg}-po-no`}
                            className="num text-foreground/90"
                        >
                            {item.sourcePurchaseOrderNo || "关联采购单"}
                        </span>
                    )
                const ownerOrSupplier = item.sourceProcurementOwnerName
                    ? `采购：${item.sourceProcurementOwnerName}`
                    : item.sourceSupplierName || undefined
                return (
                    <TableIdentityCell
                        className="max-w-40"
                        primary={primary}
                        primaryTitle={item.sourcePurchaseOrderNo || undefined}
                        secondary={ownerOrSupplier}
                        secondaryTitle={ownerOrSupplier}
                    />
                )
            },
        },
        {
            id: "goods",
            header: "异常商品明细",
            meta: { label: "异常商品明细", width: "flex" },
            cell: ({ row }) => {
                const item = row.original
                const firstLine = item.lines[0]
                if (!firstLine) return <TableEmptyCell />
                const primary = firstLine.productName?.trim() || "售后商品"
                const spec =
                    firstLine.specification &&
                    firstLine.specification !== "无规格"
                        ? firstLine.specification
                        : undefined
                const secondaryParts = [
                    spec,
                    item.lines.length > 1
                        ? `共 ${item.lines.length} 行`
                        : undefined,
                    item.evidenceAttachmentIds.length > 0
                        ? `附件 ${item.evidenceAttachmentIds.length}`
                        : undefined,
                ].filter(Boolean)
                return (
                    <TableIdentityCell
                        primary={primary}
                        secondary={
                            secondaryParts.length > 0
                                ? secondaryParts.join(" · ")
                                : undefined
                        }
                    />
                )
            },
        },
        {
            id: "returnRoute",
            header: "退货路径",
            meta: { label: "退货路径", width: "rate" },
            cell: ({ row }) => (
                <TableTextCell
                    value={row.original.returnRouteLabel}
                    clamp={1}
                />
            ),
        },
        {
            id: "quantity",
            header: "申请数量",
            meta: {
                label: "申请数量",
                width: "rate",
                align: "end",
                numeric: true,
            },
            cell: ({ row }) => {
                const item = row.original
                const summary = summarizeRequestedQty(item)
                return (
                    <div className="flex flex-col items-end">
                        <QuantityValue
                            value={summary.total}
                            unit={
                                summary.multiUnit ? "（多单位）" : summary.unit
                            }
                        />
                        {item.lines.length > 1 ? (
                            <span className="num text-xs text-muted-foreground">
                                {item.lines.length} 行
                            </span>
                        ) : null}
                    </div>
                )
            },
        },
        {
            id: "discoveredAt",
            header: "发现时间",
            meta: { label: "发现时间", width: "status", numeric: true },
            cell: ({ row }) => {
                const ts = row.original.discoveredAt
                if (!Number.isFinite(ts) || ts <= 0) return <TableEmptyCell />
                return (
                    <span className="num whitespace-nowrap text-xs text-muted-foreground">
                        {formatDateTime(
                            new Date(ts * 1000).toISOString(),
                            "default",
                        )}
                    </span>
                )
            },
        },
        {
            id: "actions",
            header: "操作",
            meta: { label: "操作", width: "actions", align: "end" },
            cell: ({ row }) => {
                const item = row.original
                const seg = toAutomationIdSegment(item.id)
                const isTerminal =
                    item.status === "completed" || item.status === "voided"
                const isUnapproved =
                    item.status === "draft" ||
                    item.status === "in_approval" ||
                    item.status === "rejected"
                const isReship = item.resolutionMode === "reship"
                const hasRemainingReship = item.lines.some((line) =>
                    isPositiveQty(line.remainingReshipQuantity),
                )
                const hasPendingInspect = hasPendingWarehouseInspection(item)
                const hasAnyExecution = item.lines.some(
                    (line) =>
                        (line.receivedQuantity != null &&
                            compareDecimal(line.receivedQuantity, "0", 6) >
                                0) ||
                        isPositiveQty(line.reshippedQuantity),
                )

                const showEditDraft =
                    Boolean(onEditDraft) &&
                    canSubmit &&
                    item.canViewSalesOrder &&
                    (item.status === "draft" || item.status === "rejected")
                const showSubmit =
                    Boolean(onSubmitApproval) &&
                    canSubmit &&
                    item.canViewSalesOrder &&
                    (item.status === "draft" || item.status === "rejected")
                const showCancelApproval =
                    Boolean(onCancelApproval) &&
                    canCancelApproval &&
                    item.canViewSalesOrder &&
                    item.status === "in_approval"
                const showInspect =
                    canInspect &&
                    !isTerminal &&
                    !isUnapproved &&
                    item.returnRoute === "company_warehouse" &&
                    hasPendingInspect
                const showReship =
                    canReship &&
                    !isTerminal &&
                    !isUnapproved &&
                    isReship &&
                    hasRemainingReship
                const showComplete =
                    canComplete &&
                    item.canViewSalesOrder &&
                    !isTerminal &&
                    !isUnapproved &&
                    isLegacySalesReturnCase(item) &&
                    (isReship || item.status !== "processing") &&
                    item.returnRoute !== "direct_to_supplier" &&
                    (item.returnRoute !== "company_warehouse" ||
                        !hasPendingInspect) &&
                    (!isReship || !hasRemainingReship)
                const showVoid =
                    canVoid &&
                    item.canViewSalesOrder &&
                    !isTerminal &&
                    item.status !== "in_approval" &&
                    item.creditPostedAt == null &&
                    item.keepInWarehouseConfirmedAt == null &&
                    !hasAnyExecution &&
                    item.status !== "pending_finance"

                const actions: TableRowAction[] = []
                if (showSubmit && onSubmitApproval) {
                    actions.push({
                        id: `sales-return-case-${seg}-submit`,
                        label:
                            item.status === "rejected"
                                ? "重新提交审批"
                                : "提交审批",
                        icon: SendIcon,
                        placement: "inline",
                        emphasis: "outline",
                        onClick: () => onSubmitApproval(item),
                    })
                }
                if (showInspect) {
                    actions.push({
                        id: `sales-return-case-${seg}-inspect`,
                        label: "退货验收",
                        icon: PackageCheckIcon,
                        placement: "inline",
                        emphasis: "outline",
                        onClick: () => onInspect(item),
                    })
                }
                if (showReship) {
                    actions.push({
                        id: `sales-return-case-${seg}-reship`,
                        label: "执行补发",
                        icon: TruckIcon,
                        placement: "inline",
                        emphasis: showInspect ? undefined : "outline",
                        onClick: () => onReship(item),
                    })
                }
                actions.push({
                    id: `sales-return-case-${seg}-preview`,
                    label: "详情",
                    icon: EyeIcon,
                    placement:
                        showSubmit || showInspect || showReship
                            ? "menu"
                            : "inline",
                    onClick: () => onPreview(item),
                })
                if (showEditDraft && onEditDraft) {
                    actions.push({
                        id: `sales-return-case-${seg}-edit-draft`,
                        label: "编辑草稿",
                        icon: PencilIcon,
                        placement: "menu",
                        onClick: () => onEditDraft(item),
                    })
                }
                if (showCancelApproval && onCancelApproval) {
                    actions.push({
                        id: `sales-return-case-${seg}-cancel-approval`,
                        label: "撤回审批",
                        icon: Undo2Icon,
                        destructive: true,
                        placement: "menu",
                        onClick: () => onCancelApproval(item),
                    })
                }
                if (showComplete) {
                    actions.push({
                        id: `sales-return-case-${seg}-complete`,
                        label: "确认结案",
                        icon: CheckCircle2Icon,
                        placement: "menu",
                        onClick: () => onComplete(item),
                    })
                }
                if (showVoid) {
                    actions.push({
                        id: `sales-return-case-${seg}-void`,
                        label: "作废",
                        icon: BanIcon,
                        destructive: true,
                        placement: "menu",
                        onClick: () => onVoid(item),
                    })
                }

                return (
                    <TableRowActions
                        moreId={`sales-return-case-${seg}-more`}
                        moreLabel={`更多操作：${item.returnNo}`}
                        actions={actions}
                    />
                )
            },
        },
    ]
}

export function buildPurchaseReturnColumns({
    canViewPurchaseOrder,
    canSalesReturns,
    canOutbound,
    canComplete,
    canVoid,
    canSubmit = false,
    canCancelApproval = false,
    onPreview,
    onEditDraft,
    onSubmitApproval,
    onCancelApproval,
    onOutbound,
    onComplete,
    onVoid,
}: {
    canViewPurchaseOrder: boolean
    canSalesReturns: boolean
    canOutbound: boolean
    canComplete: boolean
    canVoid: boolean
    canSubmit?: boolean
    canCancelApproval?: boolean
    onPreview?: (row: PurchaseReturnOrderRow) => void
    onEditDraft?: (row: PurchaseReturnOrderRow) => void
    onSubmitApproval?: (row: PurchaseReturnOrderRow) => void
    onCancelApproval?: (row: PurchaseReturnOrderRow) => void
    onOutbound: (row: PurchaseReturnOrderRow) => void
    onComplete: (row: PurchaseReturnOrderRow) => void
    onVoid: (row: PurchaseReturnOrderRow) => void
}): ColumnDef<PurchaseReturnOrderRow>[] {
    return [
        {
            id: "purchaseReturnNo",
            header: "采购退货单",
            meta: { label: "采购退货单", width: "default" },
            cell: ({ row }) => (
                <TableIdentityCell
                    className="max-w-44"
                    primary={
                        <span className="num">
                            {row.original.purchaseReturnNo}
                        </span>
                    }
                    primaryTitle={row.original.purchaseReturnNo}
                    secondary={row.original.returnModeLabel || undefined}
                />
            ),
        },
        {
            id: "status",
            header: "状态",
            meta: { label: "状态", width: "status" },
            cell: ({ row }) => (
                <BusinessStatusBadge
                    context="list"
                    label={row.original.statusLabel}
                    tone={row.original.statusTone}
                />
            ),
        },
        {
            id: "purchaseOrder",
            header: "原采购单 / 供应商",
            meta: { label: "原采购单 / 供应商", width: "flex" },
            cell: ({ row }) => {
                const item = row.original
                const seg = toAutomationIdSegment(item.purchaseReturnOrderId)
                const primary = canViewPurchaseOrder ? (
                    <Link
                        id={`purchase-return-order-link-${seg}`}
                        href={`/procurement/orders/${encodeURIComponent(item.purchaseOrderId)}`}
                        onClick={(event) => event.stopPropagation()}
                        className="num text-primary underline-offset-2 hover:underline"
                    >
                        {item.purchaseOrderNo || "查看原采购单"}
                    </Link>
                ) : (
                    <span className="num text-foreground/90">
                        {item.purchaseOrderNo || "—"}
                    </span>
                )
                return (
                    <TableIdentityCell
                        primary={primary}
                        primaryTitle={item.purchaseOrderNo || undefined}
                        secondary={item.supplierName || undefined}
                        secondaryTitle={item.supplierName || undefined}
                    />
                )
            },
        },
        {
            id: "salesReturn",
            header: "关联销售售后单",
            meta: { label: "关联销售售后单", width: "default" },
            cell: ({ row }) => {
                const item = row.original
                if (!item.salesReturnNo) return <TableEmptyCell />
                const seg = toAutomationIdSegment(item.purchaseReturnOrderId)
                if (!canSalesReturns) {
                    return (
                        <TableTextCell
                            className="max-w-40"
                            value={item.salesReturnNo}
                            clamp={1}
                            numeric
                        />
                    )
                }
                return (
                    <Link
                        id={`purchase-return-sales-case-link-${seg}`}
                        href={`/sales/returns?tab=sales&q=${encodeURIComponent(item.salesReturnNo)}`}
                        onClick={(event) => event.stopPropagation()}
                        className="num block max-w-40 truncate text-primary underline-offset-2 hover:underline"
                        title={item.salesReturnNo}
                    >
                        {item.salesReturnNo}
                    </Link>
                )
            },
        },
        {
            id: "quantity",
            header: "退货数量",
            meta: {
                label: "退货数量",
                width: "rate",
                align: "end",
                numeric: true,
            },
            cell: ({ row }) => {
                const item = row.original
                return (
                    <div className="flex flex-col items-end">
                        <QuantityValue
                            value={summarizePurchaseReturnQty(item)}
                            unit=""
                        />
                        <span className="num text-xs text-muted-foreground">
                            {item.lines.length} 行
                        </span>
                    </div>
                )
            },
        },
        {
            id: "createdAt",
            header: "创建时间",
            meta: { label: "创建时间", width: "status", numeric: true },
            cell: ({ row }) =>
                row.original.createdAt ? (
                    <span className="num whitespace-nowrap text-xs text-muted-foreground">
                        {formatDateTime(row.original.createdAt, "default")}
                    </span>
                ) : (
                    <TableEmptyCell />
                ),
        },
        {
            id: "actions",
            header: "操作",
            meta: { label: "操作", width: "actions", align: "end" },
            cell: ({ row }) => {
                const item = row.original
                const seg = toAutomationIdSegment(item.purchaseReturnOrderId)
                const showEditDraft =
                    Boolean(onEditDraft) &&
                    canSubmit &&
                    (item.status === "draft" || item.status === "rejected")
                const showSubmit =
                    Boolean(onSubmitApproval) &&
                    canSubmit &&
                    (item.status === "draft" || item.status === "rejected")
                const showCancelApproval =
                    Boolean(onCancelApproval) &&
                    canCancelApproval &&
                    item.status === "in_approval"
                const showOutbound =
                    canOutbound &&
                    item.returnMode === "company_warehouse_to_supplier" &&
                    item.status === "pending_execution"
                const showComplete =
                    canComplete &&
                    item.returnMode === "company_warehouse_to_supplier" &&
                    item.status === "returned"
                const showVoid =
                    canVoid &&
                    (item.status === "draft" ||
                        item.status === "rejected" ||
                        (item.returnMode === "company_warehouse_to_supplier" &&
                            item.status === "pending_execution"))

                const actions: TableRowAction[] = []
                if (showSubmit && onSubmitApproval) {
                    actions.push({
                        id: `purchase-return-submit-open-${seg}`,
                        label:
                            item.status === "rejected"
                                ? "重新提交审批"
                                : "提交审批",
                        icon: SendIcon,
                        placement: "inline",
                        emphasis: "outline",
                        onClick: () => onSubmitApproval(item),
                    })
                }
                if (showOutbound) {
                    actions.push({
                        id: `purchase-return-outbound-open-${seg}`,
                        label: "退货出库",
                        icon: TruckIcon,
                        placement: "inline",
                        emphasis: "outline",
                        onClick: () => onOutbound(item),
                    })
                }
                if (showComplete) {
                    actions.push({
                        id: `purchase-return-complete-open-${seg}`,
                        label: "完成退货",
                        icon: CheckCircle2Icon,
                        placement: "inline",
                        onClick: () => onComplete(item),
                    })
                }
                if (onPreview) {
                    actions.push({
                        id: `purchase-return-preview-open-${seg}`,
                        label: "详情",
                        icon: EyeIcon,
                        placement:
                            showSubmit || showOutbound || showComplete
                                ? "menu"
                                : "inline",
                        onClick: () => onPreview(item),
                    })
                }
                if (showEditDraft && onEditDraft) {
                    actions.push({
                        id: `purchase-return-edit-draft-open-${seg}`,
                        label: "编辑草稿",
                        icon: PencilIcon,
                        placement: "menu",
                        onClick: () => onEditDraft(item),
                    })
                }
                if (showCancelApproval && onCancelApproval) {
                    actions.push({
                        id: `purchase-return-cancel-approval-open-${seg}`,
                        label: "撤回审批",
                        icon: Undo2Icon,
                        destructive: true,
                        placement: "menu",
                        onClick: () => onCancelApproval(item),
                    })
                }
                if (showVoid) {
                    actions.push({
                        id: `purchase-return-void-open-${seg}`,
                        label: "作废",
                        icon: BanIcon,
                        destructive: true,
                        placement: "menu",
                        onClick: () => onVoid(item),
                    })
                }
                if (actions.length === 0) {
                    return <TableEmptyCell />
                }
                return (
                    <TableRowActions
                        moreId={`purchase-return-row-${seg}-more`}
                        moreLabel={`更多操作：${item.purchaseReturnNo}`}
                        actions={actions}
                    />
                )
            },
        },
    ]
}
