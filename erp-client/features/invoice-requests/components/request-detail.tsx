"use client"

import Link from "next/link"
import { useEffect, useMemo, useRef, useState } from "react"
import { useQuery } from "@tanstack/react-query"
import { format } from "date-fns"
import { ArrowLeftIcon, ArrowUpRightIcon, ExternalLinkIcon } from "lucide-react"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailWorkspaceBody,
    DetailWorkspaceChrome,
    DetailWorkspaceMeta,
    DetailWorkspaceMetricItem,
    DetailWorkspaceMetrics,
    DetailWorkspacePage,
    DetailWorkspaceSection,
    DetailWorkspaceSkeleton,
    FormalActionConfirmDialog,
    MoneyValue,
    RateValue,
    ReasonTextareaField,
    detailWorkspaceStyles,
    type DetailWorkspaceBackLink,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
    Dialog,
    DialogBody,
    DialogContent,
    DialogHeader,
    DialogTitle,
} from "@/components/ui/dialog"
import type { StatusTone } from "@/components/ui/status-badge"
import { toast } from "@/components/ui/toast"
import { ApprovalReadonly } from "@/features/approval-workflow/components/approval-readonly"
import { ApprovalWithdrawDialog } from "@/features/approval-workflow/components/approval-withdraw-dialog"
import {
    ReworkRejectionEcho,
    rejectionContextFromApprovalView,
} from "@/features/approval-workflow/components/rework-rejection-echo"
import {
    mapDocumentApprovalViewDto,
    type DocumentApprovalView,
} from "@/features/approval-workflow/types"
import { useAccountProfileQuery } from "@/features/auth/hooks/queries"
import { personDirectoryLabel } from "@/features/entity-selectors/api/person-directory"
import { usePersonDirectorySelected } from "@/features/entity-selectors/hooks/person-directory"
import { apiGet, type Page } from "@/lib/api"
import { getErrorMessage, isNotFoundError } from "@/lib/api/errors"
import { displayName } from "@/lib/display-name"
import {
    clampZeroFixed,
    compareDecimal,
    divideFixed,
    minFixed,
    multiplyFixed,
    subtractFixed,
} from "@/lib/fixed-decimal"
import {
    FormalCommandKeyLedger,
    isCommandOutcomeUnknown,
} from "@/lib/formal-command"
import { hasPermission } from "@/lib/permissions"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { cn } from "@/lib/utils"
import { utf8ByteLength } from "@/lib/validation/reason-length"
import { buildWorkspaceDetailHref } from "@/lib/workspace-detail-href"
import { WORKSPACE_QUEUE_ROUTES } from "@/lib/workspace-queue-routes"

import { requestStatusLabels, type InvoiceRequest } from "../api"
import {
    useInvoiceRequest,
    useInvoiceRequestAmounts,
    useInvoiceRequestCommands,
    useInvoiceRequestPermissions,
} from "../hooks/queries"
import { invoiceLinesTotal } from "../line-amounts"
import { InvoiceRequestDetailSidebar } from "./request-detail-sidebar"
import {
    InvoiceRequestInfoFacts,
    InvoiceRequestLinesTable,
    invoiceLinesMismatch,
    resolveInvoiceRequestLines,
} from "./request-details"
import {
    InvoiceRequestIssuedInvoices,
    type LinkedSalesReturnSummary,
} from "./request-issued-invoices"

const LINKED_RETURN_STATUS_LABELS: Record<string, string> = {
    pending_warehouse_acceptance: "待仓储验收",
    processing: "售后处理中",
    pending_procurement: "待采购确认",
    pending_finance: "待财务款票",
    completed: "已结案",
}

export type InvoiceRequestDetailPresentation =
    | "workspace"
    | "embedded"
    | "dialog"
    | "inline"

const requestStatusTones: Record<InvoiceRequest["status"], StatusTone> = {
    draft: "neutral",
    rejected: "destructive",
    in_approval: "warning",
    approved: "info",
    completed: "success",
    closed: "neutral",
}

const remainingGuidance: Record<InvoiceRequest["status"], string> = {
    draft: "草稿 · 提交审批后占用额度",
    rejected: "已驳回 · 修改后可重新提交",
    in_approval: "审批通过后由财务开票",
    approved: "已批准 · 待财务登记开票",
    completed: "申请额度已全部开票完成",
    closed: "申请已关闭 · 未开票额度已释放",
}

function textOrDash(value?: string | null): string {
    const text = value?.trim()
    return text ? text : "—"
}

function formatCreatedAt(seconds: number): string | null {
    if (!Number.isFinite(seconds) || seconds <= 0) return null
    return format(new Date(seconds * 1000), "yyyy-MM-dd HH:mm")
}

function safeRemaining(amount: string, invoiced: string): string {
    if (
        !/^-?\d+(?:\.\d{1,2})?$/.test(amount) ||
        !/^-?\d+(?:\.\d{1,2})?$/.test(invoiced)
    ) {
        return amount
    }
    return subtractFixed(amount, invoiced, { maxScale: 2, outputScale: 2 })
}

function computeInvoicedProgress(invoiced: string, total: string) {
    try {
        if (compareDecimal(total, "0", 2) <= 0) {
            return { ratio: "0", rate: "0.0", isPartial: false, isFull: false }
        }
        const bounded = clampZeroFixed(invoiced, {
            maxScale: 2,
            outputScale: 2,
        })
        const rawRatio = divideFixed(bounded, total, {
            numeratorMaxScale: 2,
            denominatorMaxScale: 2,
            outputScale: 4,
        })
        const ratio = minFixed(rawRatio, "1", {
            maxScale: 4,
            outputScale: 4,
        })
        const rate = multiplyFixed(ratio, "100", {
            leftMaxScale: 4,
            rightMaxScale: 0,
            outputScale: 1,
        })
        const isFull = compareDecimal(ratio, "1", 4) >= 0
        const isPartial = !isFull && compareDecimal(bounded, "0", 2) > 0
        return { ratio, rate, isPartial, isFull }
    } catch {
        return { ratio: "0", rate: "0.0", isPartial: false, isFull: false }
    }
}

