"use client"

import { useMemo, useState } from "react"
import Link from "next/link"
import { ArrowUpRightIcon, CheckIcon, CopyIcon, InfoIcon } from "lucide-react"

import {
    BusinessStatusBadge,
    DetailInlineTable,
    MaterialFileList,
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
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { toast } from "@/components/ui/toast"
import {
    downloadFileAsset,
    fetchFileAssetPreviewBlob,
} from "@/features/file-assets/api"
import type {
    SalesReturnCaseRow,
    SalesReturnQualityResult,
} from "@/features/sales-orders/api/sales-return-cases"

const QUALITY_RESULT_LABEL: Record<SalesReturnQualityResult, string> = {
    qualified: "合格（可入库）",
    unqualified: "不合格（不可入库）",
}
import { isPositiveQty } from "@/features/sales-orders/lib/acceptance-model"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { compareDecimal } from "@/lib/fixed-decimal"
import {
    hasPendingWarehouseInspection,
    type SalesReturnWorkbenchRow,
} from "../api/sales-returns-workbench"

export function SalesReturnCasePreviewSheet({
    row,
    open,
    onOpenChange,
    canInspect,
    canReship,
    canComplete,
    canVoid,
    onInspect,
    onReship,
    onComplete,
    onVoid,
}: {
    row: SalesReturnWorkbenchRow | null
    open: boolean
    onOpenChange: (open: boolean) => void
    canInspect: boolean
    canReship: boolean
    canComplete: boolean
    canVoid: boolean
    onInspect: (row: SalesReturnCaseRow) => void
    onReship: (row: SalesReturnCaseRow) => void
    onComplete: (row: SalesReturnCaseRow) => void
    onVoid: (row: SalesReturnCaseRow) => void
}) {
    const [copied, setCopied] = useState(false)
    const [viewerOpen, setViewerOpen] = useState(false)
    const [activeFileId, setActiveFileId] = useState<string | undefined>()

    const materialFiles = useMemo<MaterialFileItem[]>(() => {
        if (!row) return []
        return row.evidenceAttachmentIds.map((assetId, index) => ({
            id: assetId,
            name: `异常凭证 ${index + 1}`,
            loadPreview: () => fetchFileAssetPreviewBlob(assetId),
            onDownload: async () => {
                await downloadFileAsset(
                    assetId,
                    `${row.returnNo}-凭证-${index + 1}`,
                )
            },
        }))
    }, [row])

    if (!row) {
        return (
            <QuickPreviewSheet
                idPrefix="returns-workbench-sales-preview"
                open={open}
                onOpenChange={onOpenChange}
                size="detail"
                title="售后处理单详情"
            >
                <div className="px-sheet-inline py-6 text-xs text-muted-foreground">
                    请选择一条售后处理单查看详情。
                </div>
            </QuickPreviewSheet>
        )
    }

    const seg = toAutomationIdSegment(row.id)
    const isTerminal = row.status === "completed" || row.status === "voided"
    const isReship = row.resolutionMode === "reship"
    const hasRemainingReship = row.lines.some((line) =>
        isPositiveQty(line.remainingReshipQuantity),
    )
    const hasPendingInspect = hasPendingWarehouseInspection(row)
    const hasAnyExecution = row.lines.some(
        (line) =>
            (line.receivedQuantity != null &&
                compareDecimal(line.receivedQuantity, "0", 6) > 0) ||
            isPositiveQty(line.reshippedQuantity),
    )

    const showInspect =
        canInspect &&
        !isTerminal &&
        row.returnRoute === "company_warehouse" &&
        hasPendingInspect
    const showReship =
        canReship && !isTerminal && isReship && hasRemainingReship
    const showComplete =
        canComplete &&
        row.canViewSalesOrder &&
        !isTerminal &&
        row.returnRoute !== "direct_to_supplier" &&
        (row.returnRoute !== "company_warehouse" || !hasPendingInspect) &&
        (!isReship || !hasRemainingReship)
    const showVoid =
        canVoid &&
        row.canViewSalesOrder &&
        !isTerminal &&
        !hasAnyExecution &&
        row.status !== "pending_finance"
    const showWarehouseColumns =
        row.returnRoute === "company_warehouse" ||
        row.lines.some((line) => line.receivedQuantity != null)

    const discoveredAtLabel = formatDateTime(
        new Date(row.discoveredAt * 1000).toISOString(),
        "full",
    )

    const copyReturnNo = async () => {
        try {
            await navigator.clipboard.writeText(row.returnNo)
            setCopied(true)
            toast.add({
                type: "success",
                title: "已复制售后处理单号",
                description: row.returnNo,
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
        showInspect || showReship || showComplete || showVoid ? (
            <>
                {showVoid ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-void`}
                        type="button"
                        size="sm"
                        variant="ghost"
                        className={detailWorkspaceStyles.quietDangerButton}
                        onClick={() => onVoid(row)}
                    >
                        作废
                    </Button>
                ) : null}
                {showComplete ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-complete`}
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => onComplete(row)}
                    >
                        确认结案
                    </Button>
                ) : null}
                {showInspect ? (
                    <Button
                        id={`returns-workbench-preview-${seg}-inspect`}
                        type="button"
                        size="sm"
                        variant="default"
                        onClick={() => onInspect(row)}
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
                        onClick={() => onReship(row)}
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
                identity={`${row.caseTypeLabel} · ${row.resolutionModeLabel}`}
                title={
                    <span className="inline-flex min-w-0 items-center gap-1.5">
                        <span className="num truncate select-all">
                            {row.returnNo}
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
                            label={row.statusLabel}
                            tone={row.statusTone}
                        />
                        <span>{row.returnRouteLabel}</span>
                        <span className="num">发现于 {discoveredAtLabel}</span>
                    </div>
                }
                footer={footerActions}
            >
                <div className="min-h-0 flex-1 space-y-5 overflow-y-auto px-sheet-inline py-5">
                    {row.status === "pending_finance" ? (
                        <Alert variant="info" role="status">
                            <InfoIcon aria-hidden="true" />
                            <AlertTitle>待改单及客户款票处理</AlertTitle>
                            <AlertDescription className="space-y-2">
                                <p>
                                    实物退货已核实，请跟进原销售单变更减量或客户退款
                                    /
                                    红字发票；款票与关联采购退货闭环后即可结案。
                                </p>
                                {row.canViewSalesOrder ? (
                                    <div className="flex flex-wrap items-center gap-2 pt-0.5">
                                        <Button
                                            id={`returns-workbench-preview-${seg}-go-change`}
                                            type="button"
                                            size="xs"
                                            variant="outline"
                                            render={
                                                <Link
                                                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=versions`}
                                                />
                                            }
                                        >
                                            前往销售改单
                                            <ArrowUpRightIcon
                                                data-icon="inline-end"
                                                aria-hidden="true"
                                            />
                                        </Button>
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
                                                    href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=receivable`}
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

                    <WorkspaceFactGroup title="业务信息">
                        <WorkspaceFactGrid columns={2}>
                            <WorkspaceFactItem
                                label="原销售单"
                                value={
                                    row.canViewSalesOrder ? (
                                        <Link
                                            id={`returns-workbench-preview-${seg}-order`}
                                            href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=returns`}
                                            className="num inline-flex items-center gap-1 font-medium text-primary underline-offset-2 hover:underline"
                                        >
                                            <span>
                                                {row.salesOrderNo ||
                                                    "查看原销售单"}
                                            </span>
                                            <ArrowUpRightIcon
                                                className="size-3.5 shrink-0"
                                                aria-hidden="true"
                                            />
                                        </Link>
                                    ) : (
                                        <span className="num">
                                            {row.salesOrderNo || "—"}
                                        </span>
                                    )
                                }
                            />
                            <WorkspaceFactItem
                                label="客户"
                                value={row.customerName}
                            />
                            <WorkspaceFactItem
                                label="处置方式"
                                value={row.resolutionModeLabel}
                            />
                            <WorkspaceFactItem
                                label="退货路径"
                                value={row.returnRouteLabel}
                            />
                            <WorkspaceFactItem
                                label="异常说明"
                                value={row.reason.trim()}
                                span="full"
                            />
                            {row.inspectionNote ? (
                                <WorkspaceFactItem
                                    label="仓储验收备注"
                                    value={row.inspectionNote}
                                    span="full"
                                />
                            ) : null}
                            {row.completionNote ? (
                                <WorkspaceFactItem
                                    label="结案说明"
                                    value={row.completionNote}
                                    span="full"
                                />
                            ) : null}
                            {row.voidReason ? (
                                <WorkspaceFactItem
                                    label="作废原因"
                                    value={row.voidReason}
                                    span="full"
                                />
                            ) : null}
                        </WorkspaceFactGrid>
                    </WorkspaceFactGroup>

                    <WorkspaceFactGroup
                        title={`退货 / 异常明细（${row.lines.length}）`}
                        divider
                    >
                        <DetailInlineTable frame="scroll">
                            <Table>
                                <TableHeader>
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
                                    {row.lines.map((line, index) => {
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
                                                                        unit={
                                                                            unit
                                                                        }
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
                        </DetailInlineTable>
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
