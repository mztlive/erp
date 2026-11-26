"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import { useStore } from "@tanstack/react-form"
import { FileTextIcon, PanelRightCloseIcon, XIcon } from "lucide-react"

import {
    BusinessFailureState,
    DetailFormGrid,
    DetailInlineTable,
    DetailWorkspaceMeta,
    OptionCombobox,
    PaperDocumentViewport,
    ReasonTextareaField,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    WorkspaceProcessingPane,
    WorkspaceTaskFooter,
    useWorkspaceInspectorMode,
    useWorkspaceTaskPage,
} from "@/components/business"
import { useAppForm } from "@/components/form"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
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
import { WarehouseSearchCombobox } from "@/features/entity-selectors/components/warehouse-search-combobox"
import { uploadEvidenceFileAsset } from "@/features/file-assets/api"
import type {
    SalesReturnCaseRow,
    SalesReturnLineRow,
    SalesReturnQualityResult,
} from "@/features/sales-orders/api/sales-return-cases"
import { SalesOrderPaperDocument } from "@/features/sales-orders/components/sales-order-paper-dialog"
import { SalesOrderPaperPreviewDialog } from "@/features/sales-orders/components/sales-order-paper-preview-dialog"
import { useSalesOrderDetailQuery } from "@/features/sales-orders/hooks/queries"
import {
    useReshipSalesReturnCaseMutation,
    useSalesReturnCaseQuery,
    useWarehouseInspectSalesReturnCaseMutation,
} from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatQty,
    isPositiveQty,
    qtyWithUnit,
} from "@/features/sales-orders/lib/acceptance-model"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { compareDecimal, parseDecimal } from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { subscribeWorkspaceHotkeyAction } from "@/lib/workspace-hotkeys"
import type { WorkspaceWorkItem } from "../types"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

const NOTE_MAX_CHARS = 170
const MAX_EVIDENCE_BYTES = 5 * 1024 * 1024

type SalesReturnTaskMode = "warehouse_inspection" | "reship"

type InspectDraft = {
    receivedQuantity: string
    qualityResult: SalesReturnQualityResult
    restockableQuantity: string
}

function lineDisplay(line: SalesReturnLineRow, index: number) {
    return {
        name: line.productName || `商品明细 ${index + 1}`,
        spec:
            line.specification && line.specification !== "无规格"
                ? line.specification
                : undefined,
        unit: line.unit,
    }
}

function TaskSkeleton() {
    return (
        <div className="space-y-5 py-2" aria-busy="true">
            <span className="sr-only">正在读取售后处理单…</span>
            <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
            </div>
            <Skeleton className="h-32 w-full rounded-md" />
            <Skeleton className="h-24 w-full rounded-md" />
        </div>
    )
}