function resolvePersonName(
    inlineName: string | null | undefined,
    userId: string | null | undefined,
    directoryMap: ReadonlyMap<string, string>,
): string | undefined {
    const direct = displayName(inlineName)
    if (direct) return direct
    if (!userId) return undefined
    return displayName(directoryMap.get(userId))
}

/** 范围详情没有嵌套 data；缺字段时展示占位，禁止对 undefined 取属性。 */
function requestFacts(
    request: InvoiceRequest & {
        amount?: string
        applicant_user_id?: string
    },
) {
    const data = request.data
    const amount = data?.amount || request.amount || "0.00"
    const invoiced = request.invoiced_amount || "0.00"
    const rawClosedAmount =
        request.closed_amount ?? request.closedAmount ?? "0.00"
    const rawRemaining = safeRemaining(amount, invoiced)
    const closedAmount =
        request.status === "closed" &&
        compareDecimal(rawClosedAmount, "0", 2) <= 0
            ? clampZeroFixed(rawRemaining, { maxScale: 2, outputScale: 2 })
            : rawClosedAmount
    const closeReason = (
        request.close_reason ??
        request.closeReason ??
        ""
    ).trim()
    const approvalSource = request.approval
    let approval: DocumentApprovalView | undefined
    if (
        approvalSource &&
        (!approvalSource.definition ||
            Array.isArray(approvalSource.definition.nodes)) &&
        (approvalSource.recent_history == null ||
            Array.isArray(approvalSource.recent_history))
    ) {
        approval = mapDocumentApprovalViewDto({
            ...approvalSource,
            recent_history: approvalSource.recent_history ?? [],
            allowed_actions: approvalSource.allowed_actions ?? [],
        })
    }
    return {
        amount,
        invoiced,
        closedAmount,
        closeReason,
        remaining: request.status === "closed" ? "0.00" : rawRemaining,
        title: textOrDash(data?.invoice_title),
        applicantId: request.created_by || request.applicant_user_id || "",
        approval,
    }
}

/**
 * 单据详情呈现批准与执行的独立进度：
 * - `workspace`：独立详情页壳（`DetailWorkspacePage` + 吸顶 `DetailWorkspaceChrome` + 恒定双栏）；
 * - `embedded`（含兼容值 `inline`）：内嵌于客户往来等父页子面板，不重复渲染页壳与吸顶头部；
 * - `dialog`：销售单内紧凑弹窗。
 */
export function InvoiceRequestDetail({
    id,
    onBack,
    onEdit,
    presentation = "workspace",
    currentSalesOrderId,
    backLabel = "返回申请列表",
    backVisibility = "standalone-only",
}: {
    id: string
    onBack: () => void
    onEdit: (request: InvoiceRequest) => void
    presentation?: InvoiceRequestDetailPresentation
    currentSalesOrderId?: string
    backLabel?: string
    backVisibility?: DetailWorkspaceBackLink["visibility"]
}) {
    const normalizedMode: "workspace" | "embedded" | "dialog" =
        presentation === "inline" ? "embedded" : presentation
    const [closeBlocked, setCloseBlocked] = useState(false)
    const content = (
        <InvoiceRequestDetailBody
            id={id}
            onBack={onBack}
            onEdit={onEdit}
            mode={normalizedMode}
            currentSalesOrderId={currentSalesOrderId}
            backLabel={backLabel}
            backVisibility={backVisibility}
            onCloseBlockedChange={setCloseBlocked}
        />
    )
    if (normalizedMode !== "dialog") return content
    return (
        <Dialog
            open
            onOpenChange={(open) => !open && !closeBlocked && onBack()}
        >
            <DialogContent
                id="invoice-request-detail-dialog"
                closeButtonId="invoice-request-detail-dialog-close"
                showCloseButton={!closeBlocked}
                size="xl"
                scroll="body"
            >
                <DialogHeader>
                    <DialogTitle>开票申请详情</DialogTitle>
                </DialogHeader>
                <DialogBody>{content}</DialogBody>
            </DialogContent>
        </Dialog>
    )
}

