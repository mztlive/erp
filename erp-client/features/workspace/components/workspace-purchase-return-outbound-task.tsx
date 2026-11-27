"use client"

import { useEffect, useRef, useState } from "react"
import Link from "next/link"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { useStore } from "@tanstack/react-form"
import {
    AlertCircleIcon,
    CheckCircle2Icon,
    FileTextIcon,
    PanelRightCloseIcon,
    XIcon,
} from "lucide-react"

import {
    BusinessFailureState,
    DetailFormGrid,
    DetailInlineTable,
    DetailWorkspaceMeta,
    PaperDocumentViewport,
    QuantityValue,
    ReasonTextareaField,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    WorkspaceProcessingPane,
    WorkspaceTaskFooter,
    useWorkspaceInspectorMode,
} from "@/components/business"
import { useAppForm } from "@/components/form"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { LoadingButton } from "@/components/ui/loading-button"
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
import { toast } from "@/components/ui/toast"
import { useAccountProfileQuery } from "@/features/auth/queries"
import {
    fetchPurchaseReturnOrders,
    outboundPurchaseReturnOrder,
} from "@/features/purchase-orders/api/purchase-return-orders"
import { PurchaseOrderPaperDocument } from "@/features/purchase-orders/components/purchase-order-paper-document"
import { usePurchaseOrderCenterQuery } from "@/features/purchase-orders/hooks/queries"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime } from "@/lib/datetime"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import {
    isWorkspaceFrameActive,
    subscribeWorkspaceHotkeyAction,
} from "@/lib/workspace-hotkeys"
import type { WorkspaceWorkItem } from "../types"
import { WorkspaceDocumentPaperDialog } from "./workspace-document-paper-dialog"
import { WorkspaceReturnEvidence } from "./workspace-return-evidence"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

const NOTE_MAX_CHARS = 170
const NOTE_MAX_BYTES = 512

function validateOutboundNote(
    value: string,
    label = "出库备注",
): string | undefined {
    if (
        Array.from(value).length > NOTE_MAX_CHARS ||
        utf8ByteLength(value) > NOTE_MAX_BYTES
    ) {
        return `${label}不能超过 ${NOTE_MAX_CHARS} 字（${NOTE_MAX_BYTES} 字节）。`
    }
    return undefined
}

function OutboundTaskSkeleton() {
    return (
        <div className="space-y-5 py-2" aria-busy="true">
            <span className="sr-only">正在读取采购退货单…</span>
            <div className="grid grid-cols-1 gap-4 @sm/document:grid-cols-3">
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
            </div>
            <Skeleton className="h-28 w-full rounded-md" />
            <Skeleton className="h-20 w-full rounded-md" />
        </div>
    )
}

