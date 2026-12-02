"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import { useStore } from "@tanstack/react-form"
import {
    AlertCircleIcon,
    CheckCircle2Icon,
    FileTextIcon,
    PanelRightCloseIcon,
    TriangleAlertIcon,
    XIcon,
} from "lucide-react"

import {
    BusinessFailureState,
    DetailFormGrid,
    DetailInlineTable,
    DetailWorkspaceMeta,
    OptionCombobox,
    PaperDocumentViewport,
    QuantityValue,
    ReasonTextareaField,
    TableEmptyCell,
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
import { NativeCheckbox } from "@/components/ui/checkbox"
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
import { uploadEvidenceFileAsset } from "@/features/file-assets/api/file-assets"
import type {
    ReshipSalesReturnCaseInput,
    SalesReturnCaseRow,
    SalesReturnLineRow,
    SalesReturnQualityResult,
} from "@/features/sales-orders/api/sales-return-cases"
import { SalesOrderPaperDocument } from "@/features/sales-orders/components/sales-order-paper-dialog"
import { SalesOrderPaperPreviewDialog } from "@/features/sales-orders/components/sales-order-paper-preview-dialog"
import { SalesReturnProcurementReturnDialog } from "@/features/sales-orders/components/sales-return-case-disposition-dialogs"
import { useSalesOrderDetailQuery } from "@/features/sales-orders/hooks/queries"
import {
    useReshipSalesReturnCaseMutation,
    useSalesReturnCaseQuery,
    useWarehouseInspectSalesReturnCaseMutation,
} from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatQty,
    isPositiveQty,
} from "@/features/sales-orders/lib/acceptance-model"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import {
    clampZeroFixed,
    compareDecimal,
    parseDecimal,
    subtractFixed,
    sumFixed,
} from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
} from "@/lib/formal-command"
import { hasPermission } from "@/lib/permissions"
import { salesReturnActionText } from "@/lib/ui-text"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import {
    isWorkspaceFrameActive,
    subscribeWorkspaceHotkeyAction,
} from "@/lib/workspace-hotkeys"
import type { WorkspaceWorkItem } from "../types"
import { WorkspaceReturnEvidence } from "./workspace-return-evidence"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

const NOTE_MAX_CHARS = 170
const NOTE_MAX_BYTES = 512
const MAX_EVIDENCE_BYTES = 5 * 1024 * 1024

type SalesReturnTaskMode = "warehouse_inspection" | "reship"

type InspectDraft = {
    receivedQuantity: string
    qualityResult: SalesReturnQualityResult
    restockableQuantity: string
}

type ReshipAttemptPayload = Omit<ReshipSalesReturnCaseInput, "idempotencyKey">

function validateOptionalNote(value: string): string | undefined {
    if (
        Array.from(value).length > NOTE_MAX_CHARS ||
        utf8ByteLength(value) > NOTE_MAX_BYTES
    ) {
        return `备注说明不能超过 ${NOTE_MAX_CHARS} 字（${NOTE_MAX_BYTES} 字节）。`
    }
    return undefined
}

function lineRemainingReceiveQty(line: SalesReturnLineRow): string {
    const explicit = (
        line as SalesReturnLineRow & { remainingReceiveQuantity?: string }
    ).remainingReceiveQuantity
    if (explicit != null && explicit.trim() !== "") return explicit
    if (line.receivedQuantity == null) return line.requestedQuantity
    try {
        return clampZeroFixed(
            subtractFixed(line.requestedQuantity, line.receivedQuantity, {
                maxScale: 6,
                outputScale: 6,
            }),
            { maxScale: 6, outputScale: 6 },
        )
    } catch {
        return "0"
    }
}