export function WorkspaceSalesReturnTask({
    item,
    mode,
    onTaskCompleted,
}: {
    item: WorkspaceWorkItem
    mode: SalesReturnTaskMode
    onTaskCompleted?: (id: string) => void
}) {
    const profile = useAccountProfileQuery()
    const permissions = profile.data?.permissions
    const canReadSalesOrder =
        profile.isSuccess && hasPermission(permissions, "sales_order:detail")
    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(caseId)
    const orderQuery = useSalesOrderDetailQuery(
        canReadSalesOrder ? item.businessObjectId : "",
    )
    const order = canReadSalesOrder ? orderQuery.data : undefined

    const [railOpen, setRailOpen] = useState(false)
    const [narrowOpen, setNarrowOpen] = useState(false)
    const [wide, setWide] = useState(false)
    const surfaceRef = useRef<HTMLDivElement>(null)
    const inspector = useWorkspaceInspectorMode()
    const fullPage = useWorkspaceTaskPage()
    const useRail = wide && !inspector

    const idPrefix = `workspace-sales-return-${mode}-${toAutomationIdSegment(item.workItemId)}`
    const title =
        mode === "warehouse_inspection" ? "退货入仓验收" : "履约异常补发"
    const row = salesReturn.data
    const salesOrderNo = row?.salesOrderNo || order?.documentNumber || undefined
    const customerName =
        row?.customerName || order?.customerName || item.counterpartyName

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
        if (inspector || !canReadSalesOrder) return
        return subscribeWorkspaceHotkeyAction((action) => {
            if (action !== "toggle-rail") return
            if (useRail) setRailOpen((open) => !open)
            else setNarrowOpen((open) => !open)
        })
    }, [canReadSalesOrder, inspector, useRail])

    const referenceActive = useRail ? railOpen : narrowOpen
    const referenceRail =
        referenceActive && canReadSalesOrder ? (
            <div className="flex h-full min-h-0 min-w-0 flex-col bg-card">
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border/60 py-2.5 pr-1">
                    <div className="min-w-0">
                        <h2 className="truncate text-body-compact font-semibold text-foreground">
                            原销售单对照
                        </h2>
                        {salesOrderNo ? (
                            <p className="num truncate text-xs text-muted-foreground select-all">
                                {salesOrderNo}
                            </p>
                        ) : null}
                    </div>
                    <Button
                        id={`${idPrefix}-reference-close`}
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        aria-label="收起原销售单对照栏"
                        onClick={() => {
                            setRailOpen(false)
                            setNarrowOpen(false)
                        }}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-3">
                    {orderQuery.isPending ? (
                        <div className="flex min-h-48 items-center justify-center py-10">
                            <p className="flex items-center gap-2 text-xs text-muted-foreground">
                                <Spinner aria-hidden="true" />
                                正在读取销售单…
                            </p>
                        </div>
                    ) : orderQuery.isError ? (
                        <BusinessFailureState
                            id={`${idPrefix}-reference-retry`}
                            title="销售单读取失败"
                            error={orderQuery.error}
                            onRetry={() => void orderQuery.refetch()}
                        />
                    ) : order ? (
                        <PaperDocumentViewport
                            id={`${idPrefix}-reference-paper`}
                            fitMode="width"
                            fitKey={item.businessObjectId}
                            role="region"
                            aria-label="销售单纸面"
                            tabIndex={0}
                            className="bg-transparent p-0"
                        >
                            <SalesOrderPaperDocument order={order} />
                        </PaperDocumentViewport>
                    ) : null}
                </div>
            </div>
        ) : null

    return (
        <div ref={surfaceRef} className="flex min-h-0 min-w-0 flex-1 flex-col">
            <WorkspaceProcessingPane
                archetype="action"
                className="@container/document"
                idPrefix={idPrefix}
                contextRail={
                    useRail && canReadSalesOrder
                        ? {
                              collapsible: true,
                              resizable: true,
                              allowOnFullWidth: true,
                              defaultWidthPercent: 38,
                              minWidthPercent: 26,
                              maxWidthPercent: 52,
                              storageKey: "erp.workspace.salesReturnRailWidth",
                              collapsed: !railOpen,
                              onCollapsedChange: (collapsed) =>
                                  setRailOpen(!collapsed),
                              label: "对照原销售单",
                              content: referenceRail,
                          }
                        : undefined
                }
                header={
                    <WorkspaceTaskIdentityHeader
                        item={item}
                        title={title}
                        compact={!fullPage}
                        subtitle={
                            <DetailWorkspaceMeta
                                items={[
                                    customerName,
                                    salesOrderNo ? (
                                        <span
                                            key="so-no"
                                            className="num select-all"
                                        >
                                            {salesOrderNo}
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
                        {canReadSalesOrder ? (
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
                                        ? "收起销售单"
                                        : "对照销售单"}
                                </Button>
                                <Button
                                    id={`${idPrefix}-open-order`}
                                    size="sm"
                                    variant="outline"
                                    render={
                                        <Link
                                            href={`/sales/orders/${encodeURIComponent(item.businessObjectId)}?section=returns`}
                                        />
                                    }
                                >
                                    打开原销售单
                                </Button>
                            </>
                        ) : null}
                    </WorkspaceTaskIdentityHeader>
                }
                aria-label={title}
            >
                {!caseId || salesReturn.isError ? (
                    <BusinessFailureState
                        id={`${idPrefix}-retry`}
                        title="售后处理单读取失败"
                        error={
                            salesReturn.error ??
                            new Error("缺少关联售后单标识，请刷新任务。")
                        }
                        onRetry={() => {
                            if (caseId) void salesReturn.refetch()
                        }}
                    />
                ) : salesReturn.isPending || !row ? (
                    <TaskSkeleton />
                ) : (
                    <div className="space-y-5">
                        <WorkspaceFactGroup
                            title="售后单概要"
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
                                    label="原销售单"
                                    value={salesOrderNo}
                                    numeric
                                    selectable
                                />
                                <WorkspaceFactItem
                                    label="客户"
                                    value={customerName}
                                />
                                <WorkspaceFactItem
                                    label="异常类型"
                                    value={row.caseTypeLabel}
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
                            </WorkspaceFactGrid>
                        </WorkspaceFactGroup>

                        {mode === "warehouse_inspection" ? (
                            <WarehouseInspectionExecutionForm
                                key={`${row.id}-${row.version}`}
                                row={row}
                                item={item}
                                idPrefix={idPrefix}
                                onTaskCompleted={onTaskCompleted}
                            />
                        ) : (
                            <ReshipExecutionForm
                                key={`${row.id}-${row.version}`}
                                row={row}
                                item={item}
                                idPrefix={idPrefix}
                                onTaskCompleted={onTaskCompleted}
                            />
                        )}
                    </div>
                )}
            </WorkspaceProcessingPane>

            {canReadSalesOrder && !useRail ? (
                <SalesOrderPaperPreviewDialog
                    salesOrderId={item.businessObjectId}
                    title={salesOrderNo}
                    open={narrowOpen}
                    onOpenChange={setNarrowOpen}
                />
            ) : null}
        </div>
    )
}

function WarehouseInspectionExecutionForm({
    row,
    item,
    idPrefix,
    onTaskCompleted,
}: {
    row: SalesReturnCaseRow
    item: WorkspaceWorkItem
    idPrefix: string
    onTaskCompleted?: (id: string) => void
}) {
    const mutation = useWarehouseInspectSalesReturnCaseMutation()
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [warehouseTouched, setWarehouseTouched] = useState(false)
    const [completed, setCompleted] = useState(false)

    const uninspectedLines = useMemo(
        () => row.lines.filter((line) => line.receivedQuantity == null),
        [row.lines],
    )

    const defaults = useMemo(() => {
        const drafts: Record<string, InspectDraft> = {}
        for (const line of uninspectedLines) {
            drafts[line.id] = {
                receivedQuantity: formatQty(line.requestedQuantity),
                qualityResult: "qualified",
                restockableQuantity: formatQty(line.requestedQuantity),
            }
        }
        return { warehouseId: "", drafts, note: "" }
    }, [uninspectedLines])

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (mutation.isPending || completed) return
            setErrorMessage(null)
            setWarehouseTouched(true)
            if (!value.warehouseId) {
                setErrorMessage("请选择退货入仓的目标仓库。")
                return
            }
            const payloadLines: Array<{
                salesReturnLineId: string
                receivedQuantity: string
                qualityResult: SalesReturnQualityResult
                restockableQuantity: string
            }> = []
            for (const line of uninspectedLines) {
                const draft = value.drafts[line.id]
                if (!draft) continue
                try {
                    parseDecimal(draft.receivedQuantity.trim(), { maxScale: 6 })
                    parseDecimal(draft.restockableQuantity.trim(), {
                        maxScale: 6,
                    })
                } catch {
                    setErrorMessage(
                        "实退与可入库数量须为合法数字（最多 6 位小数）。",
                    )
                    return
                }
                if (
                    compareDecimal(draft.receivedQuantity.trim(), "0", 6) < 0 ||
                    compareDecimal(
                        draft.receivedQuantity.trim(),
                        line.requestedQuantity,
                        6,
                    ) > 0
                ) {
                    setErrorMessage("实退数量不能为负且不能超过申请退回数量。")
                    return
                }
                if (
                    compareDecimal(draft.restockableQuantity.trim(), "0", 6) <
                        0 ||
                    compareDecimal(
                        draft.restockableQuantity.trim(),
                        draft.receivedQuantity.trim(),
                        6,
                    ) > 0
                ) {
                    setErrorMessage(
                        "可重新入库数量不能为负且不能超过实退数量。",
                    )
                    return
                }
                if (
                    draft.qualityResult === "unqualified" &&
                    compareDecimal(draft.restockableQuantity.trim(), "0", 6) > 0
                ) {
                    setErrorMessage("质检不合格的商品可重新入库数量必须为 0。")
                    return
                }
                payloadLines.push({
                    salesReturnLineId: line.id,
                    receivedQuantity: draft.receivedQuantity.trim(),
                    qualityResult: draft.qualityResult,
                    restockableQuantity: draft.restockableQuantity.trim(),
                })
            }
            try {
                const updated = await mutation.mutateAsync({
                    caseId: row.id,
                    expectedVersion: row.version,
                    warehouseId: value.warehouseId,
                    note: value.note || undefined,
                    lines: payloadLines,
                })
                setCompleted(true)
                toast.add({
                    type: "success",
                    title: "仓储退货验收已完成",
                    description: `${updated.returnNo} 合格数量已计入仓库可用库存。`,
                })
                if (
                    updated.lines.every((line) => line.receivedQuantity != null)
                ) {
                    onTaskCompleted?.(item.workItemId)
                }
            } catch (error) {
                setErrorMessage(
                    getErrorMessage(
                        error,
                        "提交仓储退货验收失败，请稍后重试。",
                    ),
                )
            }
        },
    })

    const values = useStore(form.store, (state) => state.values)
    const canExecute =
        item.allowedActions.includes("PROCESS") &&
        uninspectedLines.length > 0 &&
        !completed

    useEffect(() => {
        if (!canExecute || mutation.isPending) return
        const onKeyDown = (event: KeyboardEvent) => {
            if (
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

    if (completed || uninspectedLines.length === 0) {
        return (
            <Alert variant="success" role="status">
                <AlertTitle>全部明细已完成仓储退货验收</AlertTitle>
                <AlertDescription>
                    合格可重新入库数量已同步写入库存流水。
                </AlertDescription>
            </Alert>
        )
    }

    const footerSummary = (
        <span className="num text-xs text-muted-foreground">
            待验收 {uninspectedLines.length} 行 · 合格入库自动增加可用库存
        </span>
    )

    const footerActions = canExecute ? (
        <LoadingButton
            id={`${idPrefix}-submit`}
            type="submit"
            form={`${idPrefix}-form`}
            size="sm"
            loading={mutation.isPending}
            disabled={mutation.isPending}
        >
            确认退货验收并入库
        </LoadingButton>
    ) : null

    return (
        <WorkspaceFactGroup title="退货入仓与质检" divider>
            <form
                id={`${idPrefix}-form`}
                onSubmit={(event) => {
                    event.preventDefault()
                    void form.handleSubmit()
                }}
            >
                <DetailFormGrid layout="stack" className="space-y-4">
                    <Field
                        data-invalid={
                            warehouseTouched && !values.warehouseId
                                ? "true"
                                : undefined
                        }
                    >
                        <FieldLabel htmlFor={`${idPrefix}-warehouse`}>
                            退入公司仓库
                            <RequiredMark />
                        </FieldLabel>
                        <WarehouseSearchCombobox
                            id={`${idPrefix}-warehouse`}
                            value={values.warehouseId}
                            onValueChange={(next) => {
                                setWarehouseTouched(true)
                                form.setFieldValue("warehouseId", next ?? "")
                            }}
                            disabled={mutation.isPending || !canExecute}
                            placeholder="搜索并选择退货入库仓库"
                        />
                        {warehouseTouched && !values.warehouseId ? (
                            <FieldError>请选择退货入仓的目标仓库。</FieldError>
                        ) : null}
                    </Field>

                    <DetailInlineTable frame="inline" inputStyle="bordered">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>商品明细</TableHead>
                                    <TableHead data-align="end">
                                        申请退回
                                    </TableHead>
                                    <TableHead
                                        data-align="end"
                                        className="w-28"
                                    >
                                        实退数量
                                    </TableHead>
                                    <TableHead className="w-40">
                                        质检结论
                                    </TableHead>
                                    <TableHead
                                        data-align="end"
                                        className="w-28"
                                    >
                                        可重新入库
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {uninspectedLines.map((line, index) => {
                                    const seg = toAutomationIdSegment(line.id)
                                    const meta = lineDisplay(line, index)
                                    const draft = values.drafts[line.id] ?? {
                                        receivedQuantity: formatQty(
                                            line.requestedQuantity,
                                        ),
                                        qualityResult: "qualified" as const,
                                        restockableQuantity: formatQty(
                                            line.requestedQuantity,
                                        ),
                                    }
                                    return (
                                        <TableRow key={line.id}>
                                            <TableCell className="whitespace-normal">
                                                <div className="font-medium text-foreground">
                                                    {meta.name}
                                                </div>
                                                {meta.spec ? (
                                                    <div className="num mt-0.5 text-xs text-muted-foreground">
                                                        {meta.spec}
                                                    </div>
                                                ) : null}
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num text-muted-foreground"
                                            >
                                                {qtyWithUnit(
                                                    line.requestedQuantity,
                                                    meta.unit,
                                                )}
                                            </TableCell>
                                            <TableCell data-align="end">
                                                <Input
                                                    id={`${idPrefix}-received-${seg}`}
                                                    aria-label={`${meta.name} 实退数量`}
                                                    size="sm"
                                                    className="num w-24 text-right"
                                                    inputMode="decimal"
                                                    disabled={
                                                        mutation.isPending ||
                                                        !canExecute
                                                    }
                                                    value={
                                                        draft.receivedQuantity
                                                    }
                                                    onChange={(event) => {
                                                        const received =
                                                            event.target.value
                                                        form.setFieldValue(
                                                            "drafts",
                                                            (prev) => ({
                                                                ...prev,
                                                                [line.id]: {
                                                                    ...draft,
                                                                    receivedQuantity:
                                                                        received,
                                                                    restockableQuantity:
                                                                        draft.qualityResult ===
                                                                        "qualified"
                                                                            ? received
                                                                            : "0",
                                                                },
                                                            }),
                                                        )
                                                    }}
                                                />
                                            </TableCell>
                                            <TableCell>
                                                <OptionCombobox
                                                    id={`${idPrefix}-quality-${seg}`}
                                                    aria-label={`${meta.name} 质检结论`}
                                                    size="sm"
                                                    allowClear={false}
                                                    disabled={
                                                        mutation.isPending ||
                                                        !canExecute
                                                    }
                                                    value={draft.qualityResult}
                                                    options={[
                                                        {
                                                            value: "qualified",
                                                            label: "合格（可入库）",
                                                        },
                                                        {
                                                            value: "unqualified",
                                                            label: "不合格（不可入库）",
                                                        },
                                                    ]}
                                                    onValueChange={(value) => {
                                                        const nextQuality =
                                                            (value as SalesReturnQualityResult) ??
                                                            "qualified"
                                                        form.setFieldValue(
                                                            "drafts",
                                                            (prev) => ({
                                                                ...prev,
                                                                [line.id]: {
                                                                    ...draft,
                                                                    qualityResult:
                                                                        nextQuality,
                                                                    restockableQuantity:
                                                                        nextQuality ===
                                                                        "unqualified"
                                                                            ? "0"
                                                                            : draft.receivedQuantity,
                                                                },
                                                            }),
                                                        )
                                                    }}
                                                />
                                            </TableCell>
                                            <TableCell data-align="end">
                                                <Input
                                                    id={`${idPrefix}-restock-${seg}`}
                                                    aria-label={`${meta.name} 可重新入库数量`}
                                                    size="sm"
                                                    className="num w-24 text-right"
                                                    inputMode="decimal"
                                                    disabled={
                                                        mutation.isPending ||
                                                        !canExecute ||
                                                        draft.qualityResult ===
                                                            "unqualified"
                                                    }
                                                    value={
                                                        draft.restockableQuantity
                                                    }
                                                    onChange={(event) =>
                                                        form.setFieldValue(
                                                            "drafts",
                                                            (prev) => ({
                                                                ...prev,
                                                                [line.id]: {
                                                                    ...draft,
                                                                    restockableQuantity:
                                                                        event
                                                                            .target
                                                                            .value,
                                                                },
                                                            }),
                                                        )
                                                    }
                                                />
                                            </TableCell>
                                        </TableRow>
                                    )
                                })}
                            </TableBody>
                        </Table>
                    </DetailInlineTable>

                    <ReasonTextareaField
                        id={`${idPrefix}-note`}
                        mode="chars"
                        max={NOTE_MAX_CHARS}
                        label="仓储验收备注（选填）"
                        rows={2}
                        disabled={mutation.isPending || !canExecute}
                        value={values.note}
                        onChange={(next) => form.setFieldValue("note", next)}
                        onCtrlEnterSubmit={() => void form.handleSubmit()}
                        placeholder="记录外包装或质检情况"
                    />

                    {errorMessage ? (
                        <Alert variant="destructive" role="alert">
                            <AlertTitle>提交失败</AlertTitle>
                            <AlertDescription>{errorMessage}</AlertDescription>
                        </Alert>
                    ) : null}
                </DetailFormGrid>
            </form>

            <WorkspaceTaskFooter
                summary={footerSummary}
                fallback={
                    footerActions ? (
                        <div className="flex w-full flex-wrap items-center justify-between gap-3 border-t border-border/60 pt-3">
                            {footerSummary}
                            <div className="ml-auto">{footerActions}</div>
                        </div>
                    ) : null
                }
            >
                {footerActions}
            </WorkspaceTaskFooter>
        </WorkspaceFactGroup>
    )
}

function ReshipExecutionForm({
    row,
    item,
    idPrefix,
    onTaskCompleted,
}: {
    row: SalesReturnCaseRow
    item: WorkspaceWorkItem
    idPrefix: string
    onTaskCompleted?: (id: string) => void
}) {
    const mutation = useReshipSalesReturnCaseMutation()
    const [uploading, setUploading] = useState(false)
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [completed, setCompleted] = useState(false)

    const pendingLines = useMemo(
        () =>
            row.lines.filter((line) =>
                isPositiveQty(line.remainingReshipQuantity),
            ),
        [row.lines],
    )
    const hasDigitalOrService = pendingLines.some(
        (line) =>
            line.sourceFulfillmentFactType === "ELECTRONIC_DELIVERY" ||
            line.sourceFulfillmentFactType === "SERVICE_FULFILLMENT",
    )

    const defaults = useMemo(() => {
        const quantities: Record<string, string> = {}
        for (const line of pendingLines) {
            quantities[line.id] = formatQty(line.remainingReshipQuantity)
        }
        return {
            quantities,
            warehouseId: "",
            carrier: "",
            trackingNo: "",
            note: "",
            evidenceFile: null as File | null,
        }
    }, [pendingLines])

    const busy = uploading || mutation.isPending

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (busy || completed) return
            setErrorMessage(null)
            const payloadLines: Array<{
                salesReturnLineId: string
                quantity: string
            }> = []
            for (const line of pendingLines) {
                const raw = (value.quantities[line.id] ?? "").trim()
                if (!raw) continue
                try {
                    parseDecimal(raw, { maxScale: 6 })
                } catch {
                    setErrorMessage("请填写合法的补发数量（最多 6 位小数）。")
                    return
                }
                if (
                    compareDecimal(raw, "0", 6) <= 0 ||
                    compareDecimal(raw, line.remainingReshipQuantity, 6) > 0
                ) {
                    setErrorMessage("本次补发数量须大于 0 且不能超过剩余待补。")
                    return
                }
                payloadLines.push({ salesReturnLineId: line.id, quantity: raw })
            }
            if (payloadLines.length === 0) {
                setErrorMessage("请至少填写一条补发明细数量。")
                return
            }
            try {
                let evidenceAttachmentId: string | undefined
                if (value.evidenceFile) {
                    setUploading(true)
                    const uploaded = await uploadEvidenceFileAsset(
                        value.evidenceFile,
                    )
                    evidenceAttachmentId = uploaded.id
                }
                const updated = await mutation.mutateAsync({
                    caseId: row.id,
                    expectedVersion: row.version,
                    warehouseId: value.warehouseId || undefined,
                    carrier: value.carrier || undefined,
                    trackingNo: value.trackingNo || undefined,
                    note: value.note || undefined,
                    evidenceAttachmentId,
                    lines: payloadLines,
                    idempotencyKey: `reship-${row.id}-${crypto.randomUUID()}`,
                })
                const remaining = updated.lines.some((line) =>
                    isPositiveQty(line.remainingReshipQuantity),
                )
                toast.add({
                    type: "success",
                    title: "补发 / 重做已执行",
                    description: `${updated.returnNo} 已登记补发并唤醒客户验收。`,
                })
                if (!remaining) {
                    setCompleted(true)
                    onTaskCompleted?.(item.workItemId)
                }
            } catch (error) {
                setErrorMessage(
                    getErrorMessage(
                        error,
                        "执行补发/重做失败，请检查库存或稍后重试。",
                    ),
                )
            } finally {
                setUploading(false)
            }
        },
    })

    const values = useStore(form.store, (state) => state.values)
    const canExecute =
        item.allowedActions.includes("PROCESS") &&
        pendingLines.length > 0 &&
        !completed

    useEffect(() => {
        if (!canExecute || busy) return
        const onKeyDown = (event: KeyboardEvent) => {
            if (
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
    }, [busy, canExecute, form])

    if (completed || pendingLines.length === 0) {
        return (
            <Alert variant="success" role="status">
                <AlertTitle>全部明细已完成补发 / 重做</AlertTitle>
                <AlertDescription>
                    已唤醒销售的客户验收任务，等待客户对补发批次正向签收。
                </AlertDescription>
            </Alert>
        )
    }

    const footerSummary = (
        <span className="num text-xs text-muted-foreground">
            待补发 {pendingLines.length} 行 · 完成后自动唤醒客户验收
        </span>
    )

    const footerActions = canExecute ? (
        <LoadingButton
            id={`${idPrefix}-submit`}
            type="submit"
            form={`${idPrefix}-form`}
            size="sm"
            loading={busy}
            disabled={busy}
        >
            确认补发 / 重做
        </LoadingButton>
    ) : null

    return (
        <WorkspaceFactGroup title="执行补发 / 重做" divider>
            <form
                id={`${idPrefix}-form`}
                onSubmit={(event) => {
                    event.preventDefault()
                    void form.handleSubmit()
                }}
            >
                <DetailFormGrid layout="stack" className="space-y-4">
                    <DetailInlineTable frame="inline" inputStyle="bordered">
                        <Table>
                            <TableHeader>
                                <TableRow>
                                    <TableHead>商品明细</TableHead>
                                    <TableHead data-align="end">
                                        申请 / 已补
                                    </TableHead>
                                    <TableHead data-align="end">
                                        剩余待补
                                    </TableHead>
                                    <TableHead
                                        data-align="end"
                                        className="w-32"
                                    >
                                        本次补发
                                    </TableHead>
                                </TableRow>
                            </TableHeader>
                            <TableBody>
                                {pendingLines.map((line, index) => {
                                    const seg = toAutomationIdSegment(line.id)
                                    const meta = lineDisplay(line, index)
                                    return (
                                        <TableRow key={line.id}>
                                            <TableCell className="whitespace-normal">
                                                <div className="font-medium text-foreground">
                                                    {meta.name}
                                                </div>
                                                {meta.spec ? (
                                                    <div className="num mt-0.5 text-xs text-muted-foreground">
                                                        {meta.spec}
                                                    </div>
                                                ) : null}
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num text-muted-foreground"
                                            >
                                                {qtyWithUnit(
                                                    line.requestedQuantity,
                                                    meta.unit,
                                                )}{" "}
                                                /{" "}
                                                {formatQty(
                                                    line.reshippedQuantity,
                                                )}
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="num font-medium text-warning-soft-foreground"
                                            >
                                                {qtyWithUnit(
                                                    line.remainingReshipQuantity,
                                                    meta.unit,
                                                )}
                                            </TableCell>
                                            <TableCell data-align="end">
                                                <Input
                                                    id={`${idPrefix}-qty-${seg}`}
                                                    aria-label={`${meta.name} 本次补发数量`}
                                                    size="sm"
                                                    className="num w-24 text-right"
                                                    inputMode="decimal"
                                                    disabled={
                                                        busy || !canExecute
                                                    }
                                                    value={
                                                        values.quantities[
                                                            line.id
                                                        ] ?? ""
                                                    }
                                                    onChange={(event) =>
                                                        form.setFieldValue(
                                                            "quantities",
                                                            (prev) => ({
                                                                ...prev,
                                                                [line.id]:
                                                                    event.target
                                                                        .value,
                                                            }),
                                                        )
                                                    }
                                                />
                                            </TableCell>
                                        </TableRow>
                                    )
                                })}
                            </TableBody>
                        </Table>
                    </DetailInlineTable>

                    <Field>
                        <FieldLabel htmlFor={`${idPrefix}-warehouse`}>
                            仓发出库仓库（仓发补发选填，默认沿用原仓）
                        </FieldLabel>
                        <WarehouseSearchCombobox
                            id={`${idPrefix}-warehouse`}
                            value={values.warehouseId}
                            onValueChange={(next) =>
                                form.setFieldValue("warehouseId", next ?? "")
                            }
                            disabled={busy || !canExecute}
                            placeholder="供应商直发/电子/服务可留空"
                        />
                        <FieldDescription>
                            仓发补发将实时扣减所选仓库可用库存；库存不足时直接阻断。
                        </FieldDescription>
                    </Field>

                    <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                        <Field>
                            <FieldLabel htmlFor={`${idPrefix}-carrier`}>
                                物流公司（物理补发选填）
                            </FieldLabel>
                            <Input
                                id={`${idPrefix}-carrier`}
                                value={values.carrier}
                                disabled={busy || !canExecute}
                                placeholder="如：顺丰、中通"
                                onChange={(event) =>
                                    form.setFieldValue(
                                        "carrier",
                                        event.target.value,
                                    )
                                }
                            />
                        </Field>
                        <Field>
                            <FieldLabel htmlFor={`${idPrefix}-tracking-no`}>
                                物流单号（物理补发选填）
                            </FieldLabel>
                            <Input
                                id={`${idPrefix}-tracking-no`}
                                className="num"
                                value={values.trackingNo}
                                disabled={busy || !canExecute}
                                placeholder="输入新包裹运单号"
                                onChange={(event) =>
                                    form.setFieldValue(
                                        "trackingNo",
                                        event.target.value,
                                    )
                                }
                            />
                        </Field>
                    </div>

                    <Field>
                        <FieldLabel htmlFor={`${idPrefix}-evidence-input`}>
                            重做 / 补发凭证
                            {hasDigitalOrService
                                ? "（电子/服务重做建议上传）"
                                : "（选填）"}
                        </FieldLabel>
                        <FileUpload
                            idPrefix={`${idPrefix}-evidence`}
                            accept="application/pdf,image/jpeg,image/png,image/webp,.pdf,.jpg,.jpeg,.png,.webp"
                            density="compact"
                            disabled={busy || !canExecute}
                            label="上传重做交付截图、服务确认单或物流底单"
                            description="支持图片或 PDF（单份 ≤ 5 MB）"
                            selectedFiles={
                                values.evidenceFile ? [values.evidenceFile] : []
                            }
                            maxFileSize={MAX_EVIDENCE_BYTES}
                            onFilesSelected={(files) =>
                                form.setFieldValue(
                                    "evidenceFile",
                                    files[0] ?? null,
                                )
                            }
                            onFileRemove={() =>
                                form.setFieldValue("evidenceFile", null)
                            }
                        />
                    </Field>

                    <ReasonTextareaField
                        id={`${idPrefix}-note`}
                        mode="chars"
                        max={NOTE_MAX_CHARS}
                        label="补发 / 重做说明（选填）"
                        rows={2}
                        disabled={busy || !canExecute}
                        value={values.note}
                        onChange={(next) => form.setFieldValue("note", next)}
                        onCtrlEnterSubmit={() => void form.handleSubmit()}
                        placeholder="记录补发备注或重做交付说明"
                    />

                    {errorMessage ? (
                        <Alert variant="destructive" role="alert">
                            <AlertTitle>补发未完成</AlertTitle>
                            <AlertDescription>{errorMessage}</AlertDescription>
                        </Alert>
                    ) : null}
                </DetailFormGrid>
            </form>

            <WorkspaceTaskFooter
                summary={footerSummary}
                fallback={
                    footerActions ? (
                        <div className="flex w-full flex-wrap items-center justify-between gap-3 border-t border-border/60 pt-3">
                            {footerSummary}
                            <div className="ml-auto">{footerActions}</div>
                        </div>
                    ) : null
                }
            >
                {footerActions}
            </WorkspaceTaskFooter>
        </WorkspaceFactGroup>
    )
}
