"use client"

import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import Link from "next/link"
import { useMutation, useQueryClient } from "@tanstack/react-query"
import { useStore } from "@tanstack/react-form"
import {
    AlertCircleIcon,
    CheckCircle2Icon,
    FileTextIcon,
    InfoIcon,
    PanelRightCloseIcon,
    TriangleAlertIcon,
    XIcon,
} from "lucide-react"
import { z } from "zod"

import {
    BusinessFailureState,
    DecisionKpiBar,
    DetailWorkspaceMeta,
    MoneyValue,
    PaperDocumentViewport,
    QuantityValue,
    ReasonTextareaField,
    UnifiedMaterialViewer,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    WorkspaceProcessingPane,
    WorkspaceTaskFooter,
    useWorkspaceInspectorMode,
} from "@/components/business"
import { toFieldErrors, useAppForm } from "@/components/form"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { LoadingButton } from "@/components/ui/loading-button"
import { Skeleton } from "@/components/ui/skeleton"
import { Spinner } from "@/components/ui/spinner"
import { StatusBadge } from "@/components/ui/status-badge"
import {
    Table,
    TableBody,
    TableCell,
    TableFooter,
    TableHead,
    TableHeader,
    TableRow,
} from "@/components/ui/table"
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { toast } from "@/components/ui/toast"
import { useAccountProfileQuery } from "@/features/auth/queries"
import {
    confirmSalesDirectReturn,
    type ConfirmSalesDirectReturnInput,
} from "@/features/purchase-orders/api/purchase-return-orders"
import { PurchaseOrderPaperDocument } from "@/features/purchase-orders/components/purchase-order-paper-document"
import { usePurchaseOrderCenterQuery } from "@/features/purchase-orders/hooks/queries"
import { SalesReturnProcurementReturnDialog } from "@/features/sales-orders/components/sales-return-case-disposition-dialogs"
import { useSalesReturnCaseQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import { isPositiveQty } from "@/features/sales-orders/lib/acceptance-model"
import {
    commandFailureDisposition,
    type CommandFailureDisposition,
} from "@/lib/api/command-recovery"
import { getErrorMessage } from "@/lib/api/errors"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { formatDateTime, unixSecondsToIsoOrEmpty } from "@/lib/datetime"
import {
    compactFixed,
    compareDecimal,
    formatCurrencyFixed,
    multiplyFixed,
    parseDecimal,
    sumFixed,
} from "@/lib/fixed-decimal"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { salesReturnActionText } from "@/lib/ui-text"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import {
    isWorkspaceFrameActive,
    subscribeWorkspaceHotkeyAction,
} from "@/lib/workspace-hotkeys"
import { useWorkspaceTaskDetailQuery } from "../hooks/queries"
import { stripDocumentNumberPrefix } from "../lib/stable-number"
import type { WorkspaceWorkItem } from "../types"
import { WorkspaceDocumentPaperDialog } from "./workspace-document-paper-dialog"
import {
    buildReturnEvidenceFiles,
    WorkspaceReturnEvidence,
} from "./workspace-return-evidence"
import { WorkspaceTaskIdentityHeader } from "./workspace-task-identity-header"

const RECEIPT_MAX_CHARS = 500
const RECEIPT_MAX_BYTES = 1500
const AMOUNT_DECIMAL = { maxScale: 6, outputScale: 2 } as const
const QUANTITY_DECIMAL = { maxScale: 6, outputScale: 6 } as const
const RECEIPT_QUICK_PHRASES = [
    "供应商已确认签收全部退回商品",
    "已核对退货物流签收单号：",
    "供应商仓库已收货并电话确认",
] as const

type DirectReturnRailTab = "purchase" | "evidence"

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

function draftStorageKey(workItemId: string): string {
    return `erp.workspace.directReturnDraft:${workItemId}`
}

function readStoredDraft(workItemId: string): string {
    if (typeof window === "undefined") return ""
    try {
        return window.localStorage.getItem(draftStorageKey(workItemId)) ?? ""
    } catch {
        return ""
    }
}

function writeStoredDraft(workItemId: string, value: string): void {
    if (typeof window === "undefined") return
    try {
        const key = draftStorageKey(workItemId)
        if (value) window.localStorage.setItem(key, value)
        else window.localStorage.removeItem(key)
    } catch {
        // 隐私模式下忽略本地草稿写入失败
    }
}

function clearStoredDraft(workItemId: string): void {
    writeStoredDraft(workItemId, "")
}

function safeMultiplyGross(
    quantity: string,
    unitCostGross: string | undefined,
): string | undefined {
    if (!unitCostGross) return undefined
    try {
        if (compareDecimal(unitCostGross, "0", 6) < 0) return undefined
        return multiplyFixed(quantity, unitCostGross, {
            leftMaxScale: 6,
            rightMaxScale: 6,
            outputScale: 2,
        })
    } catch {
        return undefined
    }
}

function safeSumValues(
    values: readonly string[],
    options: { maxScale: number; outputScale: number },
): string | undefined {
    if (values.length === 0) return undefined
    try {
        return sumFixed(values, options)
    } catch {
        return undefined
    }
}

function DirectReturnSkeleton() {
    return (
        <div className="space-y-5 py-4" aria-busy="true">
            <span className="sr-only">正在读取退货资料…</span>
            <div className="grid grid-cols-1 gap-4 @[480px]/document:grid-cols-2 @[800px]/document:grid-cols-3">
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
                <Skeleton className="h-10 w-full rounded-md" />
            </div>
            <Skeleton className="h-28 w-full rounded-md" />
            <Skeleton className="h-24 w-full rounded-md" />
        </div>
    )
}

/**
 * 客户直退确认任务工作面（`PURCHASE_DIRECT_RETURN`，原型 B2：单笔核验与执行登记型）：
 * 上部展示决策金额/总量带、结构化退货事实、退回商品对照表与客户异常凭证，
 * 下部承接限宽供应商收货登记表单；宽屏按需展开右侧「原采购单 / 异常凭证」对照轨。
 */
export function WorkspacePurchaseDirectReturnTask({
    item,
    onTaskCompleted,
}: {
    item: WorkspaceWorkItem
    onTaskCompleted?: (id: string) => void
}) {
    const profile = useAccountProfileQuery()
    const permissions = profile.data?.permissions
    const canReadPurchaseOrder =
        profile.isSuccess && hasPermission(permissions, "purchase_order:detail")
    const canReadSalesOrder =
        profile.isSuccess && hasPermission(permissions, "sales_order:detail")
    const canListSalesReturns =
        profile.isSuccess &&
        hasPermission(permissions, "sales_return_case:list")
    const canProcurementReturn =
        profile.isSuccess &&
        hasPermission(permissions, "sales_return_case:procurement_return")
    const canReadSalesReturnCase =
        profile.isSuccess &&
        (hasPermission(permissions, "sales_return_case:detail") ||
            canListSalesReturns ||
            item.allowedActions.includes("PROCESS"))
    const caseId = item.routeContext?.salesReturnCaseId ?? ""
    const salesReturn = useSalesReturnCaseQuery(
        canReadSalesReturnCase ? caseId : "",
    )
    const purchase = usePurchaseOrderCenterQuery(
        canReadPurchaseOrder ? item.businessObjectId : "",
    )
    const taskDetail = useWorkspaceTaskDetailQuery(
        item.workItemId,
        profile.data,
        false,
    )
    const client = useQueryClient()
    const mutation = useMutation({
        mutationFn: confirmSalesDirectReturn,
        meta: { suppressErrorToast: true },
    })
    const attempt = useRef<ConfirmSalesDirectReturnInput | null>(null)
    const submitting = useRef(false)
    const [failure, setFailure] = useState<{
        disposition: CommandFailureDisposition
        message: string
    }>()
    const unknown = failure?.disposition === "unknown"
    const conflicted = failure?.disposition === "conflict"
    const [confirmed, setConfirmed] = useState(false)
    const [returnedToSales, setReturnedToSales] = useState(false)
    const [procurementReturnOpen, setProcurementReturnOpen] = useState(false)
    const [railOpen, setRailOpen] = useState(false)
    const [railTab, setRailTab] = useState<DirectReturnRailTab>("purchase")
    const [activeEvidenceId, setActiveEvidenceId] = useState<
        string | undefined
    >()
    const [narrowPaperOpen, setNarrowPaperOpen] = useState(false)
    const [narrowEvidenceOpen, setNarrowEvidenceOpen] = useState(false)
    const [wide, setWide] = useState(false)
    const [inSheet, setInSheet] = useState(false)
    const surfaceRef = useRef<HTMLDivElement>(null)
    const inspector = useWorkspaceInspectorMode()
    const useRail = wide && !inspector && !inSheet

    const idPrefix = `workspace-direct-return-${toAutomationIdSegment(item.workItemId)}`
    const row = salesReturn.data
    const purchaseOrder = canReadPurchaseOrder ? purchase.data : undefined
    const taskDocumentNumber = stripDocumentNumberPrefix(item.stableNumber)
    const purchaseNo =
        purchaseOrder?.identity.purchaseNo || taskDocumentNumber || undefined
    const supplier =
        purchaseOrder?.header.supplierSnapshot ||
        item.counterpartyName ||
        undefined
    const evidenceFiles = useMemo(
        () =>
            buildReturnEvidenceFiles(row?.evidenceAttachmentIds, row?.returnNo),
        [row?.evidenceAttachmentIds, row?.returnNo],
    )
    const hasEvidence = evidenceFiles.length > 0
    const canOpenRail = canReadPurchaseOrder || hasEvidence
    const effectiveRailTab: DirectReturnRailTab =
        railTab === "evidence" && hasEvidence
            ? "evidence"
            : canReadPurchaseOrder
              ? "purchase"
              : "evidence"

    const hasError =
        profile.isError ||
        !caseId ||
        salesReturn.isError ||
        (canReadPurchaseOrder && purchase.isError)
    const isLoading =
        profile.isPending ||
        salesReturn.isPending ||
        (canReadPurchaseOrder && purchase.isPending)
    const canProcess = item.allowedActions.includes("PROCESS")
    const ready = Boolean(
        row &&
        !hasError &&
        !isLoading &&
        row.status === "pending_procurement" &&
        canProcess,
    )
    const isTaskFinished = confirmed || returnedToSales
    const hasAnyExecution = row
        ? row.lines.some(
              (line) =>
                  (line.receivedQuantity != null &&
                      compareDecimal(line.receivedQuantity, "0", 6) > 0) ||
                  isPositiveQty(line.reshippedQuantity),
          )
        : false
    const canShowProcurementReturn = Boolean(
        canProcurementReturn &&
        ready &&
        !isTaskFinished &&
        row &&
        row.creditPostedAt == null &&
        !hasAnyExecution,
    )

    useLayoutEffect(() => {
        const surface = surfaceRef.current
        if (!surface) return
        const sheet = surface.closest(
            '[data-business-component="task-action-sheet"]',
        )
        const main = surface.closest<HTMLElement>("#main-content") ?? surface
        setInSheet(Boolean(sheet))
        const sync = () =>
            setWide(
                !sheet && surface.clientWidth >= 960 && main.clientWidth >= 960,
            )
        sync()
        if (typeof ResizeObserver === "undefined") return
        const observer = new ResizeObserver(sync)
        observer.observe(surface)
        if (main !== surface) observer.observe(main)
        return () => observer.disconnect()
    }, [])

    useEffect(() => {
        if (inspector || !canOpenRail) return
        return subscribeWorkspaceHotkeyAction((action) => {
            if (action === "toggle-rail") {
                if (useRail) {
                    setRailOpen((open) => !open)
                } else if (canReadPurchaseOrder) {
                    setNarrowPaperOpen((open) => !open)
                } else if (hasEvidence) {
                    setNarrowEvidenceOpen((open) => !open)
                }
                return
            }
            if (action === "materials" && hasEvidence) {
                if (useRail) {
                    setRailTab("evidence")
                    setRailOpen(true)
                } else {
                    setActiveEvidenceId(
                        (current) => current ?? evidenceFiles[0]?.id,
                    )
                    setNarrowEvidenceOpen(true)
                }
            }
        })
    }, [
        canOpenRail,
        canReadPurchaseOrder,
        evidenceFiles,
        hasEvidence,
        inspector,
        useRail,
    ])

    const [debitAmountOverride, setDebitAmountOverride] = useState<
        string | null
    >(null)

    const form = useAppForm({
        defaultValues: {
            receipt: readStoredDraft(item.workItemId),
            amountAdjustmentReason: "",
        },
        validators: {
            onChange: z.object({
                receipt: receiptSchema,
                amountAdjustmentReason: z
                    .string()
                    .max(500, "金额调整说明不能超过 500 字"),
            }),
        },
        onSubmit: async ({ value }) => {
            if (
                submitting.current ||
                isTaskFinished ||
                conflicted ||
                (!ready && !attempt.current)
            )
                return
            const parsed = receiptSchema.safeParse(value.receipt)
            if (!parsed.success) return
            const effectiveDebit =
                debitAmountOverride !== null ? debitAmountOverride.trim() : ""
            if (effectiveDebit) {
                try {
                    parseDecimal(effectiveDebit, { maxScale: 2 })
                } catch {
                    setFailure({
                        disposition: "rejected",
                        message:
                            "拟红字应付冲减金额格式不正确，最多保留 2 位小数。",
                    })
                    return
                }
                if (compareDecimal(effectiveDebit, "0", 2) < 0) {
                    setFailure({
                        disposition: "rejected",
                        message: "拟红字应付冲减金额不能小于 0。",
                    })
                    return
                }
                if (
                    lineSummary.totalEstimatedAmount &&
                    compareDecimal(
                        effectiveDebit,
                        lineSummary.totalEstimatedAmount,
                        2,
                    ) !== 0 &&
                    !value.amountAdjustmentReason.trim()
                ) {
                    setFailure({
                        disposition: "rejected",
                        message:
                            "微调后的拟冲减金额与参考合计不一致，请填写金额调整说明。",
                    })
                    return
                }
            }
            submitting.current = true
            if (!unknown) setFailure(undefined)
            const input =
                attempt.current ??
                ({
                    taskId: item.workItemId,
                    expectedTaskVersion: item.taskVersion,
                    receiptReference: parsed.data,
                    idempotencyKey: crypto.randomUUID(),
                    debitAmount: effectiveDebit || undefined,
                    amountAdjustmentReason:
                        value.amountAdjustmentReason.trim() || undefined,
                } satisfies ConfirmSalesDirectReturnInput)
            attempt.current = input
            try {
                await mutation.mutateAsync(input)
                attempt.current = null
                clearStoredDraft(item.workItemId)
                setFailure(undefined)
                setConfirmed(true)
                toast.add({
                    type: "success",
                    title: "已登记供应商收货并提交审批",
                    description: row
                        ? `${row.returnNo} 已生成采购退货单并进入审批流程`
                        : undefined,
                })
                await Promise.all(
                    [
                        queryKeyRoots.salesReturnCases,
                        queryKeyRoots.purchaseReturnOrders,
                        queryKeyRoots.purchaseOrders,
                        queryKeyRoots.salesOrders,
                        queryKeyRoots.workItems,
                        queryKeyRoots.approvals,
                        queryKeyRoots.workspaceHome,
                        ["document-timeline"] as const,
                        ["inventory"] as const,
                    ].map((queryKey) => client.invalidateQueries({ queryKey })),
                )
                onTaskCompleted?.(item.workItemId)
            } catch (error) {
                const disposition = commandFailureDisposition(error)
                if (disposition !== "unknown") attempt.current = null
                setFailure({
                    disposition,
                    message: getErrorMessage(error, "请重新核对这笔退货。"),
                })
            } finally {
                submitting.current = false
            }
        },
    })

    const receiptValue = useStore(form.store, (state) => state.values.receipt)

    useEffect(() => {
        if (isTaskFinished) return
        writeStoredDraft(item.workItemId, receiptValue)
    }, [isTaskFinished, item.workItemId, receiptValue])

    useEffect(() => {
        if (typeof window === "undefined") return
        const key = draftStorageKey(item.workItemId)
        const onStorage = (event: StorageEvent) => {
            if (event.key !== key) return
            const next = event.newValue ?? ""
            if (next !== form.getFieldValue("receipt")) {
                form.setFieldValue("receipt", next)
            }
        }
        window.addEventListener("storage", onStorage)
        return () => window.removeEventListener("storage", onStorage)
    }, [form, item.workItemId])

    const canSubmit =
        (ready || unknown) &&
        !isTaskFinished &&
        !conflicted &&
        !mutation.isPending &&
        (unknown || Boolean(receiptValue.trim()))

    const refreshing =
        taskDetail.isFetching ||
        salesReturn.isFetching ||
        (canReadPurchaseOrder && purchase.isFetching)

    async function refreshConflict() {
        const options = { throwOnError: true, cancelRefetch: false }
        try {
            await Promise.all([
                taskDetail.refetch(options),
                salesReturn.refetch(options),
                canReadPurchaseOrder ? purchase.refetch(options) : undefined,
            ])
            setFailure(undefined)
        } catch (error) {
            setFailure({
                disposition: "conflict",
                message: getErrorMessage(error, "刷新失败，请重试。"),
            })
        }
    }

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

    const lineViews = useMemo(() => {
        if (!row) return []
        return row.lines.map((line, index) => {
            const sourceLine = purchaseOrder?.currentContent.lines.find(
                (source) => source.salesOrderLineId === line.salesOrderLineId,
            )
            const name =
                sourceLine?.itemName ||
                line.productName ||
                `商品明细 ${index + 1}`
            const unit = sourceLine?.unitName ?? line.unit ?? ""
            const unitCostGross = sourceLine?.unitCostGross
            const estimatedAmount = safeMultiplyGross(
                line.requestedQuantity,
                unitCostGross,
            )
            return {
                id: line.id,
                name,
                spec: line.specification,
                unit,
                requestedQuantity: line.requestedQuantity,
                purchasedQuantity: sourceLine?.quantity,
                unitCostGross,
                estimatedAmount,
            }
        })
    }, [purchaseOrder?.currentContent.lines, row])

    const lineSummary = useMemo(() => {
        const matchedAmounts = lineViews
            .map((entry) => entry.estimatedAmount)
            .filter((value): value is string => value !== undefined)
        const totalEstimatedAmount = safeSumValues(
            matchedAmounts,
            AMOUNT_DECIMAL,
        )
        const distinctUnits = Array.from(
            new Set(lineViews.map((entry) => entry.unit.trim())),
        )
        const singleUnit =
            distinctUnits.length === 1 ? distinctUnits[0] : undefined
        const totalQuantityRaw =
            singleUnit !== undefined
                ? safeSumValues(
                      lineViews.map((entry) => entry.requestedQuantity),
                      QUANTITY_DECIMAL,
                  )
                : undefined
        const totalQuantity =
            totalQuantityRaw !== undefined
                ? compactFixed(totalQuantityRaw)
                : undefined
        const hasPurchaseQty = lineViews.some(
            (entry) => entry.purchasedQuantity !== undefined,
        )
        const hasPrice = matchedAmounts.length > 0
        return {
            matchedPriceCount: matchedAmounts.length,
            totalLineCount: lineViews.length,
            totalEstimatedAmount,
            singleUnit,
            totalQuantity,
            hasPurchaseQty,
            hasPrice,
        }
    }, [lineViews])

    const discoveredAtLabel = useMemo(() => {
        if (!row) return undefined
        const iso = unixSecondsToIsoOrEmpty(row.discoveredAt)
        return iso ? formatDateTime(iso, "full") : undefined
    }, [row])

    const closeReference = () => {
        setRailOpen(false)
        setNarrowPaperOpen(false)
        setNarrowEvidenceOpen(false)
    }

    const handlePreviewEvidence = (fileId: string) => {
        setActiveEvidenceId(fileId)
        if (useRail) {
            setRailTab("evidence")
            setRailOpen(true)
        } else {
            setNarrowEvidenceOpen(true)
        }
    }

    const referenceActive = useRail
        ? railOpen
        : narrowPaperOpen || narrowEvidenceOpen

    const showRailTabs = canReadPurchaseOrder && hasEvidence

    const referenceRail =
        useRail && railOpen && canOpenRail ? (
            <div className="flex h-full min-h-0 min-w-0 flex-col bg-card">
                <div className="flex shrink-0 items-center justify-between gap-2 border-b border-border/60 py-2 pr-1">
                    {showRailTabs ? (
                        <Tabs
                            value={effectiveRailTab}
                            onValueChange={(next) => {
                                if (next === "purchase" || next === "evidence")
                                    setRailTab(next)
                            }}
                            className="min-w-0 flex-1 gap-0"
                        >
                            <TabsList
                                variant="line"
                                aria-label="右侧对照视图"
                                className="h-auto gap-4 border-b-0 bg-transparent p-0"
                            >
                                <TabsTrigger
                                    id={`${idPrefix}-rail-tab-purchase`}
                                    value="purchase"
                                    className="px-0 py-1.5 text-body-compact"
                                >
                                    原采购单
                                </TabsTrigger>
                                <TabsTrigger
                                    id={`${idPrefix}-rail-tab-evidence`}
                                    value="evidence"
                                    className="px-0 py-1.5 text-body-compact"
                                >
                                    异常凭证（{evidenceFiles.length}）
                                </TabsTrigger>
                            </TabsList>
                        </Tabs>
                    ) : (
                        <div className="min-w-0 py-0.5">
                            <h2 className="truncate text-body-compact font-semibold text-foreground">
                                {effectiveRailTab === "purchase"
                                    ? "原采购单对照"
                                    : `异常凭证（${evidenceFiles.length}）`}
                            </h2>
                            {effectiveRailTab === "purchase" && purchaseNo ? (
                                <p className="num truncate text-xs text-muted-foreground select-all">
                                    {purchaseNo}
                                </p>
                            ) : null}
                        </div>
                    )}
                    <Button
                        id={`${idPrefix}-reference-close`}
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        aria-label="收起右侧对照栏"
                        onClick={closeReference}
                    >
                        <XIcon aria-hidden="true" />
                    </Button>
                </div>
                {effectiveRailTab === "evidence" ? (
                    <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain py-3">
                        <UnifiedMaterialViewer
                            mode="docked"
                            files={evidenceFiles}
                            activeFileId={
                                activeEvidenceId ?? evidenceFiles[0]?.id
                            }
                            onActiveFileChange={setActiveEvidenceId}
                            idPrefix={`${idPrefix}-rail-evidence`}
                            className="h-full"
                        />
                    </div>
                ) : (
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
                )}
            </div>
        ) : null

    const footerSummary =
        row && ready && !unknown && !conflicted && !isTaskFinished ? (
            <span className="num inline-flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-muted-foreground">
                <span>待核实 {row.lines.length} 行商品</span>
                {lineSummary.totalEstimatedAmount ? (
                    <>
                        <span aria-hidden="true">·</span>
                        <span>
                            预计涉及采购额{" "}
                            <span className="font-medium text-foreground">
                                <MoneyValue
                                    value={lineSummary.totalEstimatedAmount}
                                    display="exact"
                                    inheritColor
                                />
                            </span>
                        </span>
                    </>
                ) : null}
            </span>
        ) : undefined

    const recoveryNotice =
        (unknown || conflicted) && !isTaskFinished ? (
            <Alert variant="warning" role="alert">
                <TriangleAlertIcon aria-hidden="true" />
                <AlertTitle>
                    {unknown ? "提交结果待确认" : "退货资料需重新核对"}
                </AlertTitle>
                <AlertDescription>
                    {unknown
                        ? "请使用下方按钮核对本次提交结果。"
                        : failure?.message}
                </AlertDescription>
            </Alert>
        ) : undefined

    const footerActions = conflicted ? (
        <LoadingButton
            id={`${idPrefix}-refresh-conflict`}
            type="button"
            size="sm"
            loading={refreshing}
            onClick={() => void refreshConflict()}
        >
            刷新最新数据
        </LoadingButton>
    ) : (ready || unknown) && !isTaskFinished ? (
        <div className="flex flex-wrap items-center gap-2">
            {canShowProcurementReturn && !unknown ? (
                <Button
                    id={`${idPrefix}-procurement-return`}
                    type="button"
                    size="sm"
                    variant="destructive"
                    disabled={mutation.isPending}
                    onClick={() => setProcurementReturnOpen(true)}
                >
                    {salesReturnActionText.procurementReturn}
                </Button>
            ) : null}
            <LoadingButton
                id={`${idPrefix}-submit`}
                type={unknown ? "button" : "submit"}
                form={unknown ? undefined : `${idPrefix}-form`}
                size="sm"
                loading={mutation.isPending}
                disabled={!canSubmit}
                onClick={unknown ? () => void form.handleSubmit() : undefined}
            >
                {unknown ? "核对提交结果" : "确认供应商已收货"}
            </LoadingButton>
        </div>
    ) : undefined

    const purchaseHref = `/procurement/orders/${encodeURIComponent(item.businessObjectId)}`
    const salesHref = row
        ? `/sales/orders/${encodeURIComponent(row.salesOrderId)}`
        : undefined
    const returnCaseHref = row
        ? `/sales/returns?tab=sales&q=${encodeURIComponent(row.returnNo)}`
        : undefined
    const canLinkSalesOrder = Boolean(
        salesHref && (canReadSalesOrder || row?.canViewSalesOrder),
    )

    const kpiItems =
        row && lineSummary.totalEstimatedAmount
            ? [
                  {
                      id: "return-purchase-amount",
                      label: "预计涉及采购额",
                      basis: "含税",
                      emphasis: "primary" as const,
                      formulaTooltip:
                          "按原采购单含税单价 × 本次客户直退数量汇总，供核实收货及拟红字应付金额参考",
                      value: (
                          <MoneyValue
                              value={lineSummary.totalEstimatedAmount}
                              display="exact"
                              inheritColor
                          />
                      ),
                      footnote:
                          lineSummary.matchedPriceCount <
                          lineSummary.totalLineCount
                              ? `已匹配 ${lineSummary.matchedPriceCount}/${lineSummary.totalLineCount} 项采购单价`
                              : `覆盖全部 ${lineSummary.totalLineCount} 项退回商品`,
                  },
                  {
                      id: "return-quantity",
                      label: "本次直退数量",
                      basis: "客户直退供应商",
                      emphasis: "secondary" as const,
                      value:
                          lineSummary.totalQuantity &&
                          lineSummary.singleUnit !== undefined ? (
                              <QuantityValue
                                  value={lineSummary.totalQuantity}
                                  unit={lineSummary.singleUnit}
                                  inheritColor
                              />
                          ) : (
                              <span className="num">
                                  {lineSummary.totalLineCount} 项商品
                              </span>
                          ),
                      footnote:
                          row.status === "pending_procurement"
                              ? "核实供应商全部签收后登记"
                              : `当前售后状态：${row.statusLabel}`,
                  },
              ]
            : []

    return (
        <div ref={surfaceRef} className="flex min-h-0 min-w-0 flex-1 flex-col">
            <WorkspaceProcessingPane
                archetype="action"
                className="@container/document"
                idPrefix={idPrefix}
                alertBanner={recoveryNotice}
                contextRail={
                    useRail && canOpenRail
                        ? {
                              collapsible: true,
                              resizable: true,
                              allowOnFullWidth: true,
                              defaultWidthPercent: 38,
                              minWidthPercent: 26,
                              maxWidthPercent: 52,
                              preferredMinWidthPercent:
                                  effectiveRailTab === "evidence"
                                      ? 42
                                      : undefined,
                              storageKey: "erp.workspace.directReturnRailWidth",
                              collapsed: !railOpen,
                              onCollapsedChange: (collapsed) =>
                                  setRailOpen(!collapsed),
                              label: "对照原采购单与异常凭证",
                              content: referenceRail,
                          }
                        : undefined
                }
                header={
                    <WorkspaceTaskIdentityHeader
                        item={item}
                        title="客户直退确认"
                        hideRailToggle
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
                        {canOpenRail ? (
                            <Button
                                id={`${idPrefix}-reference-toggle`}
                                type="button"
                                variant={
                                    useRail && referenceActive
                                        ? "secondary"
                                        : "ghost"
                                }
                                size="sm"
                                aria-expanded={
                                    useRail ? referenceActive : undefined
                                }
                                aria-haspopup={useRail ? undefined : "dialog"}
                                onClick={() => {
                                    if (useRail) {
                                        setRailOpen((open) => !open)
                                    } else if (canReadPurchaseOrder) {
                                        setNarrowPaperOpen((open) => !open)
                                    } else if (hasEvidence) {
                                        setActiveEvidenceId(
                                            (current) =>
                                                current ?? evidenceFiles[0]?.id,
                                        )
                                        setNarrowEvidenceOpen((open) => !open)
                                    }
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
                                    ? "收起对照栏"
                                    : canReadPurchaseOrder
                                      ? "对照采购单"
                                      : "查看异常凭证"}
                            </Button>
                        ) : null}
                        {canReadPurchaseOrder ? (
                            <Button
                                id={`${idPrefix}-purchase`}
                                size="sm"
                                variant="ghost"
                                render={<Link href={purchaseHref} />}
                            >
                                打开原采购单
                            </Button>
                        ) : null}
                    </WorkspaceTaskIdentityHeader>
                }
                aria-label="客户直退确认"
            >
                {hasError ? (
                    <div className="py-4">
                        <BusinessFailureState
                            id={`${idPrefix}-retry`}
                            title="退货资料读取失败"
                            error={
                                profile.error ??
                                salesReturn.error ??
                                purchase.error ??
                                new Error(
                                    "当前任务缺少关联售后单，请刷新任务。",
                                )
                            }
                            onRetry={() => {
                                if (profile.isError) void profile.refetch()
                                if (caseId && canReadSalesReturnCase)
                                    void salesReturn.refetch()
                                if (!caseId) void taskDetail.refetch()
                                if (canReadPurchaseOrder)
                                    void purchase.refetch()
                            }}
                        />
                    </div>
                ) : profile.isSuccess && !canReadSalesReturnCase ? (
                    <div className="py-4">
                        <Alert variant="info">
                            <InfoIcon aria-hidden="true" />
                            <AlertTitle>无权查看关联售后单</AlertTitle>
                            <AlertDescription>
                                请联系管理员开通售后单查看权限后再办理本任务。
                            </AlertDescription>
                        </Alert>
                    </div>
                ) : isLoading || !row ? (
                    <DirectReturnSkeleton />
                ) : (
                    <div className="space-y-5 py-4">
                        {returnedToSales ? (
                            <Alert variant="success" role="status">
                                <CheckCircle2Icon aria-hidden="true" />
                                <AlertTitle>已退回给销售处理</AlertTitle>
                                <AlertDescription>
                                    关联售后处理单已退回给销售修改或作废，当前采购执行待办已完结。
                                </AlertDescription>
                            </Alert>
                        ) : confirmed ? (
                            <Alert variant="success" role="status">
                                <CheckCircle2Icon aria-hidden="true" />
                                <AlertTitle>已登记供应商收货</AlertTitle>
                                <AlertDescription>
                                    采购退货单已提交审批。审批通过后系统将自动冲减应收和应付，并按余额安排退款与红票。
                                </AlertDescription>
                            </Alert>
                        ) : !ready && !unknown && !conflicted ? (
                            <Alert
                                variant={
                                    row.status === "pending_procurement"
                                        ? "info"
                                        : "success"
                                }
                                role="status"
                            >
                                {row.status === "pending_procurement" ? (
                                    <InfoIcon aria-hidden="true" />
                                ) : (
                                    <CheckCircle2Icon aria-hidden="true" />
                                )}
                                <AlertTitle>
                                    {row.status === "pending_procurement"
                                        ? "当前仅可查看退货资料"
                                        : `本直退确认无需重复登记（${row.statusLabel}）`}
                                </AlertTitle>
                                <AlertDescription>
                                    {row.status === "pending_procurement"
                                        ? "当前账号暂不具备本待办的办理权限，如需确认供应商收货请由当前责任人处理或联系主管转派。"
                                        : "关联售后单已推进至后续阶段，以下仅保留直退核验事实供追溯。"}
                                </AlertDescription>
                            </Alert>
                        ) : null}

                        <DecisionKpiBar
                            idPrefix={idPrefix}
                            ariaLabel="直退确认核验指标"
                            items={kpiItems}
                        />

                        <WorkspaceFactGroup
                            title="退货概要"
                            actions={
                                <StatusBadge
                                    label={row.statusLabel}
                                    tone={row.statusTone}
                                />
                            }
                        >
                            <WorkspaceFactGrid columns={3} ariaLabel="退货概要">
                                <WorkspaceFactItem
                                    label="供应商"
                                    value={supplier}
                                />
                                <WorkspaceFactItem
                                    label="客户"
                                    value={row.customerName}
                                />
                                <WorkspaceFactItem
                                    label="退货路径"
                                    value={row.returnRouteLabel}
                                />
                                <WorkspaceFactItem
                                    label="售后处理单号"
                                    numeric
                                    selectable={!canListSalesReturns}
                                >
                                    {canListSalesReturns && returnCaseHref ? (
                                        <Link
                                            id={`${idPrefix}-sales-return-link`}
                                            href={returnCaseHref}
                                            className="num text-primary underline-offset-2 hover:underline"
                                        >
                                            {row.returnNo}
                                        </Link>
                                    ) : (
                                        row.returnNo
                                    )}
                                </WorkspaceFactItem>
                                <WorkspaceFactItem
                                    label="原采购单号"
                                    numeric
                                    selectable={!canReadPurchaseOrder}
                                >
                                    {purchaseNo ? (
                                        canReadPurchaseOrder ? (
                                            <Link
                                                id={`${idPrefix}-purchase-order-link`}
                                                href={purchaseHref}
                                                className="num text-primary underline-offset-2 hover:underline"
                                            >
                                                {purchaseNo}
                                            </Link>
                                        ) : (
                                            purchaseNo
                                        )
                                    ) : null}
                                </WorkspaceFactItem>
                                <WorkspaceFactItem
                                    label="原销售单"
                                    numeric
                                    selectable={!canLinkSalesOrder}
                                >
                                    {row.salesOrderNo ? (
                                        canLinkSalesOrder && salesHref ? (
                                            <Link
                                                id={`${idPrefix}-sales-order-link`}
                                                href={salesHref}
                                                className="num text-primary underline-offset-2 hover:underline"
                                            >
                                                {row.salesOrderNo}
                                            </Link>
                                        ) : (
                                            row.salesOrderNo
                                        )
                                    ) : null}
                                </WorkspaceFactItem>
                                <WorkspaceFactItem
                                    label="异常发现时间"
                                    value={discoveredAtLabel}
                                    numeric
                                />
                                <WorkspaceFactItem
                                    label="处置方式"
                                    value={row.resolutionModeLabel}
                                />
                                <WorkspaceFactItem
                                    label="异常类型"
                                    value={row.caseTypeLabel}
                                />
                                <WorkspaceFactItem
                                    label="退货 / 异常说明"
                                    value={row.reason.trim()}
                                    span="full"
                                />
                            </WorkspaceFactGrid>
                            <WorkspaceReturnEvidence
                                attachmentIds={row.evidenceAttachmentIds}
                                returnNo={row.returnNo}
                                idPrefix={idPrefix}
                                title="异常凭证"
                                layout="field"
                                activeFileId={
                                    useRail &&
                                    railOpen &&
                                    effectiveRailTab === "evidence"
                                        ? (activeEvidenceId ??
                                          evidenceFiles[0]?.id)
                                        : undefined
                                }
                                onPreviewFile={(file) =>
                                    handlePreviewEvidence(file.id)
                                }
                            />
                        </WorkspaceFactGroup>

                        <WorkspaceFactGroup
                            title={`退回商品（${row.lines.length}）`}
                            divider
                        >
                            <Table
                                aria-label="退回商品"
                                className="text-body-compact"
                            >
                                <TableHeader className="bg-transparent [&_th]:bg-surface-sunken [&_th:first-child]:rounded-l-md [&_th:last-child]:rounded-r-md [&_tr]:border-b-0">
                                    <TableRow>
                                        <TableHead scope="col">
                                            商品明细
                                        </TableHead>
                                        {lineSummary.hasPurchaseQty ? (
                                            <TableHead
                                                scope="col"
                                                data-align="end"
                                            >
                                                原采购数量
                                            </TableHead>
                                        ) : null}
                                        <TableHead scope="col" data-align="end">
                                            本次退回
                                        </TableHead>
                                        {lineSummary.hasPrice ? (
                                            <>
                                                <TableHead
                                                    scope="col"
                                                    data-align="end"
                                                >
                                                    采购含税单价
                                                </TableHead>
                                                <TableHead
                                                    scope="col"
                                                    data-align="end"
                                                >
                                                    预计退回金额
                                                </TableHead>
                                            </>
                                        ) : null}
                                    </TableRow>
                                </TableHeader>
                                <TableBody>
                                    {lineViews.map((line) => (
                                        <TableRow key={line.id}>
                                            <TableCell className="whitespace-normal">
                                                <div className="font-medium text-foreground">
                                                    {line.name}
                                                </div>
                                                {line.spec ? (
                                                    <div className="num mt-0.5 text-xs text-muted-foreground">
                                                        {line.spec}
                                                    </div>
                                                ) : null}
                                            </TableCell>
                                            {lineSummary.hasPurchaseQty ? (
                                                <TableCell
                                                    data-align="end"
                                                    className="text-muted-foreground"
                                                >
                                                    {line.purchasedQuantity !==
                                                    undefined ? (
                                                        <QuantityValue
                                                            value={
                                                                line.purchasedQuantity
                                                            }
                                                            unit={line.unit}
                                                        />
                                                    ) : (
                                                        "—"
                                                    )}
                                                </TableCell>
                                            ) : null}
                                            <TableCell data-align="end">
                                                <QuantityValue
                                                    value={
                                                        line.requestedQuantity
                                                    }
                                                    unit={line.unit}
                                                    className="font-medium text-foreground"
                                                />
                                            </TableCell>
                                            {lineSummary.hasPrice ? (
                                                <>
                                                    <TableCell
                                                        data-align="end"
                                                        className="text-muted-foreground"
                                                    >
                                                        {line.unitCostGross !==
                                                        undefined ? (
                                                            <MoneyValue
                                                                value={
                                                                    line.unitCostGross
                                                                }
                                                                display="exact"
                                                                inheritColor
                                                            />
                                                        ) : (
                                                            "—"
                                                        )}
                                                    </TableCell>
                                                    <TableCell
                                                        data-align="end"
                                                        className="font-medium text-foreground"
                                                    >
                                                        {line.estimatedAmount !==
                                                        undefined ? (
                                                            <MoneyValue
                                                                value={
                                                                    line.estimatedAmount
                                                                }
                                                                display="exact"
                                                                inheritColor
                                                            />
                                                        ) : (
                                                            "—"
                                                        )}
                                                    </TableCell>
                                                </>
                                            ) : null}
                                        </TableRow>
                                    ))}
                                </TableBody>
                                {lineViews.length > 1 ||
                                lineSummary.totalEstimatedAmount ? (
                                    <TableFooter className="border-t-0 bg-transparent [&_td]:bg-surface-sunken [&_td:first-child]:rounded-l-md [&_td:last-child]:rounded-r-md">
                                        <TableRow className="border-b-0 hover:bg-transparent">
                                            <TableCell className="text-xs font-medium text-muted-foreground">
                                                合计（共 {lineViews.length} 项）
                                            </TableCell>
                                            {lineSummary.hasPurchaseQty ? (
                                                <TableCell data-align="end" />
                                            ) : null}
                                            <TableCell data-align="end">
                                                {lineSummary.totalQuantity &&
                                                lineSummary.singleUnit !==
                                                    undefined ? (
                                                    <QuantityValue
                                                        value={
                                                            lineSummary.totalQuantity
                                                        }
                                                        unit={
                                                            lineSummary.singleUnit
                                                        }
                                                        className="font-semibold text-foreground"
                                                    />
                                                ) : (
                                                    <span className="num text-xs text-muted-foreground">
                                                        —
                                                    </span>
                                                )}
                                            </TableCell>
                                            {lineSummary.hasPrice ? (
                                                <>
                                                    <TableCell data-align="end" />
                                                    <TableCell
                                                        data-align="end"
                                                        className="font-semibold text-foreground"
                                                    >
                                                        {lineSummary.totalEstimatedAmount ? (
                                                            <MoneyValue
                                                                value={
                                                                    lineSummary.totalEstimatedAmount
                                                                }
                                                                display="exact"
                                                                inheritColor
                                                            />
                                                        ) : (
                                                            "—"
                                                        )}
                                                    </TableCell>
                                                </>
                                            ) : null}
                                        </TableRow>
                                    </TableFooter>
                                ) : null}
                            </Table>
                        </WorkspaceFactGroup>

                        {(ready || unknown) && !isTaskFinished ? (
                            <section
                                aria-label="供应商收货登记"
                                className="min-w-0 space-y-3 rounded-lg bg-surface-sunken px-4 py-3.5"
                            >
                                <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
                                    <h3 className="text-body-compact font-semibold text-foreground">
                                        供应商收货登记
                                    </h3>
                                    <p className="text-xs text-muted-foreground">
                                        核实上列商品全部签收后提交，系统将生成采购退货单并发起
                                        BPM 审批；审批通过后进入财务处理
                                    </p>
                                </div>
                                <form
                                    id={`${idPrefix}-form`}
                                    className="space-y-3"
                                    onSubmit={(event) => {
                                        event.preventDefault()
                                        void form.handleSubmit()
                                    }}
                                >
                                    <form.Field name="receipt">
                                        {(field) => (
                                            <ReasonTextareaField
                                                id={`${idPrefix}-receipt`}
                                                mode="chars"
                                                max={RECEIPT_MAX_CHARS}
                                                label="供应商收货凭据或核实说明"
                                                required
                                                rows={2}
                                                disabled={
                                                    mutation.isPending ||
                                                    unknown
                                                }
                                                value={field.state.value}
                                                error={
                                                    field.state.meta.isTouched
                                                        ? toFieldErrors(
                                                              field.state.meta
                                                                  .errors,
                                                          )[0]?.message
                                                        : undefined
                                                }
                                                quickPhrases={
                                                    RECEIPT_QUICK_PHRASES
                                                }
                                                textareaClassName="bg-card"
                                                onBlur={field.handleBlur}
                                                onChange={(next) =>
                                                    field.handleChange(next)
                                                }
                                                onCtrlEnterSubmit={() =>
                                                    void form.handleSubmit()
                                                }
                                                placeholder="例如：顺丰签收单号 SF123456，供应商仓库张经理 11/27 确认已收货"
                                            />
                                        )}
                                    </form.Field>
                                    <div className="grid grid-cols-1 gap-3 @sm:grid-cols-2">
                                        <Field>
                                            <FieldLabel
                                                htmlFor={`${idPrefix}-debit-amount`}
                                            >
                                                拟红字应付冲减金额（选填）
                                            </FieldLabel>
                                            <Input
                                                id={`${idPrefix}-debit-amount`}
                                                className="num bg-card text-right"
                                                inputMode="decimal"
                                                disabled={
                                                    mutation.isPending ||
                                                    unknown
                                                }
                                                value={
                                                    debitAmountOverride ??
                                                    (lineSummary.totalEstimatedAmount ||
                                                        "")
                                                }
                                                placeholder="留空按原采购单价自动计算"
                                                onChange={(event) =>
                                                    setDebitAmountOverride(
                                                        event.target.value,
                                                    )
                                                }
                                            />
                                            {lineSummary.totalEstimatedAmount ? (
                                                <FieldDescription className="num">
                                                    参考按采购单价合计：
                                                    {formatCurrencyFixed(
                                                        lineSummary.totalEstimatedAmount,
                                                        {
                                                            maxScale: 2,
                                                            minimumFractionDigits: 2,
                                                            maximumFractionDigits: 2,
                                                        },
                                                    )}
                                                </FieldDescription>
                                            ) : null}
                                        </Field>
                                        <form.Field name="amountAdjustmentReason">
                                            {(field) => (
                                                <ReasonTextareaField
                                                    id={`${idPrefix}-amount-reason`}
                                                    mode="chars"
                                                    max={500}
                                                    label="金额调整说明（微调金额时必填）"
                                                    rows={2}
                                                    disabled={
                                                        mutation.isPending ||
                                                        unknown
                                                    }
                                                    textareaClassName="bg-card"
                                                    value={field.state.value}
                                                    error={
                                                        field.state.meta
                                                            .isTouched
                                                            ? toFieldErrors(
                                                                  field.state
                                                                      .meta
                                                                      .errors,
                                                              )[0]?.message
                                                            : undefined
                                                    }
                                                    onBlur={field.handleBlur}
                                                    onChange={(next) =>
                                                        field.handleChange(next)
                                                    }
                                                    placeholder="如与供应商协商折让，请说明原因"
                                                />
                                            )}
                                        </form.Field>
                                    </div>
                                    {failure?.disposition === "rejected" ? (
                                        <Alert
                                            variant="destructive"
                                            role="alert"
                                        >
                                            <AlertCircleIcon aria-hidden="true" />
                                            <AlertTitle>
                                                收货登记失败
                                            </AlertTitle>
                                            <AlertDescription>
                                                {failure.message}
                                            </AlertDescription>
                                        </Alert>
                                    ) : null}
                                </form>
                            </section>
                        ) : null}
                    </div>
                )}
                <WorkspaceTaskFooter
                    summary={footerSummary}
                    fallback={
                        footerActions ? (
                            <div className="flex w-full flex-wrap items-center justify-between gap-3 border-t border-border/60 py-3">
                                {footerSummary}
                                <div className="ml-auto">{footerActions}</div>
                            </div>
                        ) : null
                    }
                >
                    {footerActions}
                </WorkspaceTaskFooter>
            </WorkspaceProcessingPane>

            {canReadPurchaseOrder && !useRail && narrowPaperOpen ? (
                <WorkspaceDocumentPaperDialog
                    open
                    target={{
                        kind: "purchase_order",
                        objectId: item.businessObjectId,
                        title: purchaseNo || "采购单",
                    }}
                    closeButtonId={`${idPrefix}-paper-close`}
                    onOpenChange={setNarrowPaperOpen}
                />
            ) : null}

            {hasEvidence && !useRail && narrowEvidenceOpen ? (
                <UnifiedMaterialViewer
                    mode="dialog"
                    open
                    onOpenChange={setNarrowEvidenceOpen}
                    files={evidenceFiles}
                    activeFileId={activeEvidenceId ?? evidenceFiles[0]?.id}
                    onActiveFileChange={setActiveEvidenceId}
                    idPrefix={`${idPrefix}-evidence-viewer`}
                />
            ) : null}
            <SalesReturnProcurementReturnDialog
                target={procurementReturnOpen ? (row ?? null) : null}
                idPrefix={`${idPrefix}-procurement-return-dialog`}
                onClose={() => setProcurementReturnOpen(false)}
                onSucceeded={() => {
                    clearStoredDraft(item.workItemId)
                    setReturnedToSales(true)
                    void Promise.all([
                        taskDetail.refetch(),
                        caseId && canReadSalesReturnCase
                            ? salesReturn.refetch()
                            : undefined,
                    ])
                    onTaskCompleted?.(item.workItemId)
                }}
            />
        </div>
    )
}
