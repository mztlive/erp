"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import {
    ArrowUpRightIcon,
    BanIcon,
    CheckIcon,
    ChevronLeftIcon,
    ChevronRightIcon,
    ChevronsLeftIcon,
    ChevronsRightIcon,
    CircleCheckIcon,
    CopyIcon,
    DownloadIcon,
    EyeIcon,
    InfoIcon,
    PlusIcon,
    RefreshCwIcon,
    RotateCcwIcon,
    TriangleAlertIcon,
} from "lucide-react"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailHint,
    DetailInlineTable,
    DetailWorkspaceFact,
    DetailWorkspaceFacts,
    DetailWorkspaceMeta,
    DetailWorkspaceSection,
    MoneyValue,
    OptionCombobox,
    QuantityValue,
    TableEmptyCell,
    TaskRiskSummaryBar,
    UnifiedMaterialViewer,
    detailWorkspaceStyles,
    type MaterialFileItem,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
import { Skeleton } from "@/components/ui/skeleton"
import { StatusBadge } from "@/components/ui/status-badge"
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
import {
    downloadFileAsset,
    fetchFileAssetPreviewBlob,
} from "@/features/file-assets/api/file-assets"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import type {
    SalesReturnCaseRow,
    SalesReturnCaseStatus,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    SalesReturnCancelApprovalDialog,
    SalesReturnCompleteDialog,
    SalesReturnDraftEditDialog,
    SalesReturnReshipDialog,
    SalesReturnSubmitDialog,
    SalesReturnVoidDialog,
    SalesReturnWarehouseInspectDialog,
} from "@/features/sales-orders/components/sales-return-case-action-dialogs"
import { SalesReturnCaseCreateDialog } from "@/features/sales-orders/components/sales-return-case-create-dialog"
import {
    SalesReturnConfirmCreditDialog,
    SalesReturnKeepInWarehouseDialog,
    SalesReturnWaiveSupplierRecoveryDialog,
} from "@/features/sales-orders/components/sales-return-case-disposition-dialogs"
import { useSalesReturnCasesQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { isPositiveQty } from "@/features/sales-orders/lib/acceptance-model"
import { canCreateSalesReturnForOrder } from "@/features/sales-orders/lib/sales-order-detail-permissions"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime, unixSecondsToIsoOrEmpty } from "@/lib/datetime"
import { formatCurrencyFixed } from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { salesReturnActionText } from "@/lib/ui-text"
import { cn } from "@/lib/utils"

type SalesOrderLineMeta = {
    name: string
    spec?: string
    unitName?: string
}

type EvidenceViewerState = {
    files: readonly MaterialFileItem[]
    activeFileId: string
}

const PAGE_SIZE_OPTIONS = [20, 50, 100] as const

function getCaseMarker(row: SalesReturnCaseRow) {
    if (row.status === "voided") {
        return {
            icon: BanIcon,
            className: "bg-neutral-soft text-muted-foreground",
        }
    }
    if (row.status === "completed") {
        return {
            icon: CircleCheckIcon,
            className: "bg-success-soft text-success-soft-foreground",
        }
    }
    if (row.resolutionMode === "reship") {
        return {
            icon: RefreshCwIcon,
            className: "bg-info-soft text-info-soft-foreground",
        }
    }
    return {
        icon: RotateCcwIcon,
        className: "bg-warning-soft text-warning-soft-foreground",
    }
}

function CopyReturnNoButton({
    id,
    returnNo,
}: {
    id: string
    returnNo: string
}) {
    const [copied, setCopied] = useState(false)
    const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

    useEffect(() => {
        return () => {
            if (timerRef.current) clearTimeout(timerRef.current)
        }
    }, [])

    const handleCopy = async () => {
        try {
            await navigator.clipboard.writeText(returnNo)
            setCopied(true)
            if (timerRef.current) clearTimeout(timerRef.current)
            timerRef.current = setTimeout(() => setCopied(false), 1500)
        } catch {
            toast.add({
                type: "error",
                title: "复制失败",
                description: "当前浏览器环境不允许写入剪贴板。",
            })
        }
    }

    return (
        <Button
            id={id}
            type="button"
            size="icon-xs"
            variant="ghost"
            aria-label={copied ? "已复制售后处理单号" : "复制售后处理单号"}
            title={copied ? "已复制" : "复制单号"}
            className="size-control-xs text-muted-foreground/75 hover:text-foreground"
            onClick={() => void handleCopy()}
        >
            {copied ? (
                <CheckIcon aria-hidden="true" className="size-3 text-success" />
            ) : (
                <CopyIcon aria-hidden="true" className="size-3" />
            )}
        </Button>
    )
}

function SalesReturnCasesSkeleton() {
    return (
        <div
            className="@container divide-y divide-border/60 border-y border-border/60"
            aria-busy="true"
        >
            <span className="sr-only">正在加载售后处理单…</span>
            {[0, 1, 2].map((index) => (
                <div key={index} className="space-y-3 py-5">
                    <div className="flex items-start justify-between gap-4">
                        <div className="flex items-start gap-3">
                            <Skeleton className="size-8 shrink-0 rounded-lg" />
                            <div className="space-y-2">
                                <Skeleton className="h-4 w-44" />
                                <Skeleton className="h-3.5 w-64" />
                            </div>
                        </div>
                        <Skeleton className="h-8 w-24 rounded-md" />
                    </div>
                    <div className="grid grid-cols-1 gap-3 @sm:grid-cols-3">
                        <Skeleton className="h-9 w-full rounded-md" />
                        <Skeleton className="h-9 w-full rounded-md @sm:col-span-2" />
                    </div>
                </div>
            ))}
        </div>
    )
}