function InvoiceRequestDetailBody({
    id,
    onBack,
    onEdit,
    mode,
    currentSalesOrderId,
    backLabel,
    backVisibility,
    onCloseBlockedChange,
}: {
    id: string
    onBack: () => void
    onEdit: (request: InvoiceRequest) => void
    mode: "workspace" | "embedded" | "dialog"
    currentSalesOrderId?: string
    backLabel: string
    backVisibility: DetailWorkspaceBackLink["visibility"]
    onCloseBlockedChange: (blocked: boolean) => void
}) {
    const query = useInvoiceRequest(id)
    const permissions = useInvoiceRequestPermissions()
    const profile = useAccountProfileQuery().data
    const [cancelOpen, setCancelOpen] = useState(false)
    const [closeOpen, setCloseOpen] = useState(false)
    const [reviseRejected, setReviseRejected] = useState(false)
    const request = query.data
    const isWorkspace = mode === "workspace"
    const isEmbedded = mode === "embedded"

    const canReadPeople = hasPermission(
        profile?.permissions,
        "business_person:list",
    )
    const missingPersonIds = useMemo(() => {
        if (!request) return []
        const ids = new Set<string>()
        const applicantId =
            request.created_by || request.applicant_user_id || ""
        if (applicantId && !displayName(request.created_by_name)) {
            ids.add(applicantId)
        }
        if (request.handler_user_id) {
            ids.add(request.handler_user_id)
        }
        if (request.sales_owner_user_id) {
            ids.add(request.sales_owner_user_id)
        }
        return [...ids]
    }, [request])

    const selectedPeople = usePersonDirectorySelected(
        "business",
        missingPersonIds,
        canReadPeople && missingPersonIds.length > 0,
    )
    const resolvedPeople = useMemo(() => {
        const map = new Map<string, string>()
        if (selectedPeople.isSuccess && selectedPeople.data) {
            for (const item of selectedPeople.data.items) {
                const label = item.name.trim() || personDirectoryLabel(item)
                if (label) map.set(item.id, label)
            }
        }
        return map
    }, [selectedPeople.data, selectedPeople.isSuccess])

    const canShowAmounts = Boolean(
        isWorkspace &&
        permissions.canRead &&
        request?.receivable_account_id &&
        !request.permission_limited,
    )
    const amountsQuery = useInvoiceRequestAmounts(
        request?.receivable_account_id,
        canShowAmounts,
    )
    const canListSalesReturns = hasPermission(
        profile?.permissions,
        "sales_return_case:list",
    )
    const linkedReturnsQuery = useQuery({
        queryKey: [
            ...queryKeyRoots.salesReturnCases,
            "invoice-request-link",
            request?.sales_order_id ?? "",
        ],
        queryFn: () =>
            apiGet<Page<{ id: string; return_no: string; status: string }>>(
                "/admin/sales-return-cases",
                {
                    sales_order_id: request?.sales_order_id,
                    page: 1,
                    page_size: 20,
                    sort_by: "created_at",
                    sort_dir: "desc",
                },
            ),
        enabled: Boolean(request?.sales_order_id && canListSalesReturns),
        staleTime: 30_000,
    })
    const linkedSalesReturns = useMemo<LinkedSalesReturnSummary[]>(
        () =>
            (linkedReturnsQuery.data?.items ?? [])
                .filter((entry) => entry.status !== "voided")
                .map((entry) => ({
                    id: entry.id,
                    returnNo: entry.return_no,
                    statusLabel:
                        LINKED_RETURN_STATUS_LABELS[entry.status] ??
                        entry.status,
                })),
        [linkedReturnsQuery.data?.items],
    )

    if (query.isPending) {
        if (isWorkspace) {
            return (
                <DetailWorkspaceSkeleton
                    title="开票申请详情"
                    description="正在读取申请金额、开票资料与审批进度…"
                    summary
                    sidebar
                />
            )
        }
        return (
            <div className="space-y-4 py-4" aria-busy="true">
                {isEmbedded ? (
                    <Button
                        id="invoice-request-detail-back"
                        type="button"
                        variant="ghost"
                        size="sm"
                        className={detailWorkspaceStyles.quietButton}
                        onClick={onBack}
                    >
                        <ArrowLeftIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {backLabel}
                    </Button>
                ) : null}
                <div className="h-16 animate-pulse rounded-lg bg-muted" />
                <div className="h-44 animate-pulse rounded-lg bg-muted" />
            </div>
        )
    }

    if (query.isError || !request) {
        const notFound = isNotFoundError(query.error)
        const failure = notFound ? (
            <BusinessEmptyState
                kind="no-data"
                title="未找到该开票申请"
                description="申请单可能已删除或编号不存在，请返回申请列表核对。"
                action={
                    <Button
                        id="invoice-request-detail-not-found-back"
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={onBack}
                    >
                        {backLabel}
                    </Button>
                }
            />
        ) : (
            <BusinessFailureState
                idPrefix="invoice-request-detail"
                error={query.error}
                title="申请读取失败"
                action={
                    <Button
                        id="invoice-request-detail-retry"
                        type="button"
                        variant="outline"
                        size="sm"
                        onClick={() => void query.refetch()}
                    >
                        重试
                    </Button>
                }
            />
        )

        if (isWorkspace) {
            return (
                <DetailWorkspacePage>
                    <DetailWorkspaceChrome
                        title="开票申请详情"
                        back={{
                            id: "invoice-request-detail-back",
                            label: backLabel,
                            visibility: backVisibility,
                            onClick: onBack,
                        }}
                    />
                    <DetailWorkspaceBody>
                        <div
                            role={notFound ? undefined : "alert"}
                            className="mx-auto w-full max-w-3xl py-8"
                        >
                            {failure}
                        </div>
                    </DetailWorkspaceBody>
                </DetailWorkspacePage>
            )
        }

        return (
            <div className="space-y-4 py-2">
                {isEmbedded ? (
                    <Button
                        id="invoice-request-detail-back"
                        type="button"
                        variant="ghost"
                        size="sm"
                        className={detailWorkspaceStyles.quietButton}
                        onClick={onBack}
                    >
                        <ArrowLeftIcon
                            data-icon="inline-start"
                            aria-hidden="true"
                        />
                        {backLabel}
                    </Button>
                ) : null}
                <div role={notFound ? undefined : "alert"}>{failure}</div>
            </div>
        )
    }

    const facts = requestFacts(request)
    const status = {
        label: requestStatusLabels[request.status] ?? "审批中",
        tone: requestStatusTones[request.status] ?? ("warning" as const),
    }
    const createdAtLabel = formatCreatedAt(request.created_at)
    const lines = resolveInvoiceRequestLines(request.data)
    const linesTotal = lines.length ? invoiceLinesTotal(lines) : null
    const hasAmountMismatch = invoiceLinesMismatch(linesTotal, facts.amount)
    const progress = computeInvoicedProgress(facts.invoiced, facts.amount)

    const applicantName = resolvePersonName(
        request.created_by_name,
        facts.applicantId,
        resolvedPeople,
    )
    const handlerName = resolvePersonName(
        undefined,
        request.handler_user_id,
        resolvedPeople,
    )
    const salesOwnerName = resolvePersonName(
        undefined,
        request.sales_owner_user_id,
        resolvedPeople,
    )

    const canViewSalesOrder = Boolean(
        permissions.canReadSalesOrder &&
        request.sales_order_id &&
        request.sales_order_id !== currentSalesOrderId,
    )
    const salesOrderHref = canViewSalesOrder
        ? `/sales/orders/${encodeURIComponent(request.sales_order_id)}?section=invoice`
        : undefined
    const canOpenTask = Boolean(
        request.work_item_id &&
        (request.status === "approved" ||
            request.status === "completed" ||
            request.status === "closed") &&
        hasPermission(profile?.permissions, "work_item:detail"),
    )
    const taskHref =
        canOpenTask && request.work_item_id
            ? buildWorkspaceDetailHref(
                  "tasks",
                  request.work_item_id,
                  request.status === "completed" || request.status === "closed"
                      ? { returnTo: WORKSPACE_QUEUE_ROUTES.history.href }
                      : undefined,
              )
            : undefined
    const canCancelRequest = Boolean(
        facts.applicantId === permissions.userId &&
        request.version > 0 &&
        request.status === "in_approval" &&
        permissions.canCancel,
    )
    const canCloseRequest = Boolean(
        request.status === "approved" &&
        request.version > 0 &&
        (request.can_close ?? request.canClose) === true,
    )
    const canEditRequest = Boolean(
        request.created_by === permissions.userId &&
        (request.status === "draft" || request.status === "rejected") &&
        permissions.canSubmit,
    )
    const isRejectedInApproval = Boolean(
        facts.approval?.instance?.latestRejection,
    )
    const rejectionEcho =
        request.status === "rejected"
            ? rejectionContextFromApprovalView(facts.approval)
            : undefined
    const hasIssuedInvoices =
        request.status === "completed" || progress.isFull || progress.isPartial
    const prioritizeIssuedInvoices = request.status === "completed"
    const canOpenInvoiceDetail = hasPermission(
        profile?.permissions,
        "invoice:detail",
    )

    const taskIsPrimary = Boolean(
        taskHref && request.status === "approved" && !canEditRequest,
    )

    const secondaryActionButtons = (
        <>
            {salesOrderHref ? (
                <Button
                    id="invoice-request-source"
                    variant={isWorkspace || isEmbedded ? "ghost" : "outline"}
                    size="sm"
                    className={
                        isWorkspace || isEmbedded
                            ? detailWorkspaceStyles.quietButton
                            : undefined
                    }
                    render={<Link href={salesOrderHref} />}
                >
                    查看销售单
                    <ExternalLinkIcon
                        data-icon="inline-end"
                        aria-hidden="true"
                    />
                </Button>
            ) : null}
            {taskHref && !taskIsPrimary ? (
                <Button
                    id="invoice-request-open-task"
                    variant={isWorkspace || isEmbedded ? "ghost" : "outline"}
                    size="sm"
                    className={
                        isWorkspace || isEmbedded
                            ? detailWorkspaceStyles.subtleButton
                            : undefined
                    }
                    render={<Link href={taskHref} />}
                >
                    查看开票任务
                    <ArrowUpRightIcon
                        data-icon="inline-end"
                        aria-hidden="true"
                    />
                </Button>
            ) : null}
            {canCancelRequest ? (
                <Button
                    id="invoice-request-cancel"
                    type="button"
                    variant={isWorkspace || isEmbedded ? "ghost" : "outline"}
                    size="sm"
                    className={
                        isWorkspace || isEmbedded
                            ? detailWorkspaceStyles.quietDangerButton
                            : undefined
                    }
                    onClick={() => {
                        setReviseRejected(isRejectedInApproval)
                        setCancelOpen(true)
                    }}
                >
                    {isRejectedInApproval ? "修改原单" : "撤回申请"}
                </Button>
            ) : null}
            {canCloseRequest ? (
                <Button
                    id="invoice-request-close"
                    type="button"
                    variant={isWorkspace || isEmbedded ? "ghost" : "outline"}
                    size="sm"
                    className={
                        isWorkspace || isEmbedded
                            ? detailWorkspaceStyles.quietDangerButton
                            : undefined
                    }
                    onClick={() => setCloseOpen(true)}
                >
                    关闭开票申请
                </Button>
            ) : null}
        </>
    )

    const primaryActionButton = canEditRequest ? (
        <Button
            id="invoice-request-edit"
            type="button"
            size="sm"
            className="px-3.5"
            onClick={() => onEdit(request)}
        >
            修改并重新提交
        </Button>
    ) : taskHref && taskIsPrimary ? (
        <Button
            id="invoice-request-open-task"
            size="sm"
            className="px-3.5"
            render={<Link href={taskHref} />}
        >
            查看开票任务
            <ArrowUpRightIcon data-icon="inline-end" aria-hidden="true" />
        </Button>
    ) : undefined

    const salesOrderMetaNode = salesOrderHref ? (
        <span key="order" className="num">
            销售单{" "}
            <Link
                id="invoice-request-meta-sales-order"
                href={salesOrderHref}
                className="font-medium text-foreground underline-offset-4 hover:text-primary hover:underline"
            >
                {request.sales_order_no || "—"}
            </Link>
        </span>
    ) : (
        <span key="order" className="num">
            销售单 {request.sales_order_no || "—"}
        </span>
    )

    const metaItems = [
        salesOrderMetaNode,
        applicantName ? (
            <span key="applicant">
                申请人{" "}
                <span className="font-medium text-foreground">
                    {applicantName}
                </span>
            </span>
        ) : null,
        createdAtLabel ? (
            <span key="created-at" className="num">
                申请于 {createdAtLabel}
            </span>
        ) : null,
    ]

    const metrics = (
        <DetailWorkspaceMetrics
            columns={3}
            variant="bar"
            ariaLabel="开票申请详情金额摘要"
        >
            <DetailWorkspaceMetricItem
                emphasis="primary"
                label={
                    <>
                        <span>申请金额</span>
                        <span className="text-tiny text-muted-foreground/80">
                            含税
                        </span>
                    </>
                }
                value={
                    <MoneyValue
                        value={facts.amount}
                        display="exact"
                        emphasis="strong"
                    />
                }
                detail={
                    <>
                        <span className="num">
                            {lines.length > 0
                                ? `共 ${lines.length} 项开票明细`
                                : "按整单申请金额登记"}
                        </span>
                        {hasAmountMismatch ? (
                            <span className="font-medium text-warning-soft-foreground">
                                · 明细合计存在差异
                            </span>
                        ) : null}
                    </>
                }
            />
            <DetailWorkspaceMetricItem
                label={
                    <>
                        <span>已开票</span>
                        <span className="num text-tiny font-medium text-muted-foreground">
                            <RateValue
                                value={progress.rate}
                                precision={1}
                                className="text-muted-foreground"
                            />
                        </span>
                    </>
                }
                value={
                    <MoneyValue
                        value={facts.invoiced}
                        display="exact"
                        emphasis="strong"
                    />
                }
                detail={
                    <div className="flex w-full max-w-48 items-center gap-2">
                        <div
                            aria-hidden="true"
                            className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted"
                        >
                            <div
                                className={cn(
                                    "h-full rounded-full transition-all",
                                    progress.isFull
                                        ? "bg-success"
                                        : "bg-primary",
                                )}
                                style={{
                                    width: `calc(${progress.ratio} * 100%)`,
                                }}
                            />
                        </div>
                        <span className="shrink-0">
                            {progress.isFull
                                ? "已全部开具"
                                : progress.isPartial
                                  ? "部分开票"
                                  : "暂未开票"}
                        </span>
                    </div>
                }
            />
            <DetailWorkspaceMetricItem
                label={
                    request.status === "closed" ? "已关闭释放" : "本次尚未开票"
                }
                value={
                    <MoneyValue
                        value={
                            request.status === "closed"
                                ? facts.closedAmount
                                : facts.remaining
                        }
                        display="exact"
                        emphasis="strong"
                        inheritColor={
                            request.status === "completed" ||
                            request.status === "closed"
                        }
                        className={
                            request.status === "completed" ||
                            request.status === "closed"
                                ? "text-muted-foreground"
                                : undefined
                        }
                    />
                }
                detail={remainingGuidance[request.status]}
            />
        </DetailWorkspaceMetrics>
    )

    const closedNotice =
        request.status === "closed" ? (
            <Alert variant="info" role="status">
                <AlertTitle>开票申请已关闭</AlertTitle>
                <AlertDescription className="space-y-1">
                    <p>
                        已关闭释放额度{" "}
                        <MoneyValue
                            value={facts.closedAmount}
                            display="exact"
                        />
                        ，已开票记录继续保留。
                    </p>
                    {facts.closeReason ? (
                        <p className="wrap-anywhere">
                            关闭原因：{facts.closeReason}
                        </p>
                    ) : null}
                </AlertDescription>
            </Alert>
        ) : null

    const closeDialog = canCloseRequest ? (
        <CloseRequestDialog
            open={closeOpen}
            onOpenChange={setCloseOpen}
            request={request}
            status={status}
            remainingAmount={facts.remaining}
            onCloseBlockedChange={onCloseBlockedChange}
            onDone={async () => {
                toast.add({
                    type: "success",
                    title: "开票申请已关闭",
                    description: "剩余未开票额度已释放。",
                })
                await query.refetch()
            }}
        />
    ) : null

    const cancelDialog = canCancelRequest ? (
        <CancelRequestDialog
            open={cancelOpen}
            onOpenChange={setCancelOpen}
            request={request}
            status={status}
            reviseRejected={reviseRejected}
            onCloseBlockedChange={onCloseBlockedChange}
            onDone={async () => {
                toast.add({
                    type: "success",
                    title: reviseRejected
                        ? "已撤回申请，请修改后重新提交"
                        : "开票申请已撤回",
                })
                const refreshed = await query.refetch()
                if (reviseRejected && refreshed.data?.status === "draft") {
                    onEdit(refreshed.data)
                }
            }}
        />
    ) : null

    if (mode === "dialog") {
        return (
            <>
                <section className="space-y-5" aria-label="开票申请详情">
                    <div className="space-y-1">
                        <div className="flex flex-wrap items-center gap-2">
                            <h2 className="num break-all text-section-title font-semibold tracking-tight">
                                {facts.title !== "—"
                                    ? facts.title
                                    : request.request_no || "开票申请"}
                            </h2>
                            <BusinessStatusBadge
                                context="detail"
                                label={status.label}
                                tone={status.tone}
                            />
                        </div>
                        <DetailWorkspaceMeta
                            items={[
                                facts.title !== "—" && request.request_no ? (
                                    <span key="req-no" className="num">
                                        申请单号 {request.request_no}
                                    </span>
                                ) : null,
                                request.version > 0 ? (
                                    <span key="version" className="num">
                                        版本 {request.version}
                                    </span>
                                ) : null,
                                ...metaItems,
                            ]}
                        />
                    </div>
                    <div className="border-y border-border/60">{metrics}</div>
                    {closedNotice}
                    <ReworkRejectionEcho rejection={rejectionEcho} />
                    <div className="space-y-5">
                        {hasIssuedInvoices && prioritizeIssuedInvoices ? (
                            <InvoiceRequestIssuedInvoices
                                requestId={request.id}
                                enabled={permissions.canReadDetail}
                                idPrefix={`invoice-request-dialog-${id}-issued`}
                                canOpenInvoiceDetail={canOpenInvoiceDetail}
                                linkedSalesReturns={linkedSalesReturns}
                                variant="embedded"
                            />
                        ) : null}
                        <InvoiceRequestInfoFacts
                            data={request.data}
                            idPrefix={`invoice-request-dialog-${id}`}
                        />
                        <InvoiceRequestLinesTable
                            data={request.data}
                            showHeader
                            idPrefix={`invoice-request-dialog-${id}-lines`}
                            declaredAmount={facts.amount}
                        />
                        {hasIssuedInvoices && !prioritizeIssuedInvoices ? (
                            <InvoiceRequestIssuedInvoices
                                requestId={request.id}
                                enabled={permissions.canReadDetail}
                                idPrefix={`invoice-request-dialog-${id}-issued`}
                                canOpenInvoiceDetail={canOpenInvoiceDetail}
                                linkedSalesReturns={linkedSalesReturns}
                                variant="embedded"
                                className="border-t border-border/60 pt-5"
                            />
                        ) : null}
                    </div>
                    {facts.approval ? (
                        <ApprovalReadonly
                            id={`invoice-request-${id}-approval`}
                            approval={facts.approval}
                        />
                    ) : null}
                    {salesOrderHref ||
                    taskHref ||
                    canCancelRequest ||
                    canCloseRequest ||
                    canEditRequest ? (
                        <div className="flex flex-wrap justify-end gap-2 border-t border-border/60 pt-4">
                            {secondaryActionButtons}
                            {primaryActionButton}
                        </div>
                    ) : null}
                </section>
                {cancelDialog}
                {closeDialog}
            </>
        )
    }

    if (isEmbedded) {
        return (
            <>
                <section className="space-y-5" aria-label="开票申请详情">
                    <div className="space-y-2 border-b border-border/60 pb-4">
                        <Button
                            id="invoice-request-detail-back"
                            type="button"
                            variant="ghost"
                            size="xs"
                            className="-ml-2 text-muted-foreground hover:text-foreground"
                            onClick={onBack}
                        >
                            <ArrowLeftIcon
                                data-icon="inline-start"
                                aria-hidden="true"
                            />
                            {backLabel}
                        </Button>
                        <div className="flex flex-wrap items-start justify-between gap-3">
                            <div className="min-w-0 space-y-1">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h2 className="wrap-anywhere text-section-title font-semibold tracking-tight text-foreground">
                                        {facts.title !== "—"
                                            ? facts.title
                                            : request.request_no || "开票申请"}
                                    </h2>
                                    <BusinessStatusBadge
                                        context="detail"
                                        label={status.label}
                                        tone={status.tone}
                                    />
                                </div>
                                <DetailWorkspaceMeta
                                    items={[
                                        facts.title !== "—" &&
                                        request.request_no ? (
                                            <span key="req-no" className="num">
                                                申请单号 {request.request_no}
                                            </span>
                                        ) : null,
                                        request.version > 0 ? (
                                            <span key="version" className="num">
                                                版本 {request.version}
                                            </span>
                                        ) : null,
                                        ...metaItems,
                                    ]}
                                />
                            </div>
                            <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                {secondaryActionButtons}
                                {primaryActionButton}
                            </div>
                        </div>
                    </div>
                    <div className="border-b border-border/60">{metrics}</div>
                    {closedNotice}
                    <ReworkRejectionEcho rejection={rejectionEcho} />
                    <div className="grid items-start gap-8 lg:grid-cols-[minmax(0,1fr)_300px]">
                        <div className="min-w-0 space-y-6">
                            {hasIssuedInvoices && prioritizeIssuedInvoices ? (
                                <InvoiceRequestIssuedInvoices
                                    requestId={request.id}
                                    enabled={permissions.canReadDetail}
                                    idPrefix={`invoice-request-embedded-${id}-issued`}
                                    canOpenInvoiceDetail={canOpenInvoiceDetail}
                                    linkedSalesReturns={linkedSalesReturns}
                                    variant="embedded"
                                />
                            ) : null}
                            <div
                                className={cn(
                                    "space-y-3",
                                    hasIssuedInvoices &&
                                        prioritizeIssuedInvoices &&
                                        "border-t border-border/60 pt-5",
                                )}
                            >
                                <h3 className="text-section-title font-semibold tracking-tight text-foreground">
                                    开票资料
                                </h3>
                                <InvoiceRequestInfoFacts
                                    data={request.data}
                                    idPrefix={`invoice-request-embedded-${id}`}
                                />
                            </div>
                            <div className="space-y-3 border-t border-border/60 pt-5">
                                <div className="flex flex-wrap items-center justify-between gap-2">
                                    <div className="flex items-center gap-2">
                                        <h3 className="text-section-title font-semibold tracking-tight text-foreground">
                                            开票明细
                                        </h3>
                                        {lines.length ? (
                                            <span className="num rounded-md bg-muted px-2 py-0.5 text-xs text-muted-foreground">
                                                共 {lines.length} 行
                                            </span>
                                        ) : null}
                                    </div>
                                    {hasAmountMismatch ? (
                                        <span className="text-xs font-medium text-warning-soft-foreground">
                                            明细合计与申请金额不一致，请核对
                                        </span>
                                    ) : null}
                                </div>
                                <InvoiceRequestLinesTable
                                    data={request.data}
                                    idPrefix={`invoice-request-embedded-${id}-lines`}
                                    declaredAmount={facts.amount}
                                />
                            </div>
                            {hasIssuedInvoices && !prioritizeIssuedInvoices ? (
                                <InvoiceRequestIssuedInvoices
                                    requestId={request.id}
                                    enabled={permissions.canReadDetail}
                                    idPrefix={`invoice-request-embedded-${id}-issued`}
                                    canOpenInvoiceDetail={canOpenInvoiceDetail}
                                    linkedSalesReturns={linkedSalesReturns}
                                    variant="embedded"
                                    className="border-t border-border/60 pt-5"
                                />
                            ) : null}
                        </div>
                        <aside
                            aria-label="办理与审批进度"
                            className="min-w-0 border-t border-border/60 pt-5 lg:border-t-0 lg:border-l lg:pt-0 lg:pl-6"
                        >
                            <InvoiceRequestDetailSidebar
                                request={request}
                                status={status}
                                approval={facts.approval}
                                createdAtLabel={createdAtLabel}
                                applicantName={applicantName}
                                handlerName={handlerName}
                                salesOwnerName={salesOwnerName}
                                salesOrderHref={salesOrderHref}
                                linkedSalesReturns={linkedSalesReturns}
                                taskHref={taskHref}
                                invoicedAmount={facts.invoiced}
                                showAmounts={false}
                                amounts={undefined}
                                amountsLoading={false}
                                amountsError={false}
                                onRetryAmounts={() => undefined}
                            />
                        </aside>
                    </div>
                </section>
                {cancelDialog}
                {closeDialog}
            </>
        )
    }

    const hasInvoiceTitle = facts.title !== "—"

    return (
        <>
            <DetailWorkspacePage aria-label="开票申请详情">
                <DetailWorkspaceChrome
                    back={{
                        id: "invoice-request-detail-back",
                        label: backLabel,
                        visibility: backVisibility,
                        onClick: onBack,
                    }}
                    title={
                        hasInvoiceTitle
                            ? facts.title
                            : request.request_no || "开票申请"
                    }
                    headingProps={
                        hasInvoiceTitle ? undefined : { className: "num" }
                    }
                    documentNumber={
                        hasInvoiceTitle && request.request_no
                            ? request.request_no
                            : undefined
                    }
                    numberLabel="申请单号"
                    version={request.version > 0 ? request.version : undefined}
                    primaryStatus={status}
                    meta={<DetailWorkspaceMeta items={metaItems} />}
                    secondaryActions={secondaryActionButtons}
                    primaryAction={primaryActionButton}
                />
                <DetailWorkspaceBody
                    alerts={
                        <>
                            {closedNotice}
                            <ReworkRejectionEcho rejection={rejectionEcho} />
                        </>
                    }
                    summary={metrics}
                    sidebarTone="subtle"
                    sidebarLabel="办理与审批进度"
                    sidebar={
                        <InvoiceRequestDetailSidebar
                            request={request}
                            status={status}
                            approval={facts.approval}
                            createdAtLabel={createdAtLabel}
                            applicantName={applicantName}
                            handlerName={handlerName}
                            salesOwnerName={salesOwnerName}
                            salesOrderHref={salesOrderHref}
                            linkedSalesReturns={linkedSalesReturns}
                            taskHref={taskHref}
                            invoicedAmount={facts.invoiced}
                            showAmounts={canShowAmounts}
                            amounts={amountsQuery.data}
                            amountsLoading={amountsQuery.isPending}
                            amountsError={amountsQuery.isError}
                            onRetryAmounts={() => void amountsQuery.refetch()}
                        />
                    }
                >
                    {hasIssuedInvoices && prioritizeIssuedInvoices ? (
                        <InvoiceRequestIssuedInvoices
                            requestId={request.id}
                            enabled={permissions.canReadDetail}
                            idPrefix="invoice-request-detail-issued"
                            canOpenInvoiceDetail={canOpenInvoiceDetail}
                            linkedSalesReturns={linkedSalesReturns}
                            variant="section"
                        />
                    ) : null}
                    <DetailWorkspaceSection title="开票资料" width="form">
                        <InvoiceRequestInfoFacts
                            data={request.data}
                            idPrefix="invoice-request-detail"
                        />
                    </DetailWorkspaceSection>
                    <DetailWorkspaceSection
                        title="开票明细"
                        width="full"
                        badge={
                            lines.length ? (
                                <span className="num rounded-md bg-muted px-2 py-0.5 text-xs text-muted-foreground">
                                    共 {lines.length} 行
                                </span>
                            ) : undefined
                        }
                        actions={
                            hasAmountMismatch ? (
                                <span className="text-xs font-medium text-warning-soft-foreground">
                                    明细合计与申请金额不一致，请核对
                                </span>
                            ) : undefined
                        }
                    >
                        <InvoiceRequestLinesTable
                            data={request.data}
                            idPrefix="invoice-request-detail-lines"
                            declaredAmount={facts.amount}
                        />
                    </DetailWorkspaceSection>
                    {hasIssuedInvoices && !prioritizeIssuedInvoices ? (
                        <InvoiceRequestIssuedInvoices
                            requestId={request.id}
                            enabled={permissions.canReadDetail}
                            idPrefix="invoice-request-detail-issued"
                            canOpenInvoiceDetail={canOpenInvoiceDetail}
                            linkedSalesReturns={linkedSalesReturns}
                            variant="section"
                        />
                    ) : null}
                </DetailWorkspaceBody>
            </DetailWorkspacePage>
            {cancelDialog}
            {closeDialog}
        </>
    )
}