function validateInspectDraft(
    draft: InspectDraft,
    maxReceivable: string,
): { receivedError?: string; restockError?: string } {
    const received = draft.receivedQuantity.trim()
    const restock = draft.restockableQuantity.trim()
    let receivedError: string | undefined
    let restockError: string | undefined
    let receivedValid = false

    if (!received) {
        receivedError = "请填写本次实退数量"
    } else {
        try {
            parseDecimal(received, { maxScale: 6 })
            if (compareDecimal(received, "0", 6) < 0) {
                receivedError = "实退数量不能为负"
            } else if (compareDecimal(received, maxReceivable, 6) > 0) {
                receivedError = `不能超过待收 ${formatQty(maxReceivable)}`
            } else {
                receivedValid = true
            }
        } catch {
            receivedError = "请输入合法数量（最多 6 位小数）"
        }
    }

    if (!restock) {
        restockError = "请填写可重新入库数量"
    } else {
        try {
            parseDecimal(restock, { maxScale: 6 })
            if (compareDecimal(restock, "0", 6) < 0) {
                restockError = "可入库数量不能为负"
            } else if (
                draft.qualityResult === "unqualified" &&
                compareDecimal(restock, "0", 6) > 0
            ) {
                restockError = "不合格商品可入库必须为 0"
            } else if (
                receivedValid &&
                compareDecimal(restock, received, 6) > 0
            ) {
                restockError = "不能超过本次实退数量"
            }
        } catch {
            restockError = "请输入合法数量（最多 6 位小数）"
        }
    }

    return { receivedError, restockError }
}

function validateReshipQty(raw: string, remaining: string): string | undefined {
    const trimmed = raw.trim()
    if (!trimmed) return undefined
    try {
        parseDecimal(trimmed, { maxScale: 6 })
    } catch {
        return "请输入合法数量（最多 6 位小数）"
    }
    if (compareDecimal(trimmed, "0", 6) <= 0) {
        return "补发数量须大于 0"
    }
    if (compareDecimal(trimmed, remaining, 6) > 0) {
        return `不能超过待补 ${formatQty(remaining)}`
    }
    return undefined
}

function lineDisplay(line: SalesReturnLineRow, index: number) {
    return {
        name: line.productName || `商品明细 ${index + 1}`,
        spec:
            line.specification && line.specification !== "无规格"
                ? line.specification
                : undefined,
        unit: line.unit ?? "",
    }
}