export function WorkspacePurchaseReturnOutboundTask({
    item,
    onTaskCompleted,
}: {
    item: WorkspaceWorkItem
    onTaskCompleted?: (id: string) => void
}) {
    const profile = useAccountProfileQuery()
    const canReadPurchaseOrder =
        profile.isSuccess &&
        hasPermission(profile.data.permissions, "purchase_order:detail")
    const canReadSalesReturnCase =
        profile.isSuccess &&
        hasPermission(profile.data.permissions, "sales_return_case:detail")
    const canListSalesReturns =
        profile.isSuccess &&
        hasPermission(profile.data.permissions, "sales_return_case:list")
    const targetReturnId = item.routeContext?.purchaseReturnOrderId ?? ""
    const queryClient = useQueryClient()

    const listQuery = useQuery({
        queryKey: [
            ...queryKeyRoots.purchaseReturnOrders,
            "workspace-task",
            item.businessObjectId,
            targetReturnId,
        ],
        queryFn: () =>
            fetchPurchaseReturnOrders({
                purchaseOrderId: item.businessObjectId,
            }),
        enabled: Boolean(item.businessObjectId),
    })
    const purchaseQuery = usePurchaseOrderCenterQuery(
        canReadPurchaseOrder ? item.businessObjectId : "",
    )
    const purchaseOrder = canReadPurchaseOrder ? purchaseQuery.data : undefined
    const row = targetReturnId
        ? listQuery.data?.rows.find(
              (entry) => entry.purchaseReturnOrderId === targetReturnId,
          )
        : listQuery.data?.rows[0]
    const linkedSalesReturnCaseId =
        row?.salesReturnCaseId ?? item.routeContext?.salesReturnCaseId ?? ""
    const linkedSalesReturn = useSalesReturnCaseQuery(
        canReadSalesReturnCase ? linkedSalesReturnCaseId : "",
    )

    const mutation = useMutation({
        mutationFn: outboundPurchaseReturnOrder,
        meta: { suppressErrorToast: true },
    })
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [completed, setCompleted] = useState(false)
    const [railOpen, setRailOpen] = useState(false)
    const [narrowOpen, setNarrowOpen] = useState(false)
    const [wide, setWide] = useState(false)
    const surfaceRef = useRef<HTMLDivElement>(null)
    const inspector = useWorkspaceInspectorMode()
    const useRail = wide && !inspector

    const idPrefix = `workspace-purchase-return-outbound-${toAutomationIdSegment(item.workItemId)}`
    const purchaseNo =
        purchaseOrder?.identity.purchaseNo || item.stableNumber || undefined
    const supplierName =
        purchaseOrder?.header.supplierSnapshot ||
        item.counterpartyName ||
        undefined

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

    const canExecute = Boolean(
        row &&
        !completed &&
        item.allowedActions.includes("PROCESS") &&
        row.returnMode === "company_warehouse_to_supplier" &&
        (row.status === "pending_execution" || row.status === "draft"),
    )

    const form = useAppForm({
        defaultValues: { note: "", supplierConfirmation: "" },
        onSubmit: async ({ value }) => {
            if (!row || !canExecute || mutation.isPending) return
            setErrorMessage(null)
            const confirmationErr = validateOutboundNote(
                value.supplierConfirmation,
                "供应商确认凭据",
            )
            if (confirmationErr) {
                setErrorMessage(confirmationErr)
                return
            }
            const noteErr = validateOutboundNote(value.note)
            if (noteErr) {
                setErrorMessage(noteErr)
                return
            }
            try {
                const updated = await mutation.mutateAsync({
                    id: row.purchaseReturnOrderId,
                    expectedVersion: row.version,
                    note: value.note.trim() || undefined,
                    supplierConfirmation:
                        value.supplierConfirmation.trim() || undefined,
                })
                setCompleted(true)
                toast.add({
                    type: "success",
                    title: "采购退货出库已完成",
                    description: `${updated.purchaseReturnNo} 已实时扣减仓库可用库存。`,
                })
                await Promise.all(
                    [
                        queryKeyRoots.purchaseReturnOrders,
                        queryKeyRoots.purchaseOrders,
                        queryKeyRoots.salesReturnCases,
                        queryKeyRoots.workItems,
                        queryKeyRoots.workspaceHome,
                        ["inventory"] as const,
                        ["document-timeline"] as const,
                    ].map((queryKey) =>
                        queryClient.invalidateQueries({ queryKey }),
                    ),
                )
                onTaskCompleted?.(item.workItemId)
            } catch (error) {
                setErrorMessage(
                    getErrorMessage(
                        error,
                        "执行退货出库失败，请检查库存余额后重试。",
                    ),
                )
            }
        },
    })

    const noteValue = useStore(form.store, (state) => state.values.note)
    const supplierConfirmationValue = useStore(
        form.store,
        (state) => state.values.supplierConfirmation,
    )
    const noteError = validateOutboundNote(noteValue)
    const supplierConfirmationError = validateOutboundNote(
        supplierConfirmationValue,
        "供应商确认凭据",
    )

    useEffect(() => {
        if (!canExecute || mutation.isPending) return
        const onKeyDown = (event: KeyboardEvent) => {
            if (
                !isWorkspaceFrameActive() ||
                event.defaultPrevented ||
                event.isComposing ||
                event.repeat ||
                !(event.metaKey || event.ctrlKey) ||
                event.key !== "Enter" ||
                (event.target instanceof Element &&
                    event.target.closest(
                        '[role="dialog"], [role="alertdialog"]',
                    ))
            ) {
                return
            }
            event.preventDefault()
            void form.handleSubmit()
        }
        window.addEventListener("keydown", onKeyDown)
        return () => window.removeEventListener("keydown", onKeyDown)
    }, [canExecute, form, mutation.isPending])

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
            采购退货单 {row.purchaseReturnNo} · 共 {row.lines.length}{" "}
            行待确认出库
        </span>
    ) : undefined

    const footerActions = canExecute ? (
        <LoadingButton
            id={`${idPrefix}-submit`}
            type="submit"
            form={`${idPrefix}-form`}
            size="sm"
            loading={mutation.isPending}
            disabled={
                mutation.isPending ||
                Boolean(noteError) ||
                Boolean(supplierConfirmationError)
            }
        >
            确认退货出库
        </LoadingButton>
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
                                  "erp.workspace.purchaseReturnOutboundRailWidth",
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
                        title="采购退货出库"
                        compact
                        subtitle={
                            <DetailWorkspaceMeta
                                items={[
                                    supplierName,
                                    purchaseNo ? (
                                        <span
                                            key="po-no"
                                            className="num select-all"
                                        >
                                            {purchaseNo}
                                        </span>
                                    ) : null,
                                    row?.purchaseReturnNo ? (
                                        <span
                                            key="pr-no"
                                            className="num select-all"
                                        >
                                            退货单 {row.purchaseReturnNo}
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
                            <>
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
                                        if (useRail)
                                            setRailOpen((open) => !open)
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
                                <Button
                                    id={`${idPrefix}-open-purchase`}
                                    size="sm"
                                    variant="outline"
                                    render={
                                        <Link
                                            href={`/procurement/orders/${encodeURIComponent(item.businessObjectId)}`}
                                        />
                                    }
                                >
                                    打开原采购单
                                </Button>
                            </>
                        ) : null}
                    </WorkspaceTaskIdentityHeader>
                }
                aria-label="采购退货出库"
            >
                {listQuery.isError ? (
                    <BusinessFailureState
                        id={`${idPrefix}-retry`}
                        title="采购退货单读取失败"
                        error={listQuery.error}
                        onRetry={() => void listQuery.refetch()}
                    />
                ) : listQuery.isPending ? (
                    <OutboundTaskSkeleton />
                ) : !row ? (
                    <BusinessFailureState
                        id={`${idPrefix}-missing-retry`}
                        title="未找到关联采购退货单"
                        error={
                            new Error(
                                "当前采购退货单可能已完成或状态已变更，请刷新任务。",
                            )
                        }
                        onRetry={() => void listQuery.refetch()}
                    />
                ) : (
                    <div className="space-y-5">
                        <WorkspaceFactGroup
                            title="退货出库概要"
                            actions={
                                <StatusBadge
                                    label={row.statusLabel}
                                    tone={row.statusTone}
                                />
                            }
                        >
                            <WorkspaceFactGrid columns={3}>
                                <WorkspaceFactItem
                                    label="采购退货单号"
                                    value={row.purchaseReturnNo}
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
                                    value={supplierName}
                                />
                                <WorkspaceFactItem
                                    label="退货模式"
                                    value={row.returnModeLabel}
                                />
                                <WorkspaceFactItem
                                    label="创建时间"
                                    value={
                                        row.createdAt
                                            ? formatDateTime(
                                                  row.createdAt,
                                                  "default",
                                              )
                                            : undefined
                                    }
                                    numeric
                                />
                                {row.salesReturnNo ? (
                                    <WorkspaceFactItem
                                        label="关联销售售后单"
                                        value={
                                            canListSalesReturns ? (
                                                <Link
                                                    id={`${idPrefix}-sales-return-link`}
                                                    href={`/sales/returns?tab=sales&q=${encodeURIComponent(row.salesReturnNo)}`}
                                                    className="num text-primary underline-offset-2 hover:underline"
                                                >
                                                    {row.salesReturnNo}
                                                </Link>
                                            ) : (
                                                row.salesReturnNo
                                            )
                                        }
                                        numeric
                                    />
                                ) : null}
                            </WorkspaceFactGrid>
                        </WorkspaceFactGroup>

                        <WorkspaceReturnEvidence
                            attachmentIds={
                                linkedSalesReturn.data?.evidenceAttachmentIds
                            }
                            returnNo={
                                linkedSalesReturn.data?.returnNo ??
                                row.salesReturnNo
                            }
                            idPrefix={idPrefix}
                        />

                        <WorkspaceFactGroup title="待退货出库明细" divider>
                            <DetailInlineTable frame="inline">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>商品明细</TableHead>
                                            <TableHead data-align="end">
                                                退货出库数量
                                            </TableHead>
                                        </TableRow>
                                    </TableHeader>
                                    <TableBody>
                                        {row.lines.map((line, index) => {
                                            const poLine =
                                                purchaseOrder?.currentContent.lines.find(
                                                    (entry) =>
                                                        entry.lineId ===
                                                        line.purchaseOrderRevisionLineId,
                                                )
                                            return (
                                                <TableRow key={line.id}>
                                                    <TableCell className="whitespace-normal">
                                                        <div className="font-medium text-foreground">
                                                            {poLine?.itemName ||
                                                                `采购明细 ${index + 1}`}
                                                        </div>
                                                    </TableCell>
                                                    <TableCell data-align="end">
                                                        <QuantityValue
                                                            value={
                                                                line.returnQuantity
                                                            }
                                                            unit={
                                                                poLine?.unitName ??
                                                                ""
                                                            }
                                                            className="font-medium text-foreground"
                                                        />
                                                    </TableCell>
                                                </TableRow>
                                            )
                                        })}
                                    </TableBody>
                                </Table>
                            </DetailInlineTable>
                        </WorkspaceFactGroup>

                        {canExecute ? (
                            <WorkspaceFactGroup title="出库确认" divider>
                                <form
                                    id={`${idPrefix}-form`}
                                    onSubmit={(event) => {
                                        event.preventDefault()
                                        void form.handleSubmit()
                                    }}
                                >
                                    <DetailFormGrid
                                        layout="stack"
                                        className="space-y-3"
                                    >
                                        <p className="text-xs text-muted-foreground">
                                            确认出库后将实时扣减对应仓库可用库存并登记采购退货出库流水。
                                        </p>
                                        {row.supplierConfirmation ? (
                                            <p className="rounded-md bg-surface-sunken px-3 py-2 text-xs text-muted-foreground wrap-anywhere">
                                                已登记供应商确认凭据：
                                                <span className="text-foreground">
                                                    {row.supplierConfirmation}
                                                </span>
                                            </p>
                                        ) : (
                                            <ReasonTextareaField
                                                id={`${idPrefix}-supplier-confirmation`}
                                                mode="chars"
                                                max={NOTE_MAX_CHARS}
                                                label="供应商确认凭据（如已产生超付则必填）"
                                                rows={2}
                                                disabled={mutation.isPending}
                                                value={
                                                    supplierConfirmationValue
                                                }
                                                error={
                                                    supplierConfirmationError
                                                }
                                                invalid={Boolean(
                                                    supplierConfirmationError,
                                                )}
                                                onChange={(next) =>
                                                    form.setFieldValue(
                                                        "supplierConfirmation",
                                                        next,
                                                    )
                                                }
                                                onCtrlEnterSubmit={() =>
                                                    void form.handleSubmit()
                                                }
                                                placeholder="如：供应商签收单号、对账确认回执等（留空则暂不补录）"
                                            />
                                        )}
                                        <ReasonTextareaField
                                            id={`${idPrefix}-note`}
                                            mode="chars"
                                            max={NOTE_MAX_CHARS}
                                            label="出库备注（选填）"
                                            rows={2}
                                            disabled={mutation.isPending}
                                            value={noteValue}
                                            error={noteError}
                                            invalid={Boolean(noteError)}
                                            onChange={(next) =>
                                                form.setFieldValue("note", next)
                                            }
                                            onCtrlEnterSubmit={() =>
                                                void form.handleSubmit()
                                            }
                                            placeholder="如：退货物流单号、供应商自提经办人等"
                                        />
                                        {errorMessage ? (
                                            <Alert
                                                variant="destructive"
                                                role="alert"
                                            >
                                                <AlertCircleIcon aria-hidden="true" />
                                                <AlertTitle>
                                                    退货出库失败
                                                </AlertTitle>
                                                <AlertDescription>
                                                    {errorMessage}
                                                </AlertDescription>
                                            </Alert>
                                        ) : null}
                                    </DetailFormGrid>
                                </form>
                            </WorkspaceFactGroup>
                        ) : (
                            <Alert variant="success" role="status">
                                <CheckCircle2Icon aria-hidden="true" />
                                <AlertTitle>采购退货出库已处理</AlertTitle>
                                <AlertDescription>
                                    当前采购退货单状态为「{row.statusLabel}
                                    」，无需重复出库。
                                </AlertDescription>
                            </Alert>
                        )}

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