/** 撤回申请确认弹窗：统一复用 ApprovalWithdrawDialog（BPM 512 UTF-8 字节校验与未知结果核对）。 */
function CancelRequestDialog({
    open,
    onOpenChange,
    request,
    status,
    reviseRejected,
    onDone,
    onCloseBlockedChange,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    request: InvoiceRequest
    status: { label: string; tone: StatusTone }
    reviseRejected: boolean
    onDone: () => void | Promise<void>
    onCloseBlockedChange: (blocked: boolean) => void
}) {
    const { cancel } = useInvoiceRequestCommands()
    const amount = request.data?.amount || "0.00"

    return (
        <ApprovalWithdrawDialog
            idPrefix="invoice-request-cancel-dialog"
            reasonId="invoice-request-cancel-reason"
            open={open}
            onOpenChange={onOpenChange}
            pending={cancel.isPending}
            onCloseBlockedChange={onCloseBlockedChange}
            title={
                reviseRejected
                    ? `撤回并修改 ${request.request_no || "开票申请"}`
                    : `撤回开票申请 ${request.request_no || ""}`.trim()
            }
            description="请确认撤回影响并填写撤回原因，详情信息将继续保留在当前页面。"
            actionLabel={reviseRejected ? "撤回并修改原单" : "撤回申请"}
            confirmLabel={
                reviseRejected ? "确认撤回并修改原单" : "确认撤回申请"
            }
            unknownConfirmLabel="核对撤回结果"
            cancelLabel="返回详情"
            fromStatus={status}
            toStatus={{ label: "草稿", tone: "neutral" }}
            summary={[
                <span key="no">
                    申请单号：
                    <span className="num font-medium text-foreground">
                        {request.request_no || "—"}
                    </span>
                </span>,
                <span key="amount" className="inline-flex items-baseline gap-1">
                    申请金额：
                    <MoneyValue value={amount} display="exact" />
                </span>,
            ]}
            effects={[
                "撤回后释放本次申请额度，申请保留为草稿。",
                ...(reviseRejected
                    ? ["原申请编号和审批记录保留，修改后可重新提交审批。"]
                    : []),
            ]}
            reasonLabel="撤回原因"
            reasonPlaceholder="请说明撤回本次开票申请的原因"
            reviseRejected={reviseRejected}
            createIdempotencyKey={() => crypto.randomUUID()}
            onSubmitWithdraw={async ({ reason, idempotencyKey }) => {
                await cancel.mutateAsync({
                    id: request.id,
                    expected_version: request.version,
                    reason,
                    idempotency_key: idempotencyKey,
                })
                await onDone()
            }}
        />
    )
}

