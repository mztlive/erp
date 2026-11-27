"use client"

import { useEffect, useRef, useState } from "react"
import Link from "next/link"
import { useMutation, useQueryClient } from "@tanstack/react-query"
import { useStore } from "@tanstack/react-form"
import {
    AlertCircleIcon,
    CheckCircle2Icon,
    FileTextIcon,
    PanelRightCloseIcon,
    TriangleAlertIcon,
    XIcon,
} from "lucide-react"
import { z } from "zod"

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
    confirmSalesDirectReturn,
    type ConfirmSalesDirectReturnInput,
} from "@/features/purchase-orders/api/purchase-return-orders"
import { PurchaseOrderPaperDocument } from "@/features/purchase-orders/components/purchase-order-paper-document"
import { usePurchaseOrderCenterQuery } from "@/features/purchase-orders/hooks/queries"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { commandFailureDisposition } from "@/lib/api/command-recovery"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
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

const RECEIPT_MAX_CHARS = 500
const RECEIPT_MAX_BYTES = 1500

const receiptSchema = z
    .string()
    .trim()
    .min(1, "请填写供应商收货凭据或核实说明")
    .refine(
        (value) =>
            Array.from(value).length <= RECEIPT_MAX_CHARS &&
            utf8ByteLength(value) <= RECEIPT_MAX_BYTES,
        `内容不能超过 ${RECEIPT_MAX_CHARS} 字`,
    )

function DirectReturnSkeleton() {
    return (
        <div className="space-y-5 py-2" aria-busy="true">
            <span className="sr-only">正在读取退货资料…</span>
            <div className="grid grid-cols-1 gap-4 @sm/document:grid-cols-3">
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
            </div>
            <Skeleton className="h-28 w-full rounded-md" />
            <Skeleton className="h-24 w-full rounded-md" />
        </div>
    )
}

