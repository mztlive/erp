"use client"

import { useMemo, useState } from "react"
import Link from "next/link"
import {
    ArrowUpRightIcon,
    CheckCircle2Icon,
    CheckIcon,
    CopyIcon,
    InfoIcon,
    TriangleAlertIcon,
} from "lucide-react"

import {
    BusinessStatusBadge,
    MaterialFileList,
    MoneyValue,
    QuantityValue,
    QuickPreviewSheet,
    TableEmptyCell,
    UnifiedMaterialViewer,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    detailWorkspaceStyles,
    type MaterialFileItem,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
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
import { DocumentApprovalArea } from "@/features/approval-workflow/components/document-approval-area"
import { financialDocumentApprovalPhase } from "@/features/approval-workflow/financial-document"
import {
    downloadFileAsset,
    fetchFileAssetPreviewBlob,
} from "@/features/file-assets/api/file-assets"
import type {
    SalesReturnCaseRow,
    SalesReturnQualityResult,
} from "@/features/sales-orders/api/sales-return-cases"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { isPositiveQty } from "@/features/sales-orders/lib/acceptance-model"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { compareDecimal } from "@/lib/fixed-decimal"
import { salesReturnActionText } from "@/lib/ui-text"
import {
    hasPendingWarehouseInspection,
    isLegacySalesReturnCase,
    type SalesReturnWorkbenchRow,
} from "../api/sales-returns-workbench"

const QUALITY_RESULT_LABEL: Record<SalesReturnQualityResult, string> = {
    qualified: "合格（可入库）",
    unqualified: "不合格（不可入库）",
}

export function SalesReturnCasePreviewSheet({
    row,
    rowId,
    open,
    onOpenChange,
    canInspect,
    canReship,
    canComplete,
    canKeepInWarehouse,
    canViewReceivable,
    canVoid,
    canSubmit = false,
    canCancelApproval = false,
    canViewPurchaseOrder = false,
    canWaiveSupplierRecovery = false,
    onEditDraft,
    onSubmitApproval,
    onCancelApproval,
    onInspect,
    onReship,
    onComplete,
    onConfirmCredit,
    onKeepInWarehouse,
    onWaiveSupplierRecovery,
    onSelectSiblingCase,
    onVoid,
}: {
    row: SalesReturnWorkbenchRow | null
    rowId?: string | null
    open: boolean
    onOpenChange: (open: boolean) => void
    canInspect: boolean
    canReship: boolean
    canComplete: boolean
    canKeepInWarehouse: boolean
    canViewReceivable: boolean
    canVoid: boolean
    canSubmit?: boolean
    canCancelApproval?: boolean
    canViewPurchaseOrder?: boolean
    canWaiveSupplierRecovery?: boolean
    onEditDraft?: (row: SalesReturnCaseRow) => void
    onSubmitApproval?: (row: SalesReturnCaseRow) => void
    onCancelApproval?: (row: SalesReturnCaseRow) => void
    onInspect: (row: SalesReturnCaseRow) => void
    onReship: (row: SalesReturnCaseRow) => void
    onComplete: (row: SalesReturnCaseRow) => void
    onConfirmCredit: (row: SalesReturnCaseRow) => void
    onKeepInWarehouse: (row: SalesReturnCaseRow) => void
    onWaiveSupplierRecovery?: (row: SalesReturnCaseRow) => void
    onSelectSiblingCase?: (siblingId: string) => void
    onVoid: (row: SalesReturnCaseRow) => void
}) {
    const activeRowId = rowId ?? row?.id ?? ""
    const detailQuery = useSalesReturnCaseQuery(
        activeRowId,
        open && Boolean(activeRowId),
    )
    const [copied, setCopied] = useState(false)
    const [viewerOpen, setViewerOpen] = useState(false)
    const [activeFileId, setActiveFileId] = useState<string | undefined>()

    const detail = useMemo<SalesReturnWorkbenchRow | null>(() => {
        const live = detailQuery.data
        const matchingRow =
            row && (!activeRowId || row.id === activeRowId) ? row : null
        if (!live) return matchingRow
        if (!matchingRow || matchingRow.id !== live.id) {
            return live
        }
        return {
            ...matchingRow,
            ...live,
            lines: matchingRow.lines.map((existingLine) => {
                const liveLine = live.lines.find(
                    (candidate) => candidate.id === existingLine.id,
                )
                return liveLine
                    ? { ...existingLine, ...liveLine }
                    : existingLine
            }),
        }
    }, [activeRowId, detailQuery.data, row])

    const materialFiles = useMemo<MaterialFileItem[]>(() => {
        if (!detail) return []
        return detail.evidenceAttachmentIds.map((assetId, index) => ({
            id: assetId,
            name: `异常凭证 ${index + 1}`,
            loadPreview: () => fetchFileAssetPreviewBlob(assetId),
            onDownload: async () => {
                await downloadFileAsset(
                    assetId,
                    `${detail.returnNo}-凭证-${index + 1}`,
                )
            },
        }))
    }, [detail])

    if (!detail) {
        return (
            <QuickPreviewSheet
                idPrefix="returns-workbench-sales-preview"
                open={open}
                onOpenChange={onOpenChange}
                size="detail"
                title="售后处理单详情"
            >
                <div className="space-y-3 px-sheet-inline py-6 text-xs text-muted-foreground">
                    {activeRowId && detailQuery.isError ? (
                        <>
                            <p>售后处理单详情加载失败，请重试。</p>
                            <Button
                                id="returns-workbench-preview-retry"
                                type="button"
                                size="xs"
                                variant="outline"
                                onClick={() => void detailQuery.refetch()}
                            >
                                重试
                            </Button>
                        </>
                    ) : activeRowId && detailQuery.isPending ? (
                        <p>正在加载售后处理单详情…</p>
                    ) : (
                        <p>请选择一条售后处理单查看详情。</p>
                    )}
                </div>
            </QuickPreviewSheet>
        )
    }

    const seg = toAutomationIdSegment(detail.id)
    const isTerminal =
        detail.status === "completed" || detail.status === "voided"
    const isUnapproved =
        detail.status === "draft" ||
        detail.status === "in_approval" ||
        detail.status === "rejected"
    const isReship = detail.resolutionMode === "reship"
    const hasRemainingReship = detail.lines.some((line) =>
        isPositiveQty(line.remainingReshipQuantity),
    )
    const hasPendingInspect = hasPendingWarehouseInspection(detail)
    const hasAnyExecution = detail.lines.some(
        (line) =>
            (line.receivedQuantity != null &&
                compareDecimal(line.receivedQuantity, "0", 6) > 0) ||
            isPositiveQty(line.reshippedQuantity),
    )

    const showEditDraft =
        Boolean(onEditDraft) &&
        canSubmit &&
        detail.canViewSalesOrder &&
        (detail.status === "draft" || detail.status === "rejected")
    const showSubmit =
        Boolean(onSubmitApproval) &&
        canSubmit &&
        detail.canViewSalesOrder &&
        (detail.status === "draft" || detail.status === "rejected")
    const showCancelApproval =
        Boolean(onCancelApproval) &&
        canCancelApproval &&
        detail.canViewSalesOrder &&
        detail.status === "in_approval"
    const showInspect =
        canInspect &&
        !isTerminal &&
        !isUnapproved &&
        detail.returnRoute === "company_warehouse" &&
        hasPendingInspect
    const showReship =
        canReship &&
        !isTerminal &&
        !isUnapproved &&
        isReship &&
        hasRemainingReship
    const showComplete =
        canComplete &&
        detail.canViewSalesOrder &&
        !isTerminal &&
        !isUnapproved &&
        isLegacySalesReturnCase(detail) &&
        (isReship || detail.status !== "processing") &&
        detail.returnRoute !== "direct_to_supplier" &&
        (detail.returnRoute !== "company_warehouse" || !hasPendingInspect) &&
        (!isReship || !hasRemainingReship)
    const showConfirmCredit =
        canComplete && detailQuery.isSuccess && detail.canConfirmCredit === true
    const showKeepInWarehouse =
        canKeepInWarehouse &&
        detailQuery.isSuccess &&
        detail.canKeepInWarehouse === true
    const showWaiveSupplierRecovery =
        Boolean(onWaiveSupplierRecovery) &&
        canWaiveSupplierRecovery &&
        detailQuery.isSuccess &&
        detail.canWaiveSupplierRecovery === true &&
        detail.returnRoute === "no_physical_return" &&
        detail.status === "pending_procurement"
    const showVoid =
        canVoid &&
        detail.canViewSalesOrder &&
        !isTerminal &&
        detail.status !== "in_approval" &&
        detail.creditPostedAt == null &&
        detail.keepInWarehouseConfirmedAt == null &&
        !hasAnyExecution &&
        detail.status !== "pending_finance"
    const showWarehouseColumns =
        detail.returnRoute === "company_warehouse" ||
        detail.lines.some((line) => line.receivedQuantity != null)

    const discoveredAtLabel = formatDateTime(
        new Date(detail.discoveredAt * 1000).toISOString(),
        "full",
    )

    const copyReturnNo = async () => {
        try {
            await navigator.clipboard.writeText(detail.returnNo)
            setCopied(true)
            toast.add({
                type: "success",
                title: "已复制售后处理单号",
                description: detail.returnNo,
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
        showInspect ||
        showReship ||
        showComplete ||
        showConfirmCredit ||
        showKeepInWarehouse ||
        showWaiveSupplierRecovery ||
        showVoid ? (
            <>
                {showVoid ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-void`}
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
                        id={`returns-workbench-preview-${seg}-cancel-approval`}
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
                        id={`returns-workbench-preview-${seg}-edit-draft`}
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
                        id={`returns-workbench-preview-${seg}-submit`}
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
                {showComplete ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-complete`}
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => onComplete(detail)}
                    >
                        确认结案
                    </Button>
                ) : null}
                {showKeepInWarehouse ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-keep-in-warehouse`}
                        type="button"
                        size="sm"
                        variant={showConfirmCredit ? "outline" : "default"}
                        onClick={() => onKeepInWarehouse(detail)}
                    >
                        {salesReturnActionText.keepInWarehouse}
                    </Button>
                ) : null}
                {showWaiveSupplierRecovery && onWaiveSupplierRecovery ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-waive-supplier-recovery`}
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => onWaiveSupplierRecovery(detail)}
                    >
                        {salesReturnActionText.waiveSupplierRecovery}
                    </Button>
                ) : null}
                {showConfirmCredit ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-confirm-credit`}
                        type="button"
                        size="sm"
                        onClick={() => onConfirmCredit(detail)}
                    >
                        {salesReturnActionText.confirmCredit}
                    </Button>
                ) : null}
                {showInspect ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-inspect`}
                        type="button"
                        size="sm"
                        variant="default"
                        onClick={() => onInspect(detail)}
                    >
                        仓储退货验收
                    </Button>
                ) : null}
                {showReship ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-reship`}
                        type="button"
                        size="sm"
                        variant="default"
                        onClick={() => onReship(detail)}
                    >
                        执行补发 / 重做
                    </Button>
                ) : null}
            </>
        ) : undefined

    return (
        <>
            <QuickPreviewSheet
                idPrefix="returns-workbench-sales-preview"
                open={open}
                onOpenChange={onOpenChange}
                size="detail"
                identity={`${detail.caseTypeLabel} · ${detail.resolutionModeLabel}`}
                title={
                    <span className="inline-flex min-w-0 items-center gap-1.5">
                        <span className="num truncate select-all">
                            {detail.returnNo}
                        </span>
                        <Button
                            id={`returns-workbench-preview-${seg}-copy`}
                            type="button"
                            variant="ghost"
                            size="icon-xs"
                            className="size-control-xs shrink-0 text-muted-foreground hover:text-foreground"
                            aria-label="复制售后处理单号"
                            onClick={() => void copyReturnNo()}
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
                        {detail.applicationBatchId ? (
                            <StatusBadge
                                tone="info"
                                label={
                                    detail.siblingCases.length > 0
                                        ? `同批 ${detail.siblingCases.length + 1} 单`
                                        : "同批拆单"
                                }
                            />
                        ) : null}
                        <span>{detail.returnRouteLabel}</span>
                        <span className="num">发现于 {discoveredAtLabel}</span>
                    </div>
                }
                footer={footerActions}
            >
                <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-sheet-inline py-5">
                    {detail.procurementReturnReason ? (
                        <Alert variant="destructive" role="alert">
                            <TriangleAlertIcon aria-hidden="true" />
                            <AlertTitle>采购异常退回</AlertTitle>
                            <AlertDescription>
                                {detail.procurementReturnReason}
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    {detail.supplierRecoveryWaivedAt != null ? (
                        <Alert variant="success" role="status">
                            <CheckCircle2Icon aria-hidden="true" />
                            <AlertTitle>已确认无需向供应商追偿</AlertTitle>
                            <AlertDescription className="space-y-1">
                                <p className="num">
                                    确认时间：
                                    {formatDateTime(
                                        new Date(
                                            detail.supplierRecoveryWaivedAt *
                                                1000,
                                        ).toISOString(),
                                        "full",
                                    )}
                                </p>
                                {detail.supplierRecoveryWaivedNote ? (
                                    <p>
                                        说明：
                                        {detail.supplierRecoveryWaivedNote}
                                    </p>
                                ) : null}
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    {detail.status === "pending_finance" ? (
                        <Alert variant="info" role="status">
                            <InfoIcon aria-hidden="true" />
                            <AlertTitle>待财务款票</AlertTitle>
                            <AlertDescription className="space-y-2">
                                <p>
                                    请跟进客户退款和红字发票，款票及相关退货处置完成后系统检查结案条件。
                                </p>
                                {detail.canViewSalesOrder &&
                                canViewReceivable ? (
                                    <div className="flex flex-wrap items-center gap-2 pt-0.5">
                                        <Button
                                            id={`returns-workbench-preview-${seg}-go-receivable`}
                                            type="button"
                                            size="xs"
                                            variant="ghost"
                                            className={
                                                detailWorkspaceStyles.subtleButton
                                            }
                                            render={
                                                <Link
                                                    href={`/sales/orders/${encodeURIComponent(detail.salesOrderId)}?section=receivable`}
                                                />
                                            }
                                        >
                                            查看客户款票
                                            <ArrowUpRightIcon
                                                data-icon="inline-end"
                                                aria-hidden="true"
                                            />
                                        </Button>
                                    </div>
                                ) : null}
                            </AlertDescription>
                        </Alert>
                    ) : null}
                    {showConfirmCredit ? (
                        <Alert variant="warning" role="status">
                            <InfoIcon aria-hidden="true" />
                            <AlertTitle>仓库实收少于申请数量</AlertTitle>
                            <AlertDescription>
                                请核对实退明细并确认冲减金额。
                            </AlertDescription>
                        </Alert>
                    ) : null}

                    <WorkspaceFactGroup title="业务信息">
                        <WorkspaceFactGrid columns={2}>
                            <WorkspaceFactItem
                                label="原销售单"
                                value={
                                    detail.canViewSalesOrder ? (
                                        <Link
                                            id={`returns-workbench-preview-${seg}-order`}
                                            href={`/sales/orders/${encodeURIComponent(detail.salesOrderId)}?section=returns`}
                                            className="num inline-flex items-center gap-1 font-medium text-primary underline-offset-2 hover:underline"
                                        >
                                            <span>
                                                {detail.salesOrderNo ||
                                                    "查看原销售单"}
                                            </span>
                                            <ArrowUpRightIcon
                                                className="size-3.5 shrink-0"
                                                aria-hidden="true"
                                            />
                                        </Link>
                                    ) : (
                                        <span className="num">
                                            {detail.salesOrderNo || "—"}
                                        </span>
                                    )
                                }
                            />
                            <WorkspaceFactItem
                                label="客户"
                                value={detail.customerName}
                            />
                            <WorkspaceFactItem
                                label="处置方式"
                                value={detail.resolutionModeLabel}
                            />
                            <WorkspaceFactItem
                                label="退货路径"
                                value={detail.returnRouteLabel}
                            />
                            <WorkspaceFactItem
                                label="来源采购单"
                                value={
                                    detail.sourcePurchaseOrderId ||
                                    detail.sourcePurchaseOrderNo ? (
                                        canViewPurchaseOrder &&
                                        detail.sourcePurchaseOrderId ? (
                                            <Link
                                                id={`returns-workbench-preview-${seg}-po`}
                                                href={`/procurement/orders/${encodeURIComponent(detail.sourcePurchaseOrderId)}`}
                                                className="num inline-flex items-center gap-1 font-medium text-primary underline-offset-2 hover:underline"
                                            >
                                                <span>
                                                    {detail.sourcePurchaseOrderNo ||
                                                        "查看原采购单"}
                                                </span>
                                                <ArrowUpRightIcon
                                                    className="size-3.5 shrink-0"
                                                    aria-hidden="true"
                                                />
                                            </Link>
                                        ) : (
                                            <span className="num">
                                                {detail.sourcePurchaseOrderNo ||
                                                    "关联采购单"}
                                            </span>
                                        )
                                    ) : (
                                        "公司自有库存"
                                    )
                                }
                            />
                            {detail.sourcePurchaseOrderId ||
                            detail.sourceSupplierName ? (
                                <WorkspaceFactItem
                                    label="供应商"
                                    value={detail.sourceSupplierName}
                                />
                            ) : null}
                            {detail.sourcePurchaseOrderId ||
                            detail.sourceProcurementOwnerName ? (
                                <WorkspaceFactItem
                                    label="原采购负责人"
                                    value={detail.sourceProcurementOwnerName}
                                />
                            ) : null}
                            {detail.applicationBatchId ||
                            detail.siblingCases.length > 0 ? (
                                <WorkspaceFactItem
                                    label="同批拆单关联单据"
                                    span="full"
                                    value={
                                        detail.siblingCases.length > 0 ? (
                                            <div className="flex flex-wrap items-center gap-2 pt-0.5">
                                                {detail.siblingCases.map(
                                                    (sibling) => {
                                                        const siblingSeg =
                                                            toAutomationIdSegment(
                                                                sibling.id,
                                                            )
                                                        const siblingId = `returns-workbench-preview-${seg}-sibling-${siblingSeg}`
                                                        if (
                                                            onSelectSiblingCase
                                                        ) {
                                                            return (
                                                                <Button
                                                                    key={
                                                                        sibling.id
                                                                    }
                                                                    id={
                                                                        siblingId
                                                                    }
                                                                    type="button"
                                                                    size="xs"
                                                                    variant="outline"
                                                                    className="h-auto gap-1.5 py-1"
                                                                    onClick={() =>
                                                                        onSelectSiblingCase(
                                                                            sibling.id,
                                                                        )
                                                                    }
                                                                >
                                                                    <span className="num text-primary">
                                                                        {
                                                                            sibling.returnNo
                                                                        }
                                                                    </span>
                                                                    <BusinessStatusBadge
                                                                        context="list"
                                                                        label={
                                                                            sibling.statusLabel
                                                                        }
                                                                        tone={
                                                                            sibling.statusTone
                                                                        }
                                                                    />
                                                                </Button>
                                                            )
                                                        }
                                                        return (
                                                            <Link
                                                                key={sibling.id}
                                                                id={siblingId}
                                                                href={`/sales/returns?tab=sales&q=${encodeURIComponent(sibling.returnNo)}`}
                                                                className="inline-flex items-center gap-1.5 rounded-md border border-border/70 bg-background px-2 py-1 text-xs font-medium text-foreground transition-colors hover:bg-muted/60"
                                                            >
                                                                <span className="num text-primary">
                                                                    {
                                                                        sibling.returnNo
                                                                    }
                                                                </span>
                                                                <BusinessStatusBadge
                                                                    context="list"
                                                                    label={
                                                                        sibling.statusLabel
                                                                    }
                                                                    tone={
                                                                        sibling.statusTone
                                                                    }
                                                                />
                                                                <ArrowUpRightIcon
                                                                    className="size-3 text-muted-foreground"
                                                                    aria-hidden="true"
                                                                />
                                                            </Link>
                                                        )
                                                    },
                                                )}
                                            </div>
                                        ) : (
                                            "同批拆单（暂无其他关联分单）"
                                        )
                                    }
                                />
                            ) : null}
                            {detail.creditAmount != null ? (
                                <WorkspaceFactItem
                                    label="拟红字冲减"
                                    value={
                                        <MoneyValue
                                            value={detail.creditAmount}
                                            display="exact"
                                        />
                                    }
                                />
                            ) : null}
                            {detail.amountAdjustmentReason ? (
                                <WorkspaceFactItem
                                    label="金额调整说明"
                                    value={detail.amountAdjustmentReason}
                                />
                            ) : null}
                            {detail.creditPostedAmount != null ? (
                                <WorkspaceFactItem
                                    label="实冲红字金额"
                                    value={
                                        <MoneyValue
                                            value={detail.creditPostedAmount}
                                            display="exact"
                                        />
                                    }
                                />
                            ) : null}
                            {detail.creditPostedAt != null ? (
                                <WorkspaceFactItem
                                    label="红字入账时间"
                                    value={
                                        <span className="num">
                                            {formatDateTime(
                                                new Date(
                                                    detail.creditPostedAt *
                                                        1000,
                                                ).toISOString(),
                                                "full",
                                            )}
                                        </span>
                                    }
                                />
                            ) : null}
                            {detail.creditPostedAdjustmentReason ? (
                                <WorkspaceFactItem
                                    label="核定金额说明"
                                    value={detail.creditPostedAdjustmentReason}
                                    span="full"
                                />
                            ) : null}
                            {detail.keepInWarehouseConfirmedAt != null ? (
                                <WorkspaceFactItem
                                    label="留仓自售确认时间"
                                    value={
                                        <span className="num">
                                            {formatDateTime(
                                                new Date(
                                                    detail.keepInWarehouseConfirmedAt *
                                                        1000,
                                                ).toISOString(),
                                                "full",
                                            )}
                                        </span>
                                    }
                                />
                            ) : null}
                            {detail.keepInWarehouseNote ? (
                                <WorkspaceFactItem
                                    label="留仓备注"
                                    value={detail.keepInWarehouseNote}
                                    span="full"
                                />
                            ) : null}
                            <WorkspaceFactItem
                                label="异常说明"
                                value={detail.reason.trim()}
                                span="full"
                            />
                            {detail.inspectionNote ? (
                                <WorkspaceFactItem
                                    label="仓储验收备注"
                                    value={detail.inspectionNote}
                                    span="full"
                                />
                            ) : null}
                            {detail.completionNote ? (
                                <WorkspaceFactItem
                                    label="结案说明"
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
                        surface="sales-return-case-preview"
                        documentType="SalesReturnCase"
                        documentId={detail.id}
                        documentVersion={detail.version}
                        compact
                        historyInDraft
                    />

                    <WorkspaceFactGroup
                        title={`退货 / 异常明细（${detail.lines.length}）`}
                        divider
                    >
                        <Table
                            aria-label="退货 / 异常明细"
                            className="text-body-compact"
                        >
                            <TableHeader className="bg-transparent [&_th]:bg-surface-sunken [&_th]:hover:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                                <TableRow>
                                    <TableHead>商品明细</TableHead>
                                    <TableHead data-align="end">
                                        申请数量
                                    </TableHead>
                                    {showWarehouseColumns ? (
                                        <>
                                            <TableHead data-align="end">
                                                累计实退
                                            </TableHead>
                                            <TableHead>质检结论</TableHead>
                                            <TableHead data-align="end">
                                                合格 / 不合格
                                            </TableHead>
                                        </>
                                    ) : null}
                                    {isReship ? (
                                        <TableHead data-align="end">
                                            已补 / 待补
                                        </TableHead>
                                    ) : null}
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {detail.lines.map((line, index) => {
                                    const name =
                                        line.productName ||
                                        `商品明细 ${index + 1}`
                                    const spec =
                                        line.specification &&
                                        line.specification !== "无规格"
                                            ? line.specification
                                            : undefined
                                    const unit = line.unit ?? ""
                                    return (
                                        <TableRow key={line.id}>
                                            <TableCell className="whitespace-normal">
                                                <div className="font-medium text-foreground">
                                                    {name}
                                                </div>
                                                {spec ? (
                                                    <div className="num mt-0.5 text-xs text-muted-foreground">
                                                        {spec}
                                                    </div>
                                                ) : null}
                                            </TableCell>
                                            <TableCell data-align="end">
                                                <QuantityValue
                                                    value={
                                                        line.requestedQuantity
                                                    }
                                                    unit={unit}
                                                />
                                            </TableCell>
                                            {showWarehouseColumns ? (
                                                <>
                                                    <TableCell data-align="end">
                                                        {line.receivedQuantity !=
                                                        null ? (
                                                            <QuantityValue
                                                                value={
                                                                    line.receivedQuantity
                                                                }
                                                                unit={unit}
                                                            />
                                                        ) : (
                                                            <TableEmptyCell />
                                                        )}
                                                    </TableCell>
                                                    <TableCell>
                                                        {line.qualityResult ? (
                                                            <span>
                                                                {QUALITY_RESULT_LABEL[
                                                                    line
                                                                        .qualityResult
                                                                ] ??
                                                                    line.qualityResult}
                                                            </span>
                                                        ) : (
                                                            <TableEmptyCell />
                                                        )}
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        {line.restockableQuantity !=
                                                        null ? (
                                                            <span className="inline-flex items-baseline justify-end gap-1">
                                                                <QuantityValue
                                                                    value={
                                                                        line.restockableQuantity
                                                                    }
                                                                    unit={unit}
                                                                />
                                                                {line.unqualifiedQuantity !=
                                                                null ? (
                                                                    <span className="num text-xs text-muted-foreground">
                                                                        /{" "}
                                                                        {
                                                                            line.unqualifiedQuantity
                                                                        }
                                                                    </span>
                                                                ) : null}
                                                            </span>
                                                        ) : (
                                                            <TableEmptyCell />
                                                        )}
                                                    </TableCell>
                                                </>
                                            ) : null}
                                            {isReship ? (
                                                <TableCell data-align="end">
                                                    <span className="inline-flex items-baseline justify-end gap-1">
                                                        <QuantityValue
                                                            value={
                                                                line.reshippedQuantity
                                                            }
                                                            unit={unit}
                                                        />
                                                        <span className="num text-xs text-muted-foreground">
                                                            / 待补{" "}
                                                            {
                                                                line.remainingReshipQuantity
                                                            }
                                                        </span>
                                                    </span>
                                                </TableCell>
                                            ) : null}
                                        </TableRow>
                                    )
                                })}
                            </TableBody>
                        </Table>
                    </WorkspaceFactGroup>

                    {materialFiles.length > 0 ? (
                        <WorkspaceFactGroup
                            title={`异常凭证附件（${materialFiles.length}）`}
                            divider
                        >
                            <MaterialFileList
                                files={materialFiles}
                                idPrefix={`returns-workbench-preview-${seg}-evidence`}
                                canPreview={() => true}
                                downloadVariant="ghost"
                                downloadButtonClassName={
                                    detailWorkspaceStyles.subtleButton
                                }
                                className="[&>ul]:rounded-none [&>ul]:border-0 [&>ul]:bg-transparent [&>ul>li]:px-0 [&>ul>li]:py-2 [&>ul>li]:first:pt-0.5 [&>ul>li]:last:pb-0"
                                onPreview={(file) => {
                                    setActiveFileId(file.id)
                                    setViewerOpen(true)
                                }}
                            />
                        </WorkspaceFactGroup>
                    ) : null}
                </div>
            </QuickPreviewSheet>

            {materialFiles.length > 0 ? (
                <UnifiedMaterialViewer
                    mode="dialog"
                    open={viewerOpen}
                    onOpenChange={setViewerOpen}
                    files={materialFiles}
                    activeFileId={activeFileId}
                    onActiveFileChange={setActiveFileId}
                    idPrefix={`returns-workbench-preview-${seg}-viewer`}
                />
            ) : null}
        </>
    )
}