const CLOSE_REASON_MAX_BYTES = 512

/** 关闭已批准开票申请确认弹窗：填写原因并沿用稳定幂等键释放剩余未开票额度。 */
function CloseRequestDialog({
    open,
    onOpenChange,
    request,
    status,
    remainingAmount,
    onDone,
    onCloseBlockedChange,
}: {
    open: boolean
    onOpenChange: (open: boolean) => void
    request: InvoiceRequest
    status: { label: string; tone: StatusTone }
    remainingAmount: string
    onDone: () => void | Promise<void>
    onCloseBlockedChange: (blocked: boolean) => void
}) {
    const { close } = useInvoiceRequestCommands()
    const [reason, setReason] = useState("")
    const [touched, setTouched] = useState(false)
    const [submitError, setSubmitError] = useState<string | null>(null)
    const [outcomeUnknown, setOutcomeUnknown] = useState(false)
    const ledgerRef = useRef(new FormalCommandKeyLedger())
    const attemptRef = useRef<{
        id: string
        expected_version: number
        reason: string
        idempotency_key: string
    } | null>(null)

    const trimmedReason = reason.trim()
    const reasonError = !trimmedReason
        ? "请填写关闭开票申请的原因"
        : utf8ByteLength(trimmedReason) > CLOSE_REASON_MAX_BYTES
          ? `关闭原因不能超过 ${CLOSE_REASON_MAX_BYTES} 字节`
          : undefined

    useEffect(() => {
        onCloseBlockedChange(open && (close.isPending || outcomeUnknown))
    }, [close.isPending, onCloseBlockedChange, open, outcomeUnknown])

    useEffect(() => {
        if (!open) {
            setReason("")
            setTouched(false)
            setSubmitError(null)
            setOutcomeUnknown(false)
            attemptRef.current = null
        }
    }, [open])

    const handleConfirm = async () => {
        setTouched(true)
        setSubmitError(null)
        const slot = `invoice-request-close:${request.id}:v${request.version}`

        if (attemptRef.current) {
            try {
                await close.mutateAsync(attemptRef.current)
                ledgerRef.current.settle(slot, "succeeded")
                attemptRef.current = null
                setOutcomeUnknown(false)
                onOpenChange(false)
                await onDone()
            } catch (error) {
                const unknown = isCommandOutcomeUnknown(error)
                setOutcomeUnknown(unknown)
                if (!unknown) {
                    ledgerRef.current.settle(slot, "failed")
                    attemptRef.current = null
                }
                setSubmitError(
                    getErrorMessage(
                        error,
                        unknown
                            ? "暂未确认关闭结果，已锁定本次操作，请点击「核对关闭结果」重试。"
                            : "关闭开票申请失败，请稍后重试。",
                    ),
                )
                throw error
            }
            return
        }

        if (reasonError) {
            setSubmitError(reasonError)
            throw new Error(reasonError)
        }

        const identity = ledgerRef.current.acquire(
            slot,
            `close-${request.id}`,
            {
                id: request.id,
                expected_version: request.version,
                reason: trimmedReason,
            },
        )
        const payload = {
            ...identity.payload,
            idempotency_key: identity.idempotencyKey,
        }
        attemptRef.current = payload
        try {
            await close.mutateAsync(payload)
            ledgerRef.current.settle(slot, "succeeded")
            attemptRef.current = null
            setOutcomeUnknown(false)
            onOpenChange(false)
            await onDone()
        } catch (error) {
            const unknown = isCommandOutcomeUnknown(error)
            setOutcomeUnknown(unknown)
            if (!unknown) {
                ledgerRef.current.settle(slot, "failed")
                attemptRef.current = null
            }
            setSubmitError(
                getErrorMessage(
                    error,
                    unknown
                        ? "暂未确认关闭结果，已锁定本次操作，请点击「核对关闭结果」重试。"
                        : "关闭开票申请失败，请稍后重试。",
                ),
            )
            throw error
        }
    }

    return (
        <FormalActionConfirmDialog
            idPrefix="invoice-request-close-dialog"
            open={open}
            onOpenChange={(next) => {
                if (!next && (close.isPending || outcomeUnknown)) return
                onOpenChange(next)
            }}
            pending={close.isPending}
            title={`关闭开票申请 ${request.request_no || ""}`.trim()}
            description="关闭后将释放本申请尚未开票的占用额度并结束对应开票任务，请填写关闭原因。"
            actionLabel="关闭开票申请"
            confirmLabel={outcomeUnknown ? "核对关闭结果" : "确认关闭开票申请"}
            cancelLabel="返回详情"
            actionVariant="destructive"
            fromStatus={status}
            toStatus={{ label: "已关闭", tone: "neutral" }}
            summary={[
                <span key="no">
                    申请单号：
                    <span className="num font-medium text-foreground">
                        {request.request_no || "—"}
                    </span>
                </span>,
                <span
                    key="invoiced"
                    className="inline-flex items-baseline gap-1"
                >
                    已开票金额：
                    <MoneyValue
                        value={request.invoiced_amount || "0.00"}
                        display="exact"
                    />
                </span>,
                <span
                    key="remaining"
                    className="inline-flex items-baseline gap-1"
                >
                    本次关闭释放：
                    <MoneyValue value={remainingAmount} display="exact" />
                </span>,
            ]}
            irreversibleEffects={[
                "释放本申请剩余未开票额度占用，并终止对应的待办开票任务。",
                "已登记的销项发票记录与原审批历史继续保留，关闭后不可撤销。",
            ]}
            confirmDisabled={!outcomeUnknown && Boolean(reasonError)}
            onConfirm={handleConfirm}
            onConfirmError={() => undefined}
            formContent={
                <div className="space-y-3">
                    <ReasonTextareaField
                        id="invoice-request-close-reason"
                        mode="utf8-bytes"
                        max={CLOSE_REASON_MAX_BYTES}
                        label="关闭原因"
                        placeholder="请说明关闭本次开票申请的原因（如销售退货后释放剩余开票额度）"
                        required
                        rows={3}
                        value={reason}
                        disabled={close.isPending || outcomeUnknown}
                        invalid={touched && Boolean(reasonError)}
                        error={touched ? reasonError : undefined}
                        onChange={(next) => {
                            setReason(next)
                            if (submitError) setSubmitError(null)
                        }}
                        onBlur={() => setTouched(true)}
                    />
                    {submitError ? (
                        <Alert
                            variant={outcomeUnknown ? "warning" : "destructive"}
                            role="alert"
                        >
                            <AlertTitle>
                                {outcomeUnknown ? "关闭结果待确认" : "关闭失败"}
                            </AlertTitle>
                            <AlertDescription>{submitError}</AlertDescription>
                        </Alert>
                    ) : null}
                </div>
            }
        />
    )
}