export function WorkspacePurchaseDirectReturnTask({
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
        (hasPermission(profile.data.permissions, "sales_return_case:detail") ||
            hasPermission(profile.data.permissions, "sales_return_case:list") ||
            item.allowedActions.includes("PROCESS"))
    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(
        canReadSalesReturnCase ? caseId : "",
    )
    const purchase = usePurchaseOrderCenterQuery(
        canReadPurchaseOrder ? item.businessObjectId : "",
    )
    const client = useQueryClient()
    const mutation = useMutation({
        mutationFn: confirmSalesDirectReturn,
        meta: { suppressErrorToast: true },
    })
    const attempt = useRef<ConfirmSalesDirectReturnInput | null>(null)
    const submitting = useRef(false)
    const [error, setError] = useState<string>()
    const [unknown, setUnknown] = useState(false)
    const [confirmed, setConfirmed] = useState(false)
    const [railOpen, setRailOpen] = useState(false)
    const [narrowOpen, setNarrowOpen] = useState(false)
    const [wide, setWide] = useState(false)
    const surfaceRef = useRef<HTMLDivElement>(null)
    const inspector = useWorkspaceInspectorMode()
    const useRail = wide && !inspector

    const idPrefix = `workspace-direct-return-${toAutomationIdSegment(item.workItemId)}`
    const row = salesReturn.data
    const purchaseOrder = canReadPurchaseOrder ? purchase.data : undefined
    const purchaseNo =
        purchaseOrder?.identity.purchaseNo || item.stableNumber || undefined
    const supplier =
        purchaseOrder?.header.supplierSnapshot ||
        item.counterpartyName ||
        undefined
    const ready = Boolean(
        row &&
        row.status === "pending_procurement" &&
        item.allowedActions.includes("PROCESS"),
    )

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

    const form = useAppForm({
        defaultValues: { receipt: "" },
        validators: {
            onChange: z.object({
                receipt: receiptSchema,
            }),
        },
        onSubmit: async ({ value }) => {
            if (submitting.current || confirmed || (!ready && !attempt.current))
                return
            const parsed = receiptSchema.safeParse(value.receipt)
            if (!parsed.success) {
                setError(
                    parsed.error.issues[0]?.message ?? "请填写供应商收货凭据",
                )
                return
            }
            submitting.current = true
            setError(undefined)
            const input = attempt.current ?? {
                taskId: item.workItemId,
                expectedTaskVersion: item.taskVersion,
                receiptReference: parsed.data,
                idempotencyKey: crypto.randomUUID(),
            }
            attempt.current = input
            try {
                await mutation.mutateAsync(input)
                attempt.current = null
                setUnknown(false)
                setConfirmed(true)
                toast.add({
                    type: "success",
                    title: "已登记供应商收货",
                    description: row
                        ? `${row.returnNo} 已转为待财务/改单处理`
                        : undefined,
                })
                await Promise.all(
                    [
                        queryKeyRoots.salesReturnCases,
                        queryKeyRoots.purchaseReturnOrders,
                        queryKeyRoots.purchaseOrders,
                        queryKeyRoots.salesOrders,
                        queryKeyRoots.workItems,
                        queryKeyRoots.workspaceHome,
                        ["document-timeline"] as const,
                        ["inventory"] as const,
                    ].map((queryKey) => client.invalidateQueries({ queryKey })),
                )
                onTaskCompleted?.(item.workItemId)
            } catch (failure) {
                const unresolved =
                    commandFailureDisposition(failure) === "unknown"
                setUnknown(unresolved)
                if (!unresolved) attempt.current = null
                setError(
                    getErrorMessage(
                        failure,
                        unresolved
                            ? "请按原凭据核对提交结果，避免重复确认。"
                            : "请刷新后重新核对这笔退货。",
                    ),
                )
            } finally {
                submitting.current = false
            }
        },
    })

    const receiptValue = useStore(form.store, (state) => state.values.receipt)
    const canSubmit =
        (ready || unknown) &&
        !confirmed &&
        !mutation.isPending &&
        (unknown || Boolean(receiptValue.trim()))

    useEffect(() => {
        if (!canSubmit) return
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
    }, [canSubmit, form])

    const closeReference = () => {
        setRailOpen(false)
        setNarrowOpen(false)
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
                        onClick={closeReference}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-3">
                    {purchase.isPending ? (
                        <div className="flex min-h-48 items-center justify-center py-10">
                            <p className="flex items-center gap-2 text-xs text-muted-foreground">
                                <Spinner aria-hidden="true" />
                                正在读取采购单…
                            </p>
                        </div>
                    ) : purchase.isError ? (
                        <BusinessFailureState
                            id={`${idPrefix}-reference-retry`}
                            title="采购单读取失败"
                            error={purchase.error}
                            onRetry={() => void purchase.refetch()}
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

    const hasError =
        !caseId ||
        salesReturn.isError ||
        (canReadPurchaseOrder && purchase.isError)
    const isLoading =
        salesReturn.isPending || (canReadPurchaseOrder && purchase.isPending)

    const footerSummary = row ? (
        <span className="num text-xs text-muted-foreground">
            售后单 {row.returnNo} · 共 {row.lines.length} 行待核实收货
        </span>
    ) : undefined

    const footerActions =
        (ready || unknown) && !confirmed ? (
            <LoadingButton
                id={`${idPrefix}-submit`}
                type="submit"
                form={`${idPrefix}-form`}
                size="sm"
                loading={mutation.isPending}
                disabled={!canSubmit}
            >
                {unknown ? "核对提交结果" : "确认供应商已收货"}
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
                              storageKey: "erp.workspace.directReturnRailWidth",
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
                        title="客户直退确认"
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
                                            key="return-no"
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
                        <Button
                            id={`${idPrefix}-purchase`}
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
                    </WorkspaceTaskIdentityHeader>
                }
                aria-label="客户直退确认"
            >
                {hasError ? (
                    <BusinessFailureState
                        id={`${idPrefix}-retry`}
                        title="退货资料读取失败"
                        error={
                            salesReturn.error ??
                            purchase.error ??
                            new Error("缺少关联售后单标识，请刷新任务。")
                        }
                        onRetry={() => {
                            if (caseId) void salesReturn.refetch()
                            if (canReadPurchaseOrder) void purchase.refetch()
                        }}
                    />
                ) : isLoading || !row ? (
                    <DirectReturnSkeleton />
                ) : (
                    <div className="space-y-5">
                        <WorkspaceFactGroup
                            title="直退业务信息"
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
                                    label="客户异常说明"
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

                        <WorkspaceFactGroup title="待确认退回商品" divider>
                            <DetailInlineTable frame="inline">
                                <Table>
                                    <TableHeader>
                                        <TableRow>
                                            <TableHead>商品明细</TableHead>
                                            <TableHead data-align="end">
                                                退回数量
                                            </TableHead>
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
                                            const spec = line.specification
                                            const unit =
                                                sourceLine?.unitName ??
                                                line.unit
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
                                                            unit={unit ?? ""}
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

                        {(ready || unknown) && !confirmed ? (
                            <WorkspaceFactGroup title="供应商收货核实" divider>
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
                                            请核实供应商已完整签收上列退回商品后再提交；提交后将推进售后单进入改单与款票处理。
                                        </p>
                                        <form.Field name="receipt">
                                            {(field) => (
                                                <ReasonTextareaField
                                                    id={`${idPrefix}-receipt`}
                                                    mode="chars"
                                                    max={RECEIPT_MAX_CHARS}
                                                    label="供应商收货凭据或核实说明"
                                                    required
                                                    rows={3}
                                                    disabled={
                                                        mutation.isPending ||
                                                        unknown
                                                    }
                                                    value={field.state.value}
                                                    error={
                                                        field.state.meta
                                                            .isTouched
                                                            ? (field.state.meta
                                                                  .errors[0] as
                                                                  | string
                                                                  | undefined)
                                                            : undefined
                                                    }
                                                    onBlur={field.handleBlur}
                                                    onChange={(next) =>
                                                        field.handleChange(next)
                                                    }
                                                    onCtrlEnterSubmit={() =>
                                                        void form.handleSubmit()
                                                    }
                                                    placeholder="填写签收单号，或供应商签收日期及确认人"
                                                />
                                            )}
                                        </form.Field>
                                        {error ? (
                                            <Alert
                                                variant={
                                                    unknown
                                                        ? "warning"
                                                        : "destructive"
                                                }
                                                role="alert"
                                            >
                                                {unknown ? (
                                                    <TriangleAlertIcon aria-hidden="true" />
                                                ) : (
                                                    <AlertCircleIcon aria-hidden="true" />
                                                )}
                                                <AlertTitle>
                                                    {unknown
                                                        ? "提交结果待确认"
                                                        : "退货登记失败"}
                                                </AlertTitle>
                                                <AlertDescription>
                                                    {error}
                                                </AlertDescription>
                                            </Alert>
                                        ) : null}
                                    </DetailFormGrid>
                                </form>
                            </WorkspaceFactGroup>
                        ) : confirmed ? (
                            <Alert variant="success" role="status">
                                <CheckCircle2Icon aria-hidden="true" />
                                <AlertTitle>已登记供应商收货</AlertTitle>
                                <AlertDescription>
                                    本直退确认任务已完成，关联售后单已转入待改单及款票处理。
                                </AlertDescription>
                            </Alert>
                        ) : null}

                        <WorkspaceTaskFooter
                            summary={footerSummary}
                            fallback={
                                footerActions ? (
                                    <div className="flex w-full flex-wrap items-center justify-between gap-3 border-t border-border/60 pt-3">
                                        {footerSummary}
                                        <div className="ml-auto flex items-center gap-2">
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