function SalesReturnCasesPagination({
    page,
    pageSize,
    total,
    onPageChange,
    onPageSizeChange,
}: {
    page: number
    pageSize: number
    total: number
    onPageChange: (nextPage: number) => void
    onPageSizeChange?: (nextPageSize: number) => void
}) {
    const pageCount = Math.max(1, Math.ceil(total / pageSize))
    const currentPage = Math.min(Math.max(1, page), pageCount)
    const needsPager = pageCount > 1

    return (
        <div
            data-slot="sales-return-cases-pagination"
            className={cn(
                "flex flex-wrap items-center gap-x-4 gap-y-2 py-3 text-xs",
                needsPager && "justify-between",
            )}
        >
            <div className="flex min-w-0 flex-wrap items-center gap-x-2 text-muted-foreground">
                {onPageSizeChange ? (
                    <span className="inline-flex items-center gap-2">
                        <OptionCombobox
                            id="sales-return-cases-page-size"
                            size="sm"
                            allowClear={false}
                            aria-label="每页记录数"
                            className="w-18"
                            value={String(pageSize)}
                            options={PAGE_SIZE_OPTIONS.map((size) => ({
                                value: String(size),
                                label: String(size),
                            }))}
                            onValueChange={(next) => {
                                if (!next) return
                                onPageSizeChange(Number(next))
                            }}
                        />
                        <span>条 / 页</span>
                    </span>
                ) : (
                    <span className="num">{pageSize} 条 / 页</span>
                )}
                <span aria-hidden="true">·</span>
                <span className="num">共 {total} 条</span>
                {needsPager ? null : (
                    <>
                        <span aria-hidden="true">·</span>
                        <span>已全部显示</span>
                    </>
                )}
            </div>

            {needsPager ? (
                <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
                    <span className="num shrink-0 text-muted-foreground">
                        第 {currentPage} / {pageCount} 页
                    </span>
                    <div
                        role="group"
                        aria-label="翻页"
                        className="flex items-center gap-1"
                    >
                        <Button
                            id="sales-return-cases-first-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage <= 1}
                            aria-label="第一页"
                            onClick={() => onPageChange(1)}
                        >
                            <ChevronsLeftIcon aria-hidden="true" />
                        </Button>
                        <Button
                            id="sales-return-cases-prev-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage <= 1}
                            aria-label="上一页"
                            onClick={() => onPageChange(currentPage - 1)}
                        >
                            <ChevronLeftIcon aria-hidden="true" />
                        </Button>
                        <Button
                            id="sales-return-cases-next-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage >= pageCount}
                            aria-label="下一页"
                            onClick={() => onPageChange(currentPage + 1)}
                        >
                            <ChevronRightIcon aria-hidden="true" />
                        </Button>
                        <Button
                            id="sales-return-cases-last-page"
                            type="button"
                            variant="outline"
                            size="icon-sm"
                            disabled={currentPage >= pageCount}
                            aria-label="最后一页"
                            onClick={() => onPageChange(pageCount)}
                        >
                            <ChevronsRightIcon aria-hidden="true" />
                        </Button>
                    </div>
                </div>
            ) : null}
        </div>
    )
}

