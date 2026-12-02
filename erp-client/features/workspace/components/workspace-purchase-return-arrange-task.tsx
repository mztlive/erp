"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import Link from "next/link"
import {
    ArrowUpRightIcon,
    CheckCircle2Icon,
    FileTextIcon,
    InfoIcon,
    PanelRightCloseIcon,
    RefreshCwIcon,
    XIcon,
} from "lucide-react"

import {
    BusinessFailureState,
    DetailInlineTable,
    DetailWorkspaceMeta,
    PaperDocumentViewport,
    QuantityValue,
    TableEmptyCell,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    WorkspaceProcessingPane,
    WorkspaceTaskFooter,
    useWorkspaceInspectorMode,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { PurchaseOrderPaperDocument } from "@/features/purchase-orders/components/purchase-order-paper-document"
import { usePurchaseOrderCenterQuery } from "@/features/purchase-orders/hooks/queries"
import type { SalesReturnLineRow } from "@/features/sales-orders/api/sales-return-cases"
import {
    SalesReturnKeepInWarehouseDialog,
    SalesReturnWaiveSupplierRecoveryDialog,
} from "@/features/sales-orders/components/sales-return-case-disposition-dialogs"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { useWorkItemDetailQuery } from "@/features/work-items/queries"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { hasPermission } from "@/lib/permissions"
import { salesReturnActionText } from "@/lib/ui-text"
import { subscribeWorkspaceHotkeyAction } from "@/lib/workspace-hotkeys"
import type { WorkspaceWorkItem } from "../types"
import { WorkspaceDocumentPaperDialog } from "./workspace-document-paper-dialog"
import { WorkspaceReturnEvidence } from "./workspace-return-evidence"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

function ArrangeTaskSkeleton() {
    return (
        <div className="space-y-5 py-2" aria-busy="true">
            <span className="sr-only">正在读取退货安排资料…</span>
            <div className="grid grid-cols-1 gap-4 @sm/document:grid-cols-3">
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
            </div>
            <Skeleton className="h-28 w-full rounded-md" />
        </div>
    )
}

function lineUnqualifiedQty(line: SalesReturnLineRow): string | undefined {
    return (line as SalesReturnLineRow & { unqualifiedQuantity?: string })
        .unqualifiedQuantity
}

/**
 * 采购退货安排工作面（`PURCHASE_RETURN_ARRANGE`）：
 * 销售退货入仓验收完成后，引导采购负责人发起退供或确认留仓自售。
 */
export function WorkspacePurchaseReturnArrangeTask({
    item,
    onTaskCompleted,
}: {
    item: WorkspaceWorkItem
    onTaskCompleted?: (id: string) => void
}) {
    const idPrefix = `workspace-purchase-return-arrange-${toAutomationIdSegment(item.workItemId)}`
    const profile = useAccountProfileQuery()
    const permissions = profile.data?.permissions
    const canReadPurchaseOrder =
        profile.isSuccess && hasPermission(permissions, "purchase_order:detail")
    const canReadSalesReturnCase =
        profile.isSuccess &&
        hasPermission(permissions, "sales_return_case:detail")
    const canListSalesReturns =
        profile.isSuccess &&
        hasPermission(permissions, "sales_return_case:list")
    const canWaiveSupplierRecovery =
        profile.isSuccess &&
        hasPermission(permissions, "sales_return_case:waive_supplier_recovery")

    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(
        canReadSalesReturnCase ? caseId : "",
    )
    const purchaseQuery = usePurchaseOrderCenterQuery(
        canReadPurchaseOrder ? item.businessObjectId : "",
    )
    const taskQuery = useWorkItemDetailQuery(item.workItemId)
    const canCreatePurchaseReturn =
        canReadPurchaseOrder &&
        hasPermission(permissions, "purchase_return_order:create") &&
        (taskQuery.data?.allowed_actions ?? item.allowedActions).includes(
            "PROCESS",
        )

    const [railOpen, setRailOpen] = useState(false)
    const [narrowOpen, setNarrowOpen] = useState(false)
    const [keepInWarehouseOpen, setKeepInWarehouseOpen] = useState(false)
    const [waiveRecoveryOpen, setWaiveRecoveryOpen] = useState(false)
    const [wide, setWide] = useState(false)
    const surfaceRef = useRef<HTMLDivElement>(null)
    const inspector = useWorkspaceInspectorMode()
    const useRail = wide && !inspector
    const notified = useRef(false)

    const notifyCompleted = useCallback(() => {
        if (notified.current) return
        notified.current = true
        onTaskCompleted?.(item.workItemId)
    }, [item.workItemId, onTaskCompleted])

    const taskStatus = taskQuery.data?.status ?? item.status
    const isTaskDone = taskStatus !== "OPEN"

    useEffect(() => {
        if (taskQuery.data?.status === "COMPLETED" && !taskQuery.isFetching) {
            notifyCompleted()
        }
    }, [taskQuery.data?.status, taskQuery.isFetching, notifyCompleted])

    useEffect(() => {
        const surface = surfaceRef.current
        if (!surface) return
        const target = surface.closest<HTMLElement>("#main-content") ?? surface
        const sync = () => setWide(target.clientWidth >= 960)
        sync()
        if (typeof ResizeObserver === "undefined") return
        const observer = new ResizeObserver(sync)
        observer.observe(target)
        return () => observer.disconnect()
    }, [])

    useEffect(() => {
        if (inspector || !canReadPurchaseOrder) return
        return subscribeWorkspaceHotkeyAction((action) => {
            if (action !== "toggle-rail") return
            if (useRail) setRailOpen((open) => !open)
            else setNarrowOpen((open) => !open)
        })
    }, [canReadPurchaseOrder, inspector, useRail])

    const row = salesReturn.data
    const isNoPhysicalReturn = row?.returnRoute === "no_physical_return"
    const canKeepInWarehouse = row?.canKeepInWarehouse === true
    const showWaiveSupplierRecovery =
        canWaiveSupplierRecovery && row?.canWaiveSupplierRecovery === true
    const purchaseOrder = canReadPurchaseOrder ? purchaseQuery.data : undefined
    const purchaseNo =
        purchaseOrder?.identity.purchaseNo || item.stableNumber || undefined
    const supplier =
        purchaseOrder?.header.supplierSnapshot ||
        item.counterpartyName ||
        undefined

    const handleRefresh = () => {
        void Promise.all([
            taskQuery.refetch(),
            caseId && canReadSalesReturnCase
                ? salesReturn.refetch()
                : undefined,
            canReadPurchaseOrder ? purchaseQuery.refetch() : undefined,
        ])
    }

    const referenceActive = useRail ? railOpen : narrowOpen
    const referenceRail =
        referenceActive && canReadPurchaseOrder ? (
            <div className="flex h-full min-h-0 min-w-0 flex-col bg-card">
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border/60 py-2.5 pr-1">
                    <div className="min-w-0">
                        <h2 className="truncate text-body-compact font-semibold text-foreground">
                            原采购单对照
                        </h2>
                        {purchaseNo ? (
                            <p className="num truncate text-xs text-muted-foreground select-all">
                                {purchaseNo}
                            </p>
                        ) : null}
                    </div>
                    <Button
                        id={`${idPrefix}-reference-close`}
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        aria-label="收起原采购单对照栏"
                        onClick={() => {
                            setRailOpen(false)
                            setNarrowOpen(false)
                        }}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-3">
                    {purchaseQuery.isPending ? (
                        <div className="flex min-h-48 items-center justify-center py-10">
                            <p className="flex items-center gap-2 text-xs text-muted-foreground">
                                <Spinner aria-hidden="true" />
                                正在读取采购单…
                            </p>
                        </div>
                    ) : purchaseQuery.isError ? (
                        <BusinessFailureState
                            id={`${idPrefix}-reference-retry`}
                            title="采购单读取失败"
                            error={purchaseQuery.error}
                            onRetry={() => void purchaseQuery.refetch()}
                        />
                    ) : purchaseOrder ? (
                        <PaperDocumentViewport
                            id={`${idPrefix}-reference-paper`}
                            fitMode="width"
                            fitKey={item.businessObjectId}
                            role="region"
                            aria-label="采购单纸面"
                            tabIndex={0}
                            className="bg-transparent p-0"
                        >
                            <PurchaseOrderPaperDocument
                                order={purchaseOrder}
                                compact
                            />
                        </PaperDocumentViewport>
                    ) : null}
                </div>
            </div>
        ) : null

    const footerSummary = row ? (
        <span className="num text-xs text-muted-foreground">
            售后单 {row.returnNo} · 共 {row.lines.length} 行
        </span>
    ) : undefined

    const footerActions = !isTaskDone ? (
        <div className="flex flex-wrap items-center gap-2">
            <Button
                id={`${idPrefix}-refresh-status`}
                type="button"
                size="sm"
                variant="ghost"
                disabled={taskQuery.isFetching || salesReturn.isFetching}
                onClick={handleRefresh}
            >
                <RefreshCwIcon data-icon="inline-start" aria-hidden="true" />
                刷新任务状态
            </Button>
            {canKeepInWarehouse ? (
                <Button
                    id={`${idPrefix}-keep-in-warehouse`}
                    type="button"
                    size="sm"
                    variant={canCreatePurchaseReturn ? "outline" : "default"}
                    onClick={() => setKeepInWarehouseOpen(true)}
                >
                    {salesReturnActionText.keepInWarehouse}
                </Button>
            ) : null}
            {showWaiveSupplierRecovery ? (
                <Button
                    id={`${idPrefix}-waive-supplier-recovery`}
                    type="button"
                    size="sm"
                    variant={canCreatePurchaseReturn ? "outline" : "default"}
                    onClick={() => setWaiveRecoveryOpen(true)}
                >
                    {salesReturnActionText.waiveSupplierRecovery}
                </Button>
            ) : null}
            {canCreatePurchaseReturn ? (
                <Button
                    id={`${idPrefix}-go-purchase-returns`}
                    size="sm"
                    variant="default"
                    render={
                        <Link
                            href={`/procurement/orders/${encodeURIComponent(item.businessObjectId)}?section=returns`}
                        />
                    }
                >
                    前往采购单安排退货
                    <ArrowUpRightIcon
                        data-icon="inline-end"
                        aria-hidden="true"
                    />
                </Button>
            ) : null}
        </div>
    ) : undefined

    return (
        <div ref={surfaceRef} className="flex min-h-0 min-w-0 flex-1 flex-col">
            <WorkspaceProcessingPane
                archetype="action"
                className="@container/document"
                idPrefix={idPrefix}
                contextRail={
                    useRail && canReadPurchaseOrder
                        ? {
                              collapsible: true,
                              resizable: true,
                              allowOnFullWidth: true,
                              defaultWidthPercent: 38,
                              minWidthPercent: 26,
                              maxWidthPercent: 52,
                              storageKey:
                                  "erp.workspace.purchaseReturnArrangeRailWidth",
                              collapsed: !railOpen,
                              onCollapsedChange: (collapsed) =>
                                  setRailOpen(!collapsed),
                              label: "对照原采购单",
                              content: referenceRail,
                          }
                        : undefined
                }
                header={
                    <WorkspaceTaskIdentityHeader
                        item={item}
                        title="采购退货安排"
                        compact
                        subtitle={
                            <DetailWorkspaceMeta
                                items={[
                                    supplier,
                                    purchaseNo ? (
                                        <span
                                            key="po-no"
                                            className="num select-all"
                                        >
                                            {purchaseNo}
                                        </span>
                                    ) : null,
                                    row?.returnNo ? (
                                        <span
                                            key="ret-no"
                                            className="num select-all"
                                        >
                                            售后单 {row.returnNo}
                                        </span>
                                    ) : null,
                                    item.dueAt && item.dueAtLabel ? (
                                        <span key="due" className="num">
                                            截止 {item.dueAtLabel}
                                        </span>
                                    ) : null,
                                ]}
                            />
                        }
                    >
                        {canReadPurchaseOrder ? (
                            <Button
                                id={`${idPrefix}-reference-toggle`}
                                type="button"
                                variant={
                                    useRail && referenceActive
                                        ? "secondary"
                                        : "ghost"
                                }
                                size="sm"
                                aria-pressed={
                                    useRail ? referenceActive : undefined
                                }
                                onClick={() => {
                                    if (useRail) setRailOpen((open) => !open)
                                    else setNarrowOpen((open) => !open)
                                }}
                            >
                                {useRail && referenceActive ? (
                                    <PanelRightCloseIcon
                                        aria-hidden="true"
                                        data-icon="inline-start"
                                    />
                                ) : (
                                    <FileTextIcon
                                        aria-hidden="true"
                                        data-icon="inline-start"
                                    />
                                )}
                                {useRail && referenceActive
                                    ? "收起采购单"
                                    : "对照采购单"}
                            </Button>
                        ) : null}
                        {canListSalesReturns && row?.returnNo ? (
                            <Button
                                id={`${idPrefix}-open-return`}
                                size="sm"
                                variant="outline"
                                render={
                                    <Link
                                        href={`/sales/returns?tab=sales&q=${encodeURIComponent(row.returnNo)}`}
                                    />
                                }
                            >
                                查看售后单
                            </Button>
                        ) : null}
                    </WorkspaceTaskIdentityHeader>
                }
                aria-label="采购退货安排"
            >
                {!profile.isPending && !canReadSalesReturnCase ? (
                    <BusinessFailureState
                        kind="permission"
                        title="无权查看关联售后处理单"
                        error={new Error("请联系管理员开通售后单查看权限。")}
                    />
                ) : !caseId || salesReturn.isError ? (
                    <BusinessFailureState
                        id={`${idPrefix}-retry`}
                        title="售后退货资料读取失败"
                        error={
                            salesReturn.error ??
                            new Error("未找到关联售后单，请刷新任务后重试。")
                        }
                        onRetry={() => {
                            if (caseId) void salesReturn.refetch()
                        }}
                    />
                ) : profile.isPending || salesReturn.isPending || !row ? (
                    <ArrangeTaskSkeleton />
                ) : (
                    <div className="space-y-5">
                        {isTaskDone ? (
                            <Alert variant="success" role="status">
                                <CheckCircle2Icon aria-hidden="true" />
                                <AlertTitle>采购退货安排已完成</AlertTitle>
                                <AlertDescription>
                                    {row.supplierRecoveryWaivedAt != null
                                        ? row.supplierRecoveryWaivedNote?.trim()
                                            ? `已确认无需向供应商追偿（内部承担）：${row.supplierRecoveryWaivedNote.trim()}`
                                            : "已确认无需向供应商追偿（内部承担）"
                                        : row.keepInWarehouseConfirmedAt != null
                                          ? "已确认留仓自售，采购应付继续按原采购单结算。"
                                          : "本待办已完结。"}
                                </AlertDescription>
                            </Alert>
                        ) : isNoPhysicalReturn ? (
                            <Alert variant="info" role="status">
                                <InfoIcon aria-hidden="true" />
                                <AlertTitle>
                                    无实物退回售后已通过审批，请核对供应商追偿安排
                                </AlertTitle>
                                <AlertDescription>
                                    {canCreatePurchaseReturn
                                        ? "如需向供应商追偿，请在原采购单新建采购退货单（无实物退回模式）并关联本售后单。"
                                        : null}
                                    {showWaiveSupplierRecovery
                                        ? `如无需向供应商追偿，请点击「${salesReturnActionText.waiveSupplierRecovery}」确认内部承担。`
                                        : null}
                                    {!canCreatePurchaseReturn &&
                                    !showWaiveSupplierRecovery
                                        ? "请核对下方售后商品明细。"
                                        : null}
                                </AlertDescription>
                            </Alert>
                        ) : (
                            <Alert variant="info" role="status">
                                <InfoIcon aria-hidden="true" />
                                <AlertTitle>
                                    退货已入仓验收，请核对处置方式
                                </AlertTitle>
                                <AlertDescription>
                                    {canCreatePurchaseReturn
                                        ? "退回供应商时，在原采购单新建采购退货单并关联本售后单。"
                                        : null}
                                    {canKeepInWarehouse
                                        ? "商品留在公司仓时，确认留仓自售。"
                                        : null}
                                    {!canCreatePurchaseReturn &&
                                    !canKeepInWarehouse
                                        ? "请核对下方实收数量及质检结果。"
                                        : null}
                                </AlertDescription>
                            </Alert>
                        )}

                        <WorkspaceFactGroup
                            title="关联售后与采购信息"
                            actions={
                                <StatusBadge
                                    label={row.statusLabel}
                                    tone={row.statusTone}
                                />
                            }
                        >
                            <WorkspaceFactGrid columns={3}>
                                <WorkspaceFactItem
                                    label="售后处理单号"
                                    value={row.returnNo}
                                    numeric
                                    selectable
                                />
                                <WorkspaceFactItem
                                    label="原采购单号"
                                    value={purchaseNo}
                                    numeric
                                    selectable
                                />
                                <WorkspaceFactItem
                                    label="供应商"
                                    value={supplier}
                                />
                                <WorkspaceFactItem
                                    label="异常类型"
                                    value={row.caseTypeLabel}
                                />
                                <WorkspaceFactItem
                                    label="退货路径"
                                    value={row.returnRouteLabel}
                                />
                                <WorkspaceFactItem
                                    label="原销售单"
                                    value={row.salesOrderNo}
                                    numeric
                                    selectable
                                />
                                <WorkspaceFactItem
                                    label="异常说明"
                                    value={row.reason.trim()}
                                    span="full"
                                />
                            </WorkspaceFactGrid>
                        </WorkspaceFactGroup>

                        <WorkspaceReturnEvidence
                            attachmentIds={row.evidenceAttachmentIds}
                            returnNo={row.returnNo}
                            idPrefix={idPrefix}
                        />

                        <WorkspaceFactGroup
                            title={
                                isNoPhysicalReturn
                                    ? "售后商品明细"
                                    : "已验收退回商品明细"
                            }
                            divider
                        >
                            <DetailInlineTable frame="inline">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>商品明细</TableHead>
                                            <TableHead data-align="end">
                                                {isNoPhysicalReturn
                                                    ? "申请数量"
                                                    : "申请退回"}
                                            </TableHead>
                                            {!isNoPhysicalReturn ? (
                                                <>
                                                    <TableHead data-align="end">
                                                        实退数量
                                                    </TableHead>
                                                    <TableHead data-align="end">
                                                        合格入库
                                                    </TableHead>
                                                    <TableHead data-align="end">
                                                        不合格（待退）
                                                    </TableHead>
                                                </>
                                            ) : null}
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {row.lines.map((line, index) => {
                                            const sourceLine =
                                                purchaseOrder?.currentContent.lines.find(
                                                    (source) =>
                                                        source.salesOrderLineId ===
                                                        line.salesOrderLineId,
                                                )
                                            const name =
                                                sourceLine?.itemName ||
                                                line.productName ||
                                                `商品明细 ${index + 1}`
                                            const spec =
                                                line.specification &&
                                                line.specification !== "无规格"
                                                    ? line.specification
                                                    : undefined
                                            const unit =
                                                sourceLine?.unitName ??
                                                line.unit ??
                                                ""
                                            const unqualified =
                                                lineUnqualifiedQty(line)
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
                                                    {!isNoPhysicalReturn ? (
                                                        <>
                                                            <TableCell data-align="end">
                                                                {line.receivedQuantity !=
                                                                null ? (
                                                                    <QuantityValue
                                                                        value={
                                                                            line.receivedQuantity
                                                                        }
                                                                        unit={
                                                                            unit
                                                                        }
                                                                    />
                                                                ) : (
                                                                    <TableEmptyCell />
                                                                )}
                                                            </TableCell>
                                                            <TableCell data-align="end">
                                                                {line.restockableQuantity !=
                                                                null ? (
                                                                    <QuantityValue
                                                                        value={
                                                                            line.restockableQuantity
                                                                        }
                                                                        unit={
                                                                            unit
                                                                        }
                                                                    />
                                                                ) : (
                                                                    <TableEmptyCell />
                                                                )}
                                                            </TableCell>
                                                            <TableCell data-align="end">
                                                                {unqualified !=
                                                                null ? (
                                                                    <QuantityValue
                                                                        value={
                                                                            unqualified
                                                                        }
                                                                        unit={
                                                                            unit
                                                                        }
                                                                        className="text-warning-soft-foreground"
                                                                    />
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
                        </WorkspaceFactGroup>

                        <WorkspaceTaskFooter
                            summary={footerSummary}
                            fallback={
                                footerActions ? (
                                    <div className="flex w-full flex-wrap items-center justify-between gap-3 border-t border-border/60 pt-3">
                                        {footerSummary}
                                        <div className="ml-auto">
                                            {footerActions}
                                        </div>
                                    </div>
                                ) : null
                            }
                        >
                            {footerActions}
                        </WorkspaceTaskFooter>
                    </div>
                )}
            </WorkspaceProcessingPane>

            <SalesReturnKeepInWarehouseDialog
                target={keepInWarehouseOpen ? (row ?? null) : null}
                idPrefix={`${idPrefix}-keep-disposition`}
                onClose={() => setKeepInWarehouseOpen(false)}
            />

            <SalesReturnWaiveSupplierRecoveryDialog
                target={waiveRecoveryOpen ? (row ?? null) : null}
                idPrefix={`${idPrefix}-waive-recovery`}
                onClose={() => setWaiveRecoveryOpen(false)}
                onSucceeded={() => {
                    void taskQuery.refetch()
                    if (caseId && canReadSalesReturnCase) {
                        void salesReturn.refetch()
                    }
                    notifyCompleted()
                }}
            />

            {canReadPurchaseOrder && !useRail && narrowOpen ? (
                <WorkspaceDocumentPaperDialog
                    open
                    target={{
                        kind: "purchase_order",
                        objectId: item.businessObjectId,
                        title: purchaseNo || "采购单",
                    }}
                    closeButtonId={`${idPrefix}-paper-close`}
                    onOpenChange={setNarrowOpen}
                />
            ) : null}
        </div>
    )
}