function TaskSkeleton() {
    return (
        <div className="space-y-5 py-2" aria-busy="true">
            <span className="sr-only">正在读取售后处理单…</span>
            <div className="grid grid-cols-1 gap-4 @sm/document:grid-cols-3">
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
    const canReadSalesOrder =
        profile.isSuccess &&
        hasPermission(profile.data.permissions, "sales_order:detail")
    const canProcurementReturn =
        mode === "reship" &&
        profile.isSuccess &&
        hasPermission(
            profile.data.permissions,
            "sales_return_case:procurement_return",
        )
    const canReadSalesReturnCase =
        profile.isSuccess &&
        (hasPermission(profile.data.permissions, "sales_return_case:detail") ||
            hasPermission(profile.data.permissions, "sales_return_case:list") ||
            hasPermission(
                profile.data.permissions,
                mode === "warehouse_inspection"
                    ? "sales_return_case:inspect"
                    : "sales_return_case:reship",
            ) ||
            item.allowedActions.includes("PROCESS"))
    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(
        canReadSalesReturnCase ? caseId : "",
    )
    const orderQuery = useSalesOrderDetailQuery(
        canReadSalesOrder ? item.businessObjectId : "",
    )
    const order = canReadSalesOrder ? orderQuery.data : undefined

    const [railOpen, setRailOpen] = useState(false)
    const [narrowOpen, setNarrowOpen] = useState(false)
    const [wide, setWide] = useState(false)
    const surfaceRef = useRef<HTMLDivElement>(null)
    const inspector = useWorkspaceInspectorMode()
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
                        compact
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
                {!profile.isPending && !canReadSalesReturnCase ? (
                    <BusinessFailureState
                        kind="permission"
                        title="无权查看关联售后处理单"
                        error={
                            new Error(
                                "当前账号缺少售后处理单详情查看权限，请联系管理员开通。",
                            )
                        }
                    />
                ) : !caseId || salesReturn.isError ? (
                    <BusinessFailureState
                        id={`${idPrefix}-retry`}
                        title="售后处理单读取失败"
                        error={
                            salesReturn.error ??
                            new Error("未找到关联售后单，请刷新任务后重试。")
                        }
                        onRetry={() => {
                            if (caseId) void salesReturn.refetch()
                        }}
                    />
                ) : profile.isPending || salesReturn.isPending || !row ? (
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

                        <WorkspaceReturnEvidence
                            attachmentIds={row.evidenceAttachmentIds}
                            returnNo={row.returnNo}
                            idPrefix={idPrefix}
                        />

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
                                canProcurementReturn={canProcurementReturn}
                                onRefetchCase={() => {
                                    if (caseId && canReadSalesReturnCase) {
                                        void salesReturn.refetch()
                                    }
                                }}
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
    const [submittedOnce, setSubmittedOnce] = useState(false)
    const [completed, setCompleted] = useState(false)

    const uninspectedLines = useMemo(
        () =>
            row.lines.filter((line) =>
                isPositiveQty(lineRemainingReceiveQty(line)),
            ),
        [row.lines],
    )

    const defaults = useMemo(() => {
        const drafts: Record<string, InspectDraft> = {}
        for (const line of uninspectedLines) {
            const remaining = formatQty(lineRemainingReceiveQty(line))
            drafts[line.id] = {
                receivedQuantity: remaining,
                qualityResult: "qualified",
                restockableQuantity: remaining,
            }
        }
        return {
            warehouseId:
                uninspectedLines.find((line) => line.warehouseId)
                    ?.warehouseId ??
                row.lines.find((line) => line.warehouseId)?.warehouseId ??
                "",
            drafts,
            note: "",
            expectMoreParcels: false,
        }
    }, [row.lines, uninspectedLines])

    const form = useAppForm({
        defaultValues: defaults,
        onSubmit: async ({ value }) => {
            if (mutation.isPending || completed) return
            setErrorMessage(null)
            setWarehouseTouched(true)
            setSubmittedOnce(true)
            if (!value.warehouseId) {
                setErrorMessage("请选择退货入仓的目标仓库。")
                return
            }
            const noteErr = validateOptionalNote(value.note)
            if (noteErr) {
                setErrorMessage(noteErr)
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
                const maxReceivable = lineRemainingReceiveQty(line)
                const check = validateInspectDraft(draft, maxReceivable)
                if (check.receivedError || check.restockError) {
                    setErrorMessage(
                        check.receivedError ??
                            check.restockError ??
                            "请核对明细实退与可重新入库数量。",
                    )
                    return
                }
                payloadLines.push({
                    salesReturnLineId: line.id,
                    receivedQuantity: draft.receivedQuantity.trim(),
                    qualityResult: draft.qualityResult,
                    restockableQuantity: draft.restockableQuantity.trim(),
                })
            }
            const enteredTotal = sumFixed(
                payloadLines.map((line) => line.receivedQuantity),
                { maxScale: 6, outputScale: 6 },
            )
            const remainingTotal = sumFixed(
                uninspectedLines.map((line) => lineRemainingReceiveQty(line)),
                { maxScale: 6, outputScale: 6 },
            )
            const shortReceiptOnSubmit =
                compareDecimal(enteredTotal, remainingTotal, 6) < 0
            const allPreviouslyInspected =
                uninspectedLines.length > 0 &&
                uninspectedLines.every((line) => line.receivedQuantity != null)
            const expectMoreOnSubmit =
                shortReceiptOnSubmit && value.expectMoreParcels
            if (
                allPreviouslyInspected &&
                compareDecimal(enteredTotal, "0", 6) === 0 &&
                expectMoreOnSubmit
            ) {
                setErrorMessage(
                    "勾选「还有后续包裹」时，本次分批验收至少须有一条明细实退数量大于 0；若后续包裹不再退回，请取消勾选以完结少收验收。",
                )
                return
            }

            try {
                const updated = await mutation.mutateAsync({
                    caseId: row.id,
                    expectedVersion: row.version,
                    warehouseId: value.warehouseId,
                    note: value.note.trim() || undefined,
                    expectMoreParcels: expectMoreOnSubmit,
                    lines: payloadLines,
                })
                const stillPending =
                    updated.status === "pending_warehouse_acceptance" &&
                    updated.lines.some((line) =>
                        isPositiveQty(lineRemainingReceiveQty(line)),
                    )
                toast.add({
                    type: "success",
                    title: stillPending
                        ? "已登记本批仓储退货验收"
                        : "仓储退货验收已完成",
                    description: stillPending
                        ? `${updated.returnNo} 本批收货已记账，待后续包裹到达后继续验收。`
                        : compareDecimal(enteredTotal, "0", 6) === 0
                          ? `${updated.returnNo} 已按累计实收数量完结少收验收。`
                          : `${updated.returnNo} 合格数量已计入仓库可用库存。`,
                })
                if (!stillPending) {
                    setCompleted(true)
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
    const noteError = validateOptionalNote(values.note)
    const { isShortReceipt, isAllZeroSubsequentBatch } = useMemo(() => {
        if (uninspectedLines.length === 0) {
            return { isShortReceipt: false, isAllZeroSubsequentBatch: false }
        }
        try {
            const enteredTotal = sumFixed(
                uninspectedLines.map(
                    (line) =>
                        values.drafts[line.id]?.receivedQuantity.trim() || "0",
                ),
                { maxScale: 6, outputScale: 6 },
            )
            const remainingTotal = sumFixed(
                uninspectedLines.map((line) => lineRemainingReceiveQty(line)),
                { maxScale: 6, outputScale: 6 },
            )
            const allPrev = uninspectedLines.every(
                (line) => line.receivedQuantity != null,
            )
            return {
                isShortReceipt:
                    compareDecimal(enteredTotal, remainingTotal, 6) < 0,
                isAllZeroSubsequentBatch:
                    allPrev && compareDecimal(enteredTotal, "0", 6) === 0,
            }
        } catch {
            return { isShortReceipt: false, isAllZeroSubsequentBatch: false }
        }
    }, [uninspectedLines, values.drafts])
    const canExecute =
        item.allowedActions.includes("PROCESS") &&
        uninspectedLines.length > 0 &&
        !completed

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

    if (completed || uninspectedLines.length === 0) {
        return (
            <Alert variant="success" role="status">
                <CheckCircle2Icon aria-hidden="true" />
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
            disabled={mutation.isPending || Boolean(noteError)}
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
                                        申请 / 已收
                                    </TableHead>
                                    <TableHead
                                        data-align="end"
                                        className="w-28"
                                    >
                                        本次实退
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
                                    const maxReceivable =
                                        lineRemainingReceiveQty(line)
                                    const draft = values.drafts[line.id] ?? {
                                        receivedQuantity:
                                            formatQty(maxReceivable),
                                        qualityResult: "qualified" as const,
                                        restockableQuantity:
                                            formatQty(maxReceivable),
                                    }
                                    const cellErrors = validateInspectDraft(
                                        draft,
                                        maxReceivable,
                                    )
                                    const showReceivedErr =
                                        (submittedOnce ||
                                            draft.receivedQuantity !==
                                                formatQty(maxReceivable)) &&
                                        Boolean(cellErrors.receivedError)
                                    const showRestockErr =
                                        (submittedOnce ||
                                            draft.restockableQuantity !==
                                                formatQty(maxReceivable)) &&
                                        Boolean(cellErrors.restockError)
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
                                            <TableCell data-align="end">
                                                <div className="flex flex-col items-end">
                                                    <QuantityValue
                                                        value={
                                                            line.requestedQuantity
                                                        }
                                                        unit={meta.unit}
                                                    />
                                                    {line.receivedQuantity !=
                                                    null ? (
                                                        <span className="num text-xs text-muted-foreground">
                                                            已收{" "}
                                                            {formatQty(
                                                                line.receivedQuantity,
                                                            )}
                                                        </span>
                                                    ) : (
                                                        <TableEmptyCell
                                                            label="待首次验收"
                                                            variant="label"
                                                        />
                                                    )}
                                                </div>
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="align-top whitespace-normal"
                                            >
                                                <div className="flex flex-col items-end gap-1">
                                                    <Input
                                                        id={`${idPrefix}-received-${seg}`}
                                                        aria-label={`${meta.name} 实退数量`}
                                                        aria-invalid={
                                                            showReceivedErr
                                                                ? "true"
                                                                : undefined
                                                        }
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
                                                                event.target
                                                                    .value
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
                                                    {showReceivedErr ? (
                                                        <span className="text-right text-xs text-destructive">
                                                            {
                                                                cellErrors.receivedError
                                                            }
                                                        </span>
                                                    ) : null}
                                                </div>
                                            </TableCell>
                                            <TableCell className="align-top">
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
                                            <TableCell
                                                data-align="end"
                                                className="align-top whitespace-normal"
                                            >
                                                <div className="flex flex-col items-end gap-1">
                                                    <Input
                                                        id={`${idPrefix}-restock-${seg}`}
                                                        aria-label={`${meta.name} 可重新入库数量`}
                                                        aria-invalid={
                                                            showRestockErr
                                                                ? "true"
                                                                : undefined
                                                        }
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
                                                    {showRestockErr ? (
                                                        <span className="text-right text-xs text-destructive">
                                                            {
                                                                cellErrors.restockError
                                                            }
                                                        </span>
                                                    ) : null}
                                                </div>
                                            </TableCell>
                                        </TableRow>
                                    )
                                })}
                            </TableBody>
                        </Table>
                    </DetailInlineTable>

                    {isShortReceipt ? (
                        <label
                            htmlFor={`${idPrefix}-expect-more-parcels`}
                            className="flex cursor-pointer items-start gap-2.5 rounded-md border border-border/70 bg-surface-sunken/60 px-3 py-2.5 text-body-compact"
                        >
                            <NativeCheckbox
                                id={`${idPrefix}-expect-more-parcels`}
                                checked={values.expectMoreParcels}
                                disabled={mutation.isPending || !canExecute}
                                onCheckedChange={(checked) =>
                                    form.setFieldValue(
                                        "expectMoreParcels",
                                        checked,
                                    )
                                }
                                className="mt-0.5"
                            />
                            <span className="space-y-0.5">
                                <span className="block font-medium text-foreground">
                                    还有后续包裹，暂不完结入仓验收
                                </span>
                                <span className="block text-xs text-muted-foreground">
                                    {isAllZeroSubsequentBatch
                                        ? "本次各行实退均为 0：取消勾选将按已有累计实收数量完结少收验收，不再等待后续包裹。"
                                        : "不勾选时将按累计实收数量完结入仓验收，并进入少收红字确认流程。"}
                                </span>
                            </span>
                        </label>
                    ) : null}

                    <ReasonTextareaField
                        id={`${idPrefix}-note`}
                        mode="chars"
                        max={NOTE_MAX_CHARS}
                        label="仓储验收备注（选填）"
                        rows={2}
                        disabled={mutation.isPending || !canExecute}
                        value={values.note}
                        error={noteError}
                        invalid={Boolean(noteError)}
                        onChange={(next) => form.setFieldValue("note", next)}
                        onCtrlEnterSubmit={() => void form.handleSubmit()}
                        placeholder="记录外包装或质检情况"
                    />

                    {errorMessage ? (
                        <Alert variant="destructive" role="alert">
                            <AlertCircleIcon aria-hidden="true" />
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
    canProcurementReturn,
    onRefetchCase,
    onTaskCompleted,
}: {
    row: SalesReturnCaseRow
    item: WorkspaceWorkItem
    idPrefix: string
    canProcurementReturn: boolean
    onRefetchCase?: () => void
    onTaskCompleted?: (id: string) => void
}) {
    const mutation = useReshipSalesReturnCaseMutation()
    const [ledger] = useState(() => new FormalCommandKeyLedger())
    const ledgerSlot = `reship:${row.id}:v${row.version}`
    const [uploading, setUploading] = useState(false)
    const [errorMessage, setErrorMessage] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const [submittedOnce, setSubmittedOnce] = useState(false)
    const [completed, setCompleted] = useState(false)
    const [returnedToSales, setReturnedToSales] = useState(false)
    const [procurementReturnOpen, setProcurementReturnOpen] = useState(false)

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
            setSubmittedOnce(true)

            const locked = ledger.peek<ReshipAttemptPayload>(ledgerSlot)
            let identity = locked
            if (!identity) {
                const noteErr = validateOptionalNote(value.note)
                if (noteErr) {
                    setErrorMessage(noteErr)
                    return
                }
                const payloadLines: Array<{
                    salesReturnLineId: string
                    quantity: string
                }> = []
                for (const line of pendingLines) {
                    const raw = (value.quantities[line.id] ?? "").trim()
                    if (!raw) continue
                    const qtyErr = validateReshipQty(
                        raw,
                        line.remainingReshipQuantity,
                    )
                    if (qtyErr) {
                        setErrorMessage(qtyErr)
                        return
                    }
                    payloadLines.push({
                        salesReturnLineId: line.id,
                        quantity: raw,
                    })
                }
                if (payloadLines.length === 0) {
                    setErrorMessage("请至少填写一条补发明细数量。")
                    return
                }

                let evidenceAttachmentId: string | undefined
                if (value.evidenceFile) {
                    try {
                        setUploading(true)
                        const uploaded = await uploadEvidenceFileAsset(
                            value.evidenceFile,
                        )
                        evidenceAttachmentId = uploaded.id
                    } catch (uploadError) {
                        setUploading(false)
                        setErrorMessage(
                            getErrorMessage(
                                uploadError,
                                "凭证上传失败，请稍后重试。",
                            ),
                        )
                        return
                    } finally {
                        setUploading(false)
                    }
                }

                identity = ledger.acquire<ReshipAttemptPayload>(
                    ledgerSlot,
                    `reship-${toAutomationIdSegment(row.id)}`,
                    {
                        caseId: row.id,
                        expectedVersion: row.version,
                        warehouseId: value.warehouseId || undefined,
                        carrier: value.carrier.trim() || undefined,
                        trackingNo: value.trackingNo.trim() || undefined,
                        note: value.note.trim() || undefined,
                        evidenceAttachmentId,
                        lines: payloadLines,
                    },
                )
            }

            try {
                const updated = await mutation.mutateAsync({
                    ...identity.payload,
                    idempotencyKey: identity.idempotencyKey,
                })
                ledger.settle(ledgerSlot, "succeeded")
                setOutcomeUnknown(false)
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
                const unknown = isCommandOutcomeUnknown(error)
                ledger.settle(ledgerSlot, unknown ? "unknown" : "failed")
                setOutcomeUnknown(unknown)
                setErrorMessage(
                    getErrorMessage(
                        error,
                        unknown
                            ? "网络响应超时或结果未知，已锁定本次提交编号，请点击「核对提交结果」安全重试（不会重复扣减）。"
                            : "执行补发/重做失败，请检查库存或稍后重试。",
                    ),
                )
            }
        },
    })

    const values = useStore(form.store, (state) => state.values)
    const noteError = validateOptionalNote(values.note)
    const hasAnyExecution = row.lines.some(
        (line) =>
            (line.receivedQuantity != null &&
                compareDecimal(line.receivedQuantity, "0", 6) > 0) ||
            isPositiveQty(line.reshippedQuantity),
    )
    const showProcurementReturn =
        canProcurementReturn &&
        item.allowedActions.includes("PROCESS") &&
        Boolean(row.sourcePurchaseOrderId) &&
        !["draft", "in_approval", "rejected", "completed", "voided"].includes(
            row.status,
        ) &&
        row.creditPostedAt == null &&
        !hasAnyExecution &&
        !outcomeUnknown &&
        !returnedToSales &&
        !completed

    const canExecute =
        item.allowedActions.includes("PROCESS") &&
        (pendingLines.length > 0 || outcomeUnknown) &&
        !completed &&
        !returnedToSales

    useEffect(() => {
        if (!canExecute || busy) return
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
    }, [busy, canExecute, form])

    if (returnedToSales) {
        return (
            <Alert variant="success" role="status">
                <CheckCircle2Icon aria-hidden="true" />
                <AlertTitle>已退回给销售处理</AlertTitle>
                <AlertDescription>
                    关联售后处理单已退回给销售修改或作废，当前补发待办已完结。
                </AlertDescription>
            </Alert>
        )
    }

    if (completed || (pendingLines.length === 0 && !outcomeUnknown)) {
        return (
            <Alert variant="success" role="status">
                <CheckCircle2Icon aria-hidden="true" />
                <AlertTitle>全部明细已完成补发 / 重做</AlertTitle>
                <AlertDescription>
                    已唤醒销售的客户验收任务，等待客户对补发批次正向签收。
                </AlertDescription>
            </Alert>
        )
    }

    const inputsLocked = busy || !canExecute || outcomeUnknown

    const footerSummary = (
        <span className="num text-xs text-muted-foreground">
            {outcomeUnknown
                ? "已锁定原提交编号，重试不会造成重复扣减"
                : `待补发 ${pendingLines.length} 行 · 完成后自动唤醒客户验收`}
        </span>
    )

    const footerActions =
        canExecute || showProcurementReturn ? (
            <div className="flex flex-wrap items-center gap-2">
                {showProcurementReturn ? (
                    <Button
                        id={`${idPrefix}-procurement-return`}
                        type="button"
                        size="sm"
                        variant="destructive"
                        disabled={busy}
                        onClick={() => setProcurementReturnOpen(true)}
                    >
                        {salesReturnActionText.procurementReturn}
                    </Button>
                ) : null}
                {canExecute ? (
                    <LoadingButton
                        id={`${idPrefix}-submit`}
                        type="submit"
                        form={`${idPrefix}-form`}
                        size="sm"
                        loading={busy}
                        disabled={
                            busy || (!outcomeUnknown && Boolean(noteError))
                        }
                    >
                        {outcomeUnknown ? "核对提交结果" : "确认补发 / 重做"}
                    </LoadingButton>
                ) : null}
            </div>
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
                                    const rawQty =
                                        values.quantities[line.id] ?? ""
                                    const qtyErr = validateReshipQty(
                                        rawQty,
                                        line.remainingReshipQuantity,
                                    )
                                    const showQtyErr =
                                        (submittedOnce ||
                                            rawQty !==
                                                formatQty(
                                                    line.remainingReshipQuantity,
                                                )) &&
                                        Boolean(qtyErr)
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
                                            <TableCell data-align="end">
                                                <div className="flex flex-col items-end">
                                                    <QuantityValue
                                                        value={
                                                            line.requestedQuantity
                                                        }
                                                        unit={meta.unit}
                                                    />
                                                    <span className="num text-xs text-muted-foreground">
                                                        已补{" "}
                                                        {formatQty(
                                                            line.reshippedQuantity,
                                                        )}
                                                    </span>
                                                </div>
                                            </TableCell>
                                            <TableCell data-align="end">
                                                <QuantityValue
                                                    value={
                                                        line.remainingReshipQuantity
                                                    }
                                                    unit={meta.unit}
                                                    className="font-medium text-warning-soft-foreground"
                                                />
                                            </TableCell>
                                            <TableCell
                                                data-align="end"
                                                className="align-top whitespace-normal"
                                            >
                                                <div className="flex flex-col items-end gap-1">
                                                    <Input
                                                        id={`${idPrefix}-qty-${seg}`}
                                                        aria-label={`${meta.name} 本次补发数量`}
                                                        aria-invalid={
                                                            showQtyErr
                                                                ? "true"
                                                                : undefined
                                                        }
                                                        size="sm"
                                                        className="num w-24 text-right"
                                                        inputMode="decimal"
                                                        disabled={inputsLocked}
                                                        value={rawQty}
                                                        onChange={(event) =>
                                                            form.setFieldValue(
                                                                "quantities",
                                                                (prev) => ({
                                                                    ...prev,
                                                                    [line.id]:
                                                                        event
                                                                            .target
                                                                            .value,
                                                                }),
                                                            )
                                                        }
                                                    />
                                                    {showQtyErr ? (
                                                        <span className="text-right text-xs text-destructive">
                                                            {qtyErr}
                                                        </span>
                                                    ) : null}
                                                </div>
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
                            disabled={inputsLocked}
                            placeholder="供应商直发/电子/服务可留空"
                        />
                        <FieldDescription>
                            仓发补发将实时扣减所选仓库可用库存；库存不足时直接阻断。
                        </FieldDescription>
                    </Field>

                    <div className="grid grid-cols-1 gap-3 @sm/document:grid-cols-2">
                        <Field>
                            <FieldLabel htmlFor={`${idPrefix}-carrier`}>
                                物流公司（物理补发选填）
                            </FieldLabel>
                            <Input
                                id={`${idPrefix}-carrier`}
                                value={values.carrier}
                                disabled={inputsLocked}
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
                                disabled={inputsLocked}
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
                            disabled={inputsLocked}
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
                        disabled={inputsLocked}
                        value={values.note}
                        error={noteError}
                        invalid={Boolean(noteError)}
                        onChange={(next) => form.setFieldValue("note", next)}
                        onCtrlEnterSubmit={() => void form.handleSubmit()}
                        placeholder="记录补发备注或重做交付说明"
                    />

                    {errorMessage ? (
                        <Alert
                            variant={outcomeUnknown ? "warning" : "destructive"}
                            role="alert"
                        >
                            {outcomeUnknown ? (
                                <TriangleAlertIcon aria-hidden="true" />
                            ) : (
                                <AlertCircleIcon aria-hidden="true" />
                            )}
                            <AlertTitle>
                                {outcomeUnknown
                                    ? "补发提交结果待核对"
                                    : "补发未完成"}
                            </AlertTitle>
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

            <SalesReturnProcurementReturnDialog
                target={procurementReturnOpen ? row : null}
                idPrefix={`${idPrefix}-procurement-return-dialog`}
                onClose={() => setProcurementReturnOpen(false)}
                onSucceeded={() => {
                    setReturnedToSales(true)
                    onRefetchCase?.()
                    onTaskCompleted?.(item.workItemId)
                }}
            />
        </WorkspaceFactGroup>
    )
}