function SalesReturnCaseItem({
    row,
    lineMeta,
    showOrderLink,
    inOrderDetail,
    canReship,
    canInspect,
    canComplete,
    canVoid,
    canSubmit,
    canCancelApproval,
    canViewPurchaseOrder,
    canWaiveSupplierRecovery,
    downloadingAssetId,
    onDownloadEvidence,
    onEditDraft,
    onSubmitApproval,
    onCancelApproval,
    onInspect,
    onReship,
    onConfirmCredit,
    onKeepInWarehouse,
    onWaiveSupplierRecovery,
    onComplete,
    onVoid,
    onOpenEvidenceViewer,
    onOpenReceivable,
}: {
    row: SalesReturnCaseRow
    lineMeta: ReadonlyMap<string, SalesOrderLineMeta>
    showOrderLink: boolean
    inOrderDetail: boolean
    canReship: boolean
    canInspect: boolean
    canComplete: boolean
    canVoid: boolean
    canSubmit: boolean
    canCancelApproval: boolean
    canViewPurchaseOrder: boolean
    canWaiveSupplierRecovery: boolean
    downloadingAssetId: string | null
    onDownloadEvidence: (assetId: string, fileName: string) => void
    onEditDraft: (row: SalesReturnCaseRow) => void
    onSubmitApproval: (row: SalesReturnCaseRow) => void
    onCancelApproval: (row: SalesReturnCaseRow) => void
    onInspect: (row: SalesReturnCaseRow) => void
    onReship: (row: SalesReturnCaseRow) => void
    onConfirmCredit: (row: SalesReturnCaseRow) => void
    onKeepInWarehouse: (row: SalesReturnCaseRow) => void
    onWaiveSupplierRecovery: (row: SalesReturnCaseRow) => void
    onComplete: (row: SalesReturnCaseRow) => void
    onVoid: (row: SalesReturnCaseRow) => void
    onOpenEvidenceViewer: (
        row: SalesReturnCaseRow,
        activeAssetId: string,
    ) => void
    onOpenReceivable?: () => void
}) {
    const seg = toAutomationIdSegment(row.id)
    const isVoided = row.status === "voided"
    const isTerminal = row.status === "completed" || isVoided
    const isUnapproved =
        row.status === "draft" ||
        row.status === "in_approval" ||
        row.status === "rejected"
    const isReship = row.resolutionMode === "reship"
    const canViewOrder = inOrderDetail || row.canViewSalesOrder
    const hasRemainingReship = row.lines.some((line) =>
        isPositiveQty(line.remainingReshipQuantity),
    )
    const hasUninspected = row.lines.some(
        (line) => line.receivedQuantity == null,
    )
    const hasAnyExecution = row.lines.some(
        (line) =>
            line.receivedQuantity != null ||
            isPositiveQty(line.reshippedQuantity),
    )
    const showEditDraft =
        canSubmit &&
        canViewOrder &&
        (row.status === "draft" || row.status === "rejected")
    const showSubmit =
        canSubmit &&
        canViewOrder &&
        (row.status === "draft" || row.status === "rejected")
    const showCancelApproval =
        canCancelApproval && canViewOrder && row.status === "in_approval"
    const showReship =
        canReship &&
        !isTerminal &&
        !isUnapproved &&
        isReship &&
        hasRemainingReship
    const showInspect =
        canInspect &&
        row.returnRoute === "company_warehouse" &&
        row.status === "pending_warehouse_acceptance" &&
        row.lines.some((line) => isPositiveQty(line.remainingReceiveQuantity))
    const isLegacyCase =
        row.approvalSubjectVersion === 0 && row.creditAmount == null
    const showComplete =
        canComplete &&
        canViewOrder &&
        !isTerminal &&
        !isUnapproved &&
        isLegacyCase &&
        row.creditPostedAt == null &&
        row.status !== "processing" &&
        row.returnRoute !== "direct_to_supplier" &&
        (row.returnRoute !== "company_warehouse" || !hasUninspected) &&
        (!isReship || !hasRemainingReship)
    // 严格对齐后端 ensure_voidable 与 sales_order:detail 范围守卫；审批中须先撤回再作废。
    const showVoid =
        canVoid &&
        canViewOrder &&
        !isTerminal &&
        row.status !== "in_approval" &&
        !hasAnyExecution &&
        row.creditPostedAt == null &&
        row.keepInWarehouseConfirmedAt == null &&
        row.status !== "pending_finance"
    const showConfirmCredit = Boolean(row.canConfirmCredit)
    const showKeepInWarehouse = Boolean(row.canKeepInWarehouse)
    const showWaiveSupplierRecovery =
        canWaiveSupplierRecovery &&
        row.canWaiveSupplierRecovery === true &&
        row.returnRoute === "no_physical_return" &&
        row.status === "pending_procurement"
    const hasPrimaryOperation =
        showInspect ||
        showReship ||
        showSubmit ||
        showConfirmCredit ||
        showKeepInWarehouse ||
        showWaiveSupplierRecovery
    const hasActions =
        showEditDraft ||
        showSubmit ||
        showCancelApproval ||
        showInspect ||
        showReship ||
        showConfirmCredit ||
        showKeepInWarehouse ||
        showWaiveSupplierRecovery ||
        showComplete ||
        showVoid
    const showWarehouseColumns =
        row.returnRoute === "company_warehouse" ||
        row.lines.some((line) => line.receivedQuantity != null)
    const isLegacyMissingDelivery =
        row.returnRoute === "direct_to_supplier" &&
        row.status === "pending_procurement" &&
        row.lines.some((line) => !line.sourceDeliveryId)
    const isDirectPendingProcurement =
        row.returnRoute === "direct_to_supplier" &&
        row.status === "pending_procurement" &&
        !isLegacyMissingDelivery
    const pendingNoPhysicalProcurement =
        row.returnRoute === "no_physical_return" &&
        row.status === "pending_procurement"
    const pendingFinance = row.status === "pending_finance"
    const pendingWarehouseDisposition =
        row.returnRoute === "company_warehouse" &&
        row.resolutionMode === "return_refund" &&
        row.status === "pending_procurement"
    const needsShortReceiptPosting =
        row.returnRoute === "company_warehouse" &&
        row.resolutionMode === "return_refund" &&
        row.status === "processing" &&
        row.creditPostedAt == null &&
        !hasUninspected

    const marker = getCaseMarker(row)
    const CaseIcon = marker.icon

    const renderOrderFinanceActions = () => {
        if (!canViewOrder) return null
        if (inOrderDetail && onOpenReceivable) {
            return (
                <div className="mt-2 flex flex-wrap items-center gap-1.5">
                    <Button
                        id={`sales-return-case-${seg}-goto-receivable`}
                        type="button"
                        size="xs"
                        variant="ghost"
                        className={detailWorkspaceStyles.inlineLinkButton}
                        onClick={onOpenReceivable}
                    >
                        查看客户款票
                    </Button>
                </div>
            )
        }
        return (
            <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
                <Link
                    id={`sales-return-case-${seg}-goto-receivable`}
                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=receivable`}
                    className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                >
                    查看客户款票
                    <ArrowUpRightIcon aria-hidden="true" className="size-3" />
                </Link>
            </div>
        )
    }

    const metaItems: (React.ReactNode | false | null | undefined)[] = [
        <span
            key="return-no"
            className="inline-flex min-w-0 items-center gap-1"
        >
            <span>单号</span>
            <span className="num select-all break-all text-foreground/85">
                {row.returnNo}
            </span>
            <CopyReturnNoButton
                id={`sales-return-case-${seg}-copy-no`}
                returnNo={row.returnNo}
            />
        </span>,
        showOrderLink && row.customerName ? (
            <span key="customer" className="text-foreground/85">
                {row.customerName}
            </span>
        ) : null,
        showOrderLink ? (
            row.canViewSalesOrder ? (
                <Link
                    key="order-link"
                    id={`sales-return-case-${seg}-order-link`}
                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=returns`}
                    className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                >
                    <span className="num">
                        {row.salesOrderNo
                            ? `原销售单 ${row.salesOrderNo}`
                            : "查看原销售单"}
                    </span>
                    <ArrowUpRightIcon aria-hidden="true" className="size-3" />
                </Link>
            ) : row.salesOrderNo ? (
                <span
                    key="order-no"
                    id={`sales-return-case-${seg}-order-no`}
                    className="num text-muted-foreground"
                >
                    原销售单 {row.salesOrderNo}
                </span>
            ) : null
        ) : null,
        inOrderDetail ? (
            <Link
                key="workbench-link"
                id={`sales-return-case-${seg}-workbench-link`}
                href={`/sales/returns?tab=sales&q=${encodeURIComponent(row.returnNo)}`}
                className="inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
            >
                在售后工作台查看
                <ArrowUpRightIcon aria-hidden="true" className="size-3" />
            </Link>
        ) : null,
        <span key="discovered" className="num">
            发现于{" "}
            {formatDateTime(unixSecondsToIsoOrEmpty(row.discoveredAt), "full")}
        </span>,
    ]

    return (
        <li
            id={`sales-return-case-${seg}`}
            className={cn(
                "space-y-4 py-5 first:pt-4 last:pb-4",
                isVoided && "opacity-70",
            )}
        >
            <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2.5">
                <div className="flex min-w-0 flex-1 items-start gap-3">
                    <span
                        aria-hidden="true"
                        className={cn(
                            "mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg",
                            marker.className,
                        )}
                    >
                        <CaseIcon className="size-4" />
                    </span>

                    <div className="min-w-0 flex-1 space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                            <h3 className="text-body-compact font-semibold text-foreground">
                                {row.caseTypeLabel}
                                <span
                                    aria-hidden="true"
                                    className="mx-1.5 font-normal text-muted-foreground/60"
                                >
                                    ·
                                </span>
                                {row.resolutionModeLabel}
                            </h3>
                            <BusinessStatusBadge
                                context="list"
                                label={row.statusLabel}
                                tone={row.statusTone}
                            />
                            {row.applicationBatchId ? (
                                <StatusBadge
                                    tone="info"
                                    label={
                                        row.siblingCases.length > 0
                                            ? `同批 ${row.siblingCases.length + 1} 单`
                                            : "同批拆单"
                                    }
                                />
                            ) : null}
                            {row.sourceProcurementOwnerName ? (
                                <Badge variant="neutral">
                                    原采购：{row.sourceProcurementOwnerName}
                                </Badge>
                            ) : null}
                        </div>

                        <DetailWorkspaceMeta items={metaItems} />
                    </div>
                </div>

                {hasActions ? (
                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                        {showEditDraft ? (
                            <Button
                                id={`sales-return-case-${seg}-edit-draft`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={detailWorkspaceStyles.subtleButton}
                                onClick={() => onEditDraft(row)}
                            >
                                编辑草稿
                            </Button>
                        ) : null}
                        {showSubmit ? (
                            <Button
                                id={`sales-return-case-${seg}-submit`}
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
                        {showCancelApproval ? (
                            <Button
                                id={`sales-return-case-${seg}-cancel-approval`}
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
                        {showInspect ? (
                            <Button
                                id={`sales-return-case-${seg}-inspect`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onInspect(row)}
                            >
                                仓储退货验收
                            </Button>
                        ) : null}
                        {showReship ? (
                            <Button
                                id={`sales-return-case-${seg}-reship`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onReship(row)}
                            >
                                执行补发 / 重做
                            </Button>
                        ) : null}
                        {showConfirmCredit ? (
                            <Button
                                id={`sales-return-case-${seg}-confirm-credit`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onConfirmCredit(row)}
                            >
                                {salesReturnActionText.confirmCredit}
                            </Button>
                        ) : null}
                        {showKeepInWarehouse ? (
                            <Button
                                id={`sales-return-case-${seg}-keep-in-warehouse`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onKeepInWarehouse(row)}
                            >
                                {salesReturnActionText.keepInWarehouse}
                            </Button>
                        ) : null}
                        {showWaiveSupplierRecovery ? (
                            <Button
                                id={`sales-return-case-${seg}-waive-supplier-recovery`}
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => onWaiveSupplierRecovery(row)}
                            >
                                {salesReturnActionText.waiveSupplierRecovery}
                            </Button>
                        ) : null}
                        {showComplete ? (
                            <Button
                                id={`sales-return-case-${seg}-complete`}
                                type="button"
                                size="sm"
                                variant={
                                    hasPrimaryOperation ? "ghost" : "outline"
                                }
                                className={
                                    hasPrimaryOperation
                                        ? detailWorkspaceStyles.subtleButton
                                        : undefined
                                }
                                onClick={() => onComplete(row)}
                            >
                                确认结案
                            </Button>
                        ) : null}
                        {showVoid ? (
                            <Button
                                id={`sales-return-case-${seg}-void`}
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={
                                    detailWorkspaceStyles.quietDangerButton
                                }
                                onClick={() => onVoid(row)}
                            >
                                作废
                            </Button>
                        ) : null}
                    </div>
                ) : null}
            </div>

            <DetailWorkspaceFacts columns={3} ariaLabel="售后单摘要">
                <DetailWorkspaceFact
                    label="退货路径"
                    value={row.returnRouteLabel}
                />
                <DetailWorkspaceFact
                    label="采购来源"
                    value={
                        row.sourcePurchaseOrderId ||
                        row.sourcePurchaseOrderNo ? (
                            canViewPurchaseOrder &&
                            row.sourcePurchaseOrderId ? (
                                <Link
                                    id={`sales-return-case-${seg}-po-link`}
                                    href={`/procurement/orders/${encodeURIComponent(row.sourcePurchaseOrderId)}`}
                                    className="num inline-flex items-center gap-0.5 font-medium text-primary underline-offset-2 hover:underline"
                                >
                                    <span>
                                        {row.sourcePurchaseOrderNo ||
                                            "查看原采购单"}
                                    </span>
                                    <ArrowUpRightIcon
                                        aria-hidden="true"
                                        className="size-3"
                                    />
                                </Link>
                            ) : (
                                <span className="num">
                                    {row.sourcePurchaseOrderNo || "关联采购单"}
                                </span>
                            )
                        ) : (
                            "公司自有库存"
                        )
                    }
                />
                {row.sourceSupplierName ? (
                    <DetailWorkspaceFact
                        label="供应商"
                        value={row.sourceSupplierName}
                    />
                ) : null}
                {row.sourceProcurementOwnerName ? (
                    <DetailWorkspaceFact
                        label="原采购负责人"
                        value={row.sourceProcurementOwnerName}
                    />
                ) : null}
                {row.siblingCases.length > 0 ? (
                    <DetailWorkspaceFact
                        label="同批拆单关联单据"
                        span="full"
                        value={
                            <div className="flex flex-wrap items-center gap-2 pt-0.5">
                                {row.siblingCases.map((sibling) => (
                                    <Link
                                        key={sibling.id}
                                        id={`sales-return-case-${seg}-sibling-${toAutomationIdSegment(sibling.id)}`}
                                        href={`/sales/returns?tab=sales&q=${encodeURIComponent(sibling.returnNo)}`}
                                        className="inline-flex items-center gap-1.5 rounded-md border border-border/70 bg-background px-2 py-1 text-xs font-medium text-foreground transition-colors hover:bg-muted/60"
                                    >
                                        <span className="num text-primary">
                                            {sibling.returnNo}
                                        </span>
                                        <BusinessStatusBadge
                                            context="list"
                                            label={sibling.statusLabel}
                                            tone={sibling.statusTone}
                                        />
                                        <ArrowUpRightIcon
                                            aria-hidden="true"
                                            className="size-3 text-muted-foreground"
                                        />
                                    </Link>
                                ))}
                            </div>
                        }
                    />
                ) : null}
                {row.creditAmount ? (
                    <DetailWorkspaceFact
                        label={isUnapproved ? "拟红字冲减" : "已审批红字金额"}
                        value={
                            <span className="num">
                                {formatCurrencyFixed(row.creditAmount, {
                                    maxScale: 2,
                                    minimumFractionDigits: 2,
                                    maximumFractionDigits: 2,
                                })}
                            </span>
                        }
                    />
                ) : null}
                {row.creditPostedAmount != null ? (
                    <DetailWorkspaceFact
                        label="已过账红字金额"
                        value={<MoneyValue value={row.creditPostedAmount} />}
                    />
                ) : null}
                {row.creditPostedAt != null ? (
                    <DetailWorkspaceFact
                        label="红字过账时间"
                        value={
                            <span className="num">
                                {formatDateTime(
                                    unixSecondsToIsoOrEmpty(row.creditPostedAt),
                                    "full",
                                )}
                            </span>
                        }
                    />
                ) : null}
                {row.creditPostedAdjustmentReason ? (
                    <DetailWorkspaceFact
                        label="过账调额说明"
                        value={row.creditPostedAdjustmentReason}
                        span="full"
                    />
                ) : null}
                {row.keepInWarehouseConfirmedAt != null ? (
                    <DetailWorkspaceFact
                        label="留仓自售确认时间"
                        value={
                            <span className="num">
                                {formatDateTime(
                                    unixSecondsToIsoOrEmpty(
                                        row.keepInWarehouseConfirmedAt,
                                    ),
                                    "full",
                                )}
                            </span>
                        }
                    />
                ) : null}
                {row.keepInWarehouseNote ? (
                    <DetailWorkspaceFact
                        label="留仓备注"
                        value={row.keepInWarehouseNote}
                        span="full"
                    />
                ) : null}
                <DetailWorkspaceFact
                    label="异常说明"
                    value={row.reason.trim() || "—"}
                    span={row.creditAmount ? 1 : 2}
                />
                {row.amountAdjustmentReason ? (
                    <DetailWorkspaceFact
                        label="金额调整说明"
                        value={row.amountAdjustmentReason}
                        span="full"
                    />
                ) : null}
                {row.inspectionNote ? (
                    <DetailWorkspaceFact
                        label="仓储验收备注"
                        value={row.inspectionNote}
                        span="full"
                    />
                ) : null}
                {row.completionNote ? (
                    <DetailWorkspaceFact
                        label="结案说明"
                        value={row.completionNote}
                        span="full"
                    />
                ) : null}
                {row.voidReason ? (
                    <DetailWorkspaceFact
                        label="作废原因"
                        value={row.voidReason}
                        span="full"
                    />
                ) : null}
                {row.evidenceAttachmentIds.length > 0 ? (
                    <DetailWorkspaceFact
                        label={`异常凭证（${row.evidenceAttachmentIds.length} 份）`}
                        span="full"
                        value={
                            <div className="flex flex-wrap items-center gap-2 pt-0.5">
                                {row.evidenceAttachmentIds.map(
                                    (assetId, index) => {
                                        const fileName = `${row.returnNo}-凭证-${index + 1}`
                                        const isDownloading =
                                            downloadingAssetId === assetId
                                        return (
                                            <span
                                                key={assetId}
                                                className="inline-flex items-center gap-1 rounded-md bg-muted/45 px-1.5 py-0.5"
                                            >
                                                <Button
                                                    id={`sales-return-case-${seg}-evidence-${index + 1}`}
                                                    type="button"
                                                    size="xs"
                                                    variant="ghost"
                                                    className={
                                                        detailWorkspaceStyles.inlineLinkButton
                                                    }
                                                    onClick={() =>
                                                        onOpenEvidenceViewer(
                                                            row,
                                                            assetId,
                                                        )
                                                    }
                                                >
                                                    <EyeIcon
                                                        data-icon="inline-start"
                                                        aria-hidden="true"
                                                    />
                                                    预览凭证 {index + 1}
                                                </Button>
                                                <LoadingButton
                                                    id={`sales-return-case-${seg}-evidence-${index + 1}-download`}
                                                    type="button"
                                                    size="xs"
                                                    variant="ghost"
                                                    className={
                                                        detailWorkspaceStyles.quietButton
                                                    }
                                                    aria-label={`下载异常凭证 ${index + 1}`}
                                                    loading={isDownloading}
                                                    disabled={
                                                        downloadingAssetId !==
                                                            null &&
                                                        !isDownloading
                                                    }
                                                    onClick={() =>
                                                        onDownloadEvidence(
                                                            assetId,
                                                            fileName,
                                                        )
                                                    }
                                                >
                                                    <DownloadIcon
                                                        data-icon="inline-start"
                                                        aria-hidden="true"
                                                    />
                                                    下载
                                                </LoadingButton>
                                            </span>
                                        )
                                    },
                                )}
                            </div>
                        }
                    />
                ) : null}
            </DetailWorkspaceFacts>

            {row.procurementReturnReason ? (
                <Alert variant="destructive" role="alert">
                    <TriangleAlertIcon aria-hidden="true" />
                    <AlertTitle>采购异常退回</AlertTitle>
                    <AlertDescription>
                        {row.procurementReturnReason}
                    </AlertDescription>
                </Alert>
            ) : null}

            {row.supplierRecoveryWaivedAt != null ? (
                <Alert variant="success" role="status">
                    <CircleCheckIcon aria-hidden="true" />
                    <AlertTitle>已确认无需向供应商追偿</AlertTitle>
                    <AlertDescription className="space-y-1">
                        <p className="num">
                            确认时间：
                            {formatDateTime(
                                unixSecondsToIsoOrEmpty(
                                    row.supplierRecoveryWaivedAt,
                                ),
                                "full",
                            )}
                        </p>
                        {row.supplierRecoveryWaivedNote ? (
                            <p>说明：{row.supplierRecoveryWaivedNote}</p>
                        ) : null}
                    </AlertDescription>
                </Alert>
            ) : null}

            {pendingNoPhysicalProcurement ? (
                <Alert variant="info" role="status">
                    <InfoIcon aria-hidden="true" />
                    <AlertTitle>待采购确认供应商追偿</AlertTitle>
                    <AlertDescription>
                        <p>
                            无实物退回售后单已进入采购处理阶段，请安排无实物采购退货单或确认无需向供应商追偿。
                        </p>
                        {showWaiveSupplierRecovery ? (
                            <div className="mt-2 flex flex-wrap items-center gap-1.5">
                                <Button
                                    id={`sales-return-case-${seg}-alert-waive-supplier-recovery`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    onClick={() => onWaiveSupplierRecovery(row)}
                                >
                                    {
                                        salesReturnActionText.waiveSupplierRecovery
                                    }
                                </Button>
                            </div>
                        ) : null}
                    </AlertDescription>
                </Alert>
            ) : null}

            {isLegacyMissingDelivery ? (
                <TaskRiskSummaryBar
                    idPrefix={`sales-return-case-${seg}-orphan`}
                    severity="warning"
                    leadLabel="批次缺失"
                    summary="该处理单缺少原发货批次，采购无法自动匹配供应商直退单。请核对商品后作废并从对应发货批次重新登记。"
                />
            ) : null}

            {isDirectPendingProcurement ? (
                <Alert variant="info" role="status">
                    <InfoIcon aria-hidden="true" />
                    <AlertTitle>等待采购确认供应商收货</AlertTitle>
                    <AlertDescription>
                        采购确认供应商收货并提交采购退货审批。审批通过后，系统过账销售与采购退货红字，并按需派发款票待办。
                    </AlertDescription>
                </Alert>
            ) : null}

            {needsShortReceiptPosting ? (
                <Alert variant="info" role="status">
                    <InfoIcon aria-hidden="true" />
                    <AlertTitle>待确认少收红字</AlertTitle>
                    <AlertDescription>
                        <p>
                            仓储实收少于申请量，待核对实收数量和本次红字冲减金额。
                        </p>
                        {showConfirmCredit ? (
                            <div className="mt-2 flex flex-wrap items-center gap-1.5">
                                <Button
                                    id={`sales-return-case-${seg}-alert-confirm-credit`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    onClick={() => onConfirmCredit(row)}
                                >
                                    {salesReturnActionText.confirmCredit}
                                </Button>
                            </div>
                        ) : null}
                    </AlertDescription>
                </Alert>
            ) : null}

            {pendingWarehouseDisposition ? (
                <Alert variant="info" role="status">
                    <InfoIcon aria-hidden="true" />
                    <AlertTitle>待采购确认退货处置</AlertTitle>
                    <AlertDescription>
                        <p>采购根据实收结果确认留仓自售，或办理退回供应商。</p>
                        {showKeepInWarehouse ? (
                            <div className="mt-2 flex flex-wrap items-center gap-1.5">
                                <Button
                                    id={`sales-return-case-${seg}-alert-keep-in-warehouse`}
                                    type="button"
                                    size="xs"
                                    variant="ghost"
                                    className={
                                        detailWorkspaceStyles.inlineLinkButton
                                    }
                                    onClick={() => onKeepInWarehouse(row)}
                                >
                                    {salesReturnActionText.keepInWarehouse}
                                </Button>
                            </div>
                        ) : null}
                    </AlertDescription>
                </Alert>
            ) : null}

            {pendingFinance ? (
                <Alert variant="info" role="status">
                    <InfoIcon aria-hidden="true" />
                    <AlertTitle>待财务款票</AlertTitle>
                    <AlertDescription>
                        {isLegacyCase ? (
                            <p>请核对已有结算记录并完成待处理的款票事项。</p>
                        ) : (
                            <p>
                                财务按待办处理客户退款和红字发票。款票与退货处置全部完成后，售后单自动结案。
                            </p>
                        )}
                        {renderOrderFinanceActions()}
                    </AlertDescription>
                </Alert>
            ) : null}

            {row.lines.length > 0 ? (
                <DetailInlineTable
                    frame="none"
                    className="border-t border-border/50"
                >
                    <Table>
                        <TableHeader>
                            <TableRow>
                                <TableHead>商品明细</TableHead>
                                <TableHead data-align="end">申请数量</TableHead>
                                {isReship ? (
                                    <>
                                        <TableHead data-align="end">
                                            已补发
                                        </TableHead>
                                        <TableHead data-align="end">
                                            待补发
                                        </TableHead>
                                    </>
                                ) : null}
                                {showWarehouseColumns ? (
                                    <>
                                        <TableHead data-align="end">
                                            仓储实收
                                        </TableHead>
                                        <TableHead data-align="end">
                                            质检与入库
                                        </TableHead>
                                    </>
                                ) : null}
                            </TableRow>
                        </TableHeader>
                        <TableBody>
                            {row.lines.map((line, index) => {
                                const meta = lineMeta.get(line.salesOrderLineId)
                                const itemName =
                                    meta?.name ||
                                    line.productName ||
                                    (row.lines.length > 1
                                        ? `商品明细 ${index + 1}`
                                        : "商品明细")
                                const spec =
                                    (meta?.spec && meta.spec !== "无规格"
                                        ? meta.spec
                                        : undefined) ?? line.specification
                                const unitName = meta?.unitName ?? line.unit
                                const hasRemaining = isPositiveQty(
                                    line.remainingReshipQuantity,
                                )
                                const hasUnqualified = Boolean(
                                    line.unqualifiedQuantity &&
                                    isPositiveQty(line.unqualifiedQuantity),
                                )

                                return (
                                    <TableRow key={line.id}>
                                        <TableCell className="whitespace-normal">
                                            <div className="font-medium text-foreground">
                                                {itemName}
                                            </div>
                                            {spec ? (
                                                <div className="num mt-0.5 text-xs text-muted-foreground">
                                                    {spec}
                                                </div>
                                            ) : null}
                                        </TableCell>
                                        <TableCell data-align="end">
                                            <QuantityValue
                                                value={line.requestedQuantity}
                                                unit={unitName}
                                                className="font-medium text-foreground"
                                            />
                                        </TableCell>
                                        {isReship ? (
                                            <>
                                                <TableCell data-align="end">
                                                    <QuantityValue
                                                        value={
                                                            line.reshippedQuantity
                                                        }
                                                        unit={unitName}
                                                        className="text-muted-foreground"
                                                    />
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    <QuantityValue
                                                        value={
                                                            line.remainingReshipQuantity
                                                        }
                                                        unit={unitName}
                                                        className={
                                                            hasRemaining
                                                                ? "font-medium text-warning-soft-foreground"
                                                                : "text-muted-foreground"
                                                        }
                                                    />
                                                </TableCell>
                                            </>
                                        ) : null}
                                        {showWarehouseColumns ? (
                                            <>
                                                <TableCell data-align="end">
                                                    {line.receivedQuantity !=
                                                    null ? (
                                                        <QuantityValue
                                                            value={
                                                                line.receivedQuantity
                                                            }
                                                            unit={unitName}
                                                            className="text-foreground"
                                                        />
                                                    ) : (
                                                        <span className="text-xs text-muted-foreground">
                                                            待验收
                                                        </span>
                                                    )}
                                                </TableCell>
                                                <TableCell data-align="end">
                                                    {line.qualityResult ? (
                                                        <span className="inline-flex flex-wrap items-center justify-end gap-2">
                                                            <StatusBadge
                                                                appearance="quiet"
                                                                tone={
                                                                    line.qualityResult ===
                                                                    "qualified"
                                                                        ? "success"
                                                                        : "destructive"
                                                                }
                                                                label={
                                                                    line.qualityResult ===
                                                                    "qualified"
                                                                        ? "合格"
                                                                        : "不合格"
                                                                }
                                                            />
                                                            <span className="inline-flex items-baseline gap-1 text-xs text-muted-foreground">
                                                                <span>
                                                                    入库
                                                                </span>
                                                                <QuantityValue
                                                                    value={
                                                                        line.restockableQuantity ??
                                                                        "0"
                                                                    }
                                                                    unit={
                                                                        unitName
                                                                    }
                                                                    className="text-xs text-muted-foreground"
                                                                />
                                                            </span>
                                                            {hasUnqualified ? (
                                                                <span className="inline-flex items-baseline gap-1 text-xs text-warning-soft-foreground">
                                                                    <span>
                                                                        次品
                                                                    </span>
                                                                    <QuantityValue
                                                                        value={
                                                                            line.unqualifiedQuantity!
                                                                        }
                                                                        unit={
                                                                            unitName
                                                                        }
                                                                        className="text-xs text-warning-soft-foreground"
                                                                    />
                                                                </span>
                                                            ) : null}
                                                        </span>
                                                    ) : (
                                                        <TableEmptyCell />
                                                    )}
                                                </TableCell>
                                            </>
                                        ) : null}
                                    </TableRow>
                                )
                            })}
                        </TableBody>
                    </Table>
                </DetailInlineTable>
            ) : null}
        </li>
    )
}

export function SalesReturnCasesSection({
    order,
    statusFilter,
    returnNoSearch,
    showOrderLink = false,
    embedded = false,
    hasHeaderPrimaryAction = false,
    page = 1,
    pageSize = 50,
    onPageChange,
    onPageSizeChange,
    onOpenReceivable,
}: {
    /** 传入销售单详情时按本单过滤并展示「登记履约异常 / 售后」入口；不传时用于全局售后处理列表。 */
    order?: SalesOrderDetailView
    statusFilter?: SalesReturnCaseStatus | ""
    returnNoSearch?: string
    showOrderLink?: boolean
    /** 嵌入列表工作台时省略外层分区标题与边框包装。 */
    embedded?: boolean
    /** 详情页头已占用唯一实心主按钮时，将分区建单按钮降级为次按钮。 */
    hasHeaderPrimaryAction?: boolean
    page?: number
    pageSize?: number
    onPageChange?: (page: number) => void
    onPageSizeChange?: (pageSize: number) => void
    onOpenReceivable?: () => void
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "sales_return_case:list")
    const canCreate = hasPermission(permissions, "sales_return_case:create")
    const canSubmit = hasPermission(permissions, "sales_return_case:submit")
    const canCancelApproval = hasPermission(
        permissions,
        "sales_return_case:cancel_approval",
    )
    const canReship = hasPermission(permissions, "sales_return_case:reship")
    const canInspect = hasPermission(permissions, "sales_return_case:inspect")
    const canComplete = hasPermission(permissions, "sales_return_case:complete")
    const canVoid = hasPermission(permissions, "sales_return_case:void")
    const canViewPurchaseOrder = hasPermission(
        permissions,
        "purchase_order:detail",
    )
    const canWaiveSupplierRecovery = hasPermission(
        permissions,
        "sales_return_case:waive_supplier_recovery",
    )

    const query = useSalesReturnCasesQuery(
        {
            salesOrderId: order?.id,
            status: statusFilter,
            returnNo: returnNoSearch,
            page,
            pageSize,
        },
        canList,
    )

    const [createOpen, setCreateOpen] = useState(false)
    const [editDraftTarget, setEditDraftTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [submitTarget, setSubmitTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [cancelApprovalTarget, setCancelApprovalTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [reshipTarget, setReshipTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [inspectTarget, setInspectTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [confirmCreditTarget, setConfirmCreditTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [keepInWarehouseTarget, setKeepInWarehouseTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [waiveSupplierRecoveryTarget, setWaiveSupplierRecoveryTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [evidenceViewer, setEvidenceViewer] =
        useState<EvidenceViewerState | null>(null)
    const [downloadingAssetId, setDownloadingAssetId] = useState<string | null>(
        null,
    )

    const handleDownloadEvidence = async (
        assetId: string,
        fileName: string,
    ) => {
        if (downloadingAssetId) return
        setDownloadingAssetId(assetId)
        try {
            await downloadFileAsset(assetId, fileName)
        } catch (error) {
            toast.add({
                type: "error",
                title: "下载凭证失败",
                description: getErrorMessage(error, "请稍后重试。"),
            })
        } finally {
            setDownloadingAssetId(null)
        }
    }

    const handleOpenEvidenceViewer = (
        row: SalesReturnCaseRow,
        activeAssetId: string,
    ) => {
        const files: MaterialFileItem[] = row.evidenceAttachmentIds.map(
            (assetId, index) => {
                const fileName = `${row.returnNo}-凭证-${index + 1}`
                return {
                    id: assetId,
                    name: `${row.returnNo} · 异常凭证 ${index + 1}`,
                    loadPreview: () => fetchFileAssetPreviewBlob(assetId),
                    onDownload: () => downloadFileAsset(assetId, fileName),
                }
            },
        )
        setEvidenceViewer({ files, activeFileId: activeAssetId })
    }

    const { lineLabels, lineMeta } = useMemo(() => {
        const labels = new Map<string, string>()
        const meta = new Map<string, SalesOrderLineMeta>()
        if (order) {
            for (const line of order.lineItems) {
                labels.set(line.id, line.name)
                meta.set(line.id, {
                    name: line.name,
                    spec: line.sku,
                    unitName: line.unitName,
                })
            }
        }
        return { lineLabels: labels, lineMeta: meta }
    }, [order])

    if (profileQuery.isPending) {
        return embedded ? (
            <SalesReturnCasesSkeleton />
        ) : (
            <DetailWorkspaceSection
                width={order ? "form" : "full"}
                title="履约异常与售后处理"
            >
                <SalesReturnCasesSkeleton />
            </DetailWorkspaceSection>
        )
    }

    if (!canList) {
        const denied = (
            <p className="text-xs text-muted-foreground">
                当前账号没有查看售后处理单的权限。
            </p>
        )
        return embedded ? (
            denied
        ) : (
            <DetailWorkspaceSection width="form" title="履约异常与售后处理">
                {denied}
            </DetailWorkspaceSection>
        )
    }

    const items = query.data?.items ?? []
    const totalCount = query.data?.total ?? items.length
    const canShowCreateButton = Boolean(
        order && canCreate && canCreateSalesReturnForOrder(order),
    )

    const body = (
        <>
            {query.isPending ? (
                <SalesReturnCasesSkeleton />
            ) : query.isError ? (
                <BusinessFailureState
                    title="售后处理单加载失败"
                    error={query.error}
                    action={
                        <Button
                            id="sales-return-cases-retry"
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={() => void query.refetch()}
                        >
                            重试
                        </Button>
                    }
                />
            ) : items.length === 0 ? (
                <BusinessEmptyState
                    kind="no-data"
                    title="暂无履约异常或售后处理单"
                    description={
                        order
                            ? "如客户反馈短少、拒收、破损退货或服务不通过，可在此登记处理单。"
                            : "当前筛选条件下没有待处理或历史售后单。"
                    }
                />
            ) : (
                <>
                    <ul className="divide-y divide-border/75 border-y border-border/75">
                        {items.map((row) => (
                            <SalesReturnCaseItem
                                key={row.id}
                                row={row}
                                lineMeta={lineMeta}
                                showOrderLink={showOrderLink}
                                inOrderDetail={Boolean(order)}
                                canReship={canReship}
                                canInspect={canInspect}
                                canComplete={canComplete}
                                canVoid={canVoid}
                                canSubmit={canSubmit}
                                canCancelApproval={canCancelApproval}
                                canViewPurchaseOrder={canViewPurchaseOrder}
                                canWaiveSupplierRecovery={
                                    canWaiveSupplierRecovery
                                }
                                downloadingAssetId={downloadingAssetId}
                                onDownloadEvidence={(assetId, fileName) =>
                                    void handleDownloadEvidence(
                                        assetId,
                                        fileName,
                                    )
                                }
                                onEditDraft={setEditDraftTarget}
                                onSubmitApproval={setSubmitTarget}
                                onCancelApproval={setCancelApprovalTarget}
                                onInspect={setInspectTarget}
                                onReship={setReshipTarget}
                                onConfirmCredit={setConfirmCreditTarget}
                                onKeepInWarehouse={setKeepInWarehouseTarget}
                                onWaiveSupplierRecovery={
                                    setWaiveSupplierRecoveryTarget
                                }
                                onComplete={setCompleteTarget}
                                onVoid={setVoidTarget}
                                onOpenEvidenceViewer={handleOpenEvidenceViewer}
                                onOpenReceivable={onOpenReceivable}
                            />
                        ))}
                    </ul>
                    {onPageChange ? (
                        <SalesReturnCasesPagination
                            page={page}
                            pageSize={pageSize}
                            total={totalCount}
                            onPageChange={onPageChange}
                            onPageSizeChange={onPageSizeChange}
                        />
                    ) : null}
                </>
            )}

            {order ? (
                <SalesReturnCaseCreateDialog
                    open={createOpen}
                    onOpenChange={setCreateOpen}
                    order={order}
                    onCreated={(created) =>
                        toast.add({
                            type: "success",
                            title: "已登记履约异常 / 售后处理单",
                            description: `处理单号 ${created.returnNo}（${created.resolutionModeLabel}）。`,
                        })
                    }
                />
            ) : null}

            <SalesReturnReshipDialog
                target={reshipTarget}
                lineLabels={lineLabels}
                onClose={() => setReshipTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "补发 / 重做已执行",
                        description: `${updated.returnNo} 已登记补发并唤醒客户验收。`,
                    })
                }
            />

            <SalesReturnWarehouseInspectDialog
                target={inspectTarget}
                lineLabels={lineLabels}
                onClose={() => setInspectTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "仓储退货验收已完成",
                        description: `${updated.returnNo} 合格退货数量已计入仓库可用库存。`,
                    })
                }
            />

            <SalesReturnConfirmCreditDialog
                target={confirmCreditTarget}
                onClose={() => setConfirmCreditTarget(null)}
            />

            <SalesReturnKeepInWarehouseDialog
                target={keepInWarehouseTarget}
                onClose={() => setKeepInWarehouseTarget(null)}
            />

            <SalesReturnWaiveSupplierRecoveryDialog
                target={waiveSupplierRecoveryTarget}
                onClose={() => setWaiveSupplierRecoveryTarget(null)}
            />

            <SalesReturnCompleteDialog
                target={completeTarget}
                onClose={() => setCompleteTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已结案",
                        description: `${updated.returnNo} 状态已更新为已完成。`,
                    })
                }
            />

            <SalesReturnDraftEditDialog
                target={editDraftTarget}
                onClose={() => setEditDraftTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后草稿已更新",
                        description: `${updated.returnNo} 草稿修改已保存。`,
                    })
                }
            />

            <SalesReturnSubmitDialog
                target={submitTarget}
                onClose={() => setSubmitTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已提交审批",
                        description: `${updated.returnNo} 已进入审批流程。`,
                    })
                }
            />

            <SalesReturnCancelApprovalDialog
                target={cancelApprovalTarget}
                onClose={() => setCancelApprovalTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后审批已撤回",
                        description: `${updated.returnNo} 已退回草稿状态。`,
                    })
                }
            />

            <SalesReturnVoidDialog
                target={voidTarget}
                onClose={() => setVoidTarget(null)}
                onSucceeded={(updated) =>
                    toast.add({
                        type: "success",
                        title: "售后处理单已作废",
                        description: `${updated.returnNo} 已作废，原履约批次可验收数量已恢复。`,
                    })
                }
            />

            {evidenceViewer ? (
                <UnifiedMaterialViewer
                    mode="dialog"
                    files={evidenceViewer.files}
                    activeFileId={evidenceViewer.activeFileId}
                    onActiveFileChange={(nextId) =>
                        setEvidenceViewer((prev) =>
                            prev ? { ...prev, activeFileId: nextId } : null,
                        )
                    }
                    open
                    onOpenChange={(open) => {
                        if (!open) setEvidenceViewer(null)
                    }}
                    idPrefix="sales-return-evidence-viewer"
                />
            ) : null}
        </>
    )

    if (embedded) {
        return <div className="min-w-0 space-y-2">{body}</div>
    }

    return (
        <DetailWorkspaceSection
            width={order ? "form" : "full"}
            title="履约异常与售后处理"
            badge={
                <div className="inline-flex items-center gap-1">
                    {totalCount > 0 ? (
                        <span className="num rounded-md bg-muted px-1.5 py-0.5 text-xs text-muted-foreground">
                            {totalCount}
                        </span>
                    ) : null}
                    <DetailHint
                        id="sales-return-cases-rule-hint"
                        label="履约异常与售后处理规则"
                    >
                        短少、拒收、退货与服务不通过独立建单并提交审批。退货根据实收或确认凭据过账红字，补发或重做由客户重新验收。
                    </DetailHint>
                </div>
            }
            actions={
                order ? (
                    <>
                        {totalCount > 0 ? (
                            <Button
                                id="sales-return-cases-open-workbench"
                                type="button"
                                size="sm"
                                variant="ghost"
                                className={detailWorkspaceStyles.quietButton}
                                render={
                                    <Link href="/sales/returns?tab=sales" />
                                }
                            >
                                售后工作台
                                <ArrowUpRightIcon
                                    data-icon="inline-end"
                                    aria-hidden="true"
                                />
                            </Button>
                        ) : null}
                        {canShowCreateButton ? (
                            <Button
                                id="sales-return-cases-open-create"
                                type="button"
                                size="sm"
                                variant={
                                    hasHeaderPrimaryAction
                                        ? "outline"
                                        : "default"
                                }
                                onClick={() => setCreateOpen(true)}
                            >
                                <PlusIcon
                                    data-icon="inline-start"
                                    aria-hidden="true"
                                />
                                登记履约异常 / 售后
                            </Button>
                        ) : null}
                    </>
                ) : undefined
            }
        >
            {body}
        </DetailWorkspaceSection>
    )
}
