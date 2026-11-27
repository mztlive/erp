"use client"

import Link from "next/link"
import {
    ArrowUpRightIcon,
    CheckIcon,
    CircleAlertIcon,
    CircleDashedIcon,
    CircleDotIcon,
    Clock3Icon,
    RefreshCwIcon,
} from "lucide-react"

import { BusinessStatusBadge, MoneyValue } from "@/components/business"
import { Button } from "@/components/ui/button"
import type { StatusTone } from "@/components/ui/status-badge"
import { ApprovalReadonly } from "@/features/approval-workflow/components/approval-readonly"
import type { DocumentApprovalView } from "@/features/approval-workflow/types"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { cn } from "@/lib/utils"

import type { InvoiceRequest, RequestAmounts } from "../api"
import { CopyValueButton } from "./copy-value-button"
import type { LinkedSalesReturnSummary } from "./request-issued-invoices"

type StepState = "done" | "active" | "info" | "destructive" | "pending"

const STEP_NODE_STYLE: Record<StepState, string> = {
    done: "border-success-border bg-success-soft text-success-soft-foreground",
    active: "border-warning-border bg-warning-soft text-warning-soft-foreground",
    info: "border-info-border bg-info-soft text-info-soft-foreground",
    destructive:
        "border-destructive-border bg-destructive-soft text-destructive-soft-foreground",
    pending: "border-border bg-card text-muted-foreground",
}

function StepIcon({ state }: { state: StepState }) {
    if (state === "done") return <CheckIcon className="size-3.5" />
    if (state === "active") return <Clock3Icon className="size-3.5" />
    if (state === "info") return <CircleDotIcon className="size-3.5" />
    if (state === "destructive") return <CircleAlertIcon className="size-3.5" />
    return <CircleDashedIcon className="size-3.5" />
}

function SidebarMetaRow({
    label,
    children,
}: {
    label: string
    children: React.ReactNode
}) {
    return (
        <div className="flex items-baseline justify-between gap-3 py-1.5 text-body-compact">
            <dt className="shrink-0 text-xs text-muted-foreground">{label}</dt>
            <dd className="min-w-0 flex-1 text-right wrap-anywhere text-foreground">
                {children}
            </dd>
        </div>
    )
}

function QuotaLedgerRow({
    label,
    value,
}: {
    label: string
    value: string | null
}) {
    return (
        <div className="flex items-baseline justify-between gap-3 py-1.5 text-body-compact">
            <dt className="text-xs text-muted-foreground">{label}</dt>
            <dd className="text-right">
                {value === null ? (
                    <span className="num text-muted-foreground">—</span>
                ) : (
                    <MoneyValue value={value} display="exact" />
                )}
            </dd>
        </div>
    )
}

/**
 * 开票申请详情右侧参照栏：
 * - 始终承接办理进度、单据关联档案、可选审批明细与所属应收开票额度；
 * - 避免作用域详情未返回 `approval` 时右侧栏骤然消失造成布局跳变与大块留白。
 */
export function InvoiceRequestDetailSidebar({
    request,
    status,
    approval,
    createdAtLabel,
    applicantName,
    handlerName,
    salesOwnerName,
    salesOrderHref,
    linkedSalesReturns = [],
    taskHref,
    invoicedAmount,
    showAmounts,
    amounts,
    amountsLoading,
    amountsError,
    onRetryAmounts,
}: {
    request: InvoiceRequest
    status: { label: string; tone: StatusTone }
    approval?: DocumentApprovalView
    createdAtLabel: string | null
    applicantName?: string
    handlerName?: string
    salesOwnerName?: string
    salesOrderHref?: string
    linkedSalesReturns?: readonly LinkedSalesReturnSummary[]
    taskHref?: string
    invoicedAmount: string
    showAmounts: boolean
    amounts?: RequestAmounts
    amountsLoading: boolean
    amountsError: boolean
    onRetryAmounts: () => void
}) {
    const isDraft = request.status === "draft"
    const isRejected = request.status === "rejected"
    const isInApproval = request.status === "in_approval"
    const isApproved = request.status === "approved"
    const isCompleted = request.status === "completed"
    const isClosed = request.status === "closed"
    const closedAmount = request.closed_amount ?? request.closedAmount ?? "0.00"
    const closeReason = (
        request.close_reason ??
        request.closeReason ??
        ""
    ).trim()

    const step1State: StepState = isDraft ? "active" : "done"
    const step2State: StepState =
        isApproved || isCompleted || isClosed
            ? "done"
            : isInApproval
              ? "active"
              : isRejected
                ? "destructive"
                : "pending"
    const step3State: StepState = isCompleted
        ? "done"
        : isApproved
          ? "info"
          : "pending"

    const step1Summary = [applicantName, createdAtLabel]
        .filter(Boolean)
        .join(" · ")
    const step2Summary =
        isApproved || isCompleted || isClosed
            ? "审批已通过"
            : isInApproval
              ? approval?.instance?.currentAssigneeName
                  ? `当前审批人：${approval.instance.currentAssigneeName}`
                  : "等待审批人处理"
              : isRejected
                ? "已驳回，待修改后重新提交"
                : "提交后进入审批流程"
    const step3Summary = isCompleted
        ? "开票额度已核销完成"
        : isClosed
          ? "申请已关闭，剩余未开票额度已释放"
          : isApproved
            ? handlerName
                ? `当前处理人：${handlerName}`
                : "等待财务登记开票"
            : "审批通过后转由财务开票"

    const steps: Array<{
        key: string
        title: string
        state: StepState
        detail: React.ReactNode
    }> = [
        {
            key: "submit",
            title: isDraft ? "编辑申请草稿" : "提交开票申请",
            state: step1State,
            detail:
                step1Summary || (isDraft ? "保存为草稿，待提交审批" : "已提交"),
        },
        {
            key: "approval",
            title: "审批复核",
            state: step2State,
            detail: step2Summary,
        },
        {
            key: "issue",
            title: "财务登记开票",
            state: step3State,
            detail: (
                <div className="space-y-1.5">
                    <p>{step3Summary}</p>
                    {isCompleted ? (
                        <p className="num text-xs text-foreground">
                            已开票{" "}
                            <MoneyValue
                                value={invoicedAmount}
                                display="exact"
                            />
                        </p>
                    ) : null}
                    {isClosed ? (
                        <div className="space-y-0.5 text-xs text-foreground">
                            <p className="num">
                                已关闭释放{" "}
                                <MoneyValue
                                    value={closedAmount}
                                    display="exact"
                                />
                            </p>
                            {closeReason ? (
                                <p className="wrap-anywhere text-muted-foreground">
                                    关闭原因：{closeReason}
                                </p>
                            ) : null}
                        </div>
                    ) : null}
                    {taskHref ? (
                        <Link
                            id="invoice-request-sidebar-open-task"
                            href={taskHref}
                            className="inline-flex items-center gap-1 text-xs font-medium text-primary underline-offset-4 hover:underline"
                        >
                            <span>
                                {isApproved ? "前往开票任务" : "查看开票任务"}
                            </span>
                            <ArrowUpRightIcon
                                className="size-3.5"
                                aria-hidden="true"
                            />
                        </Link>
                    ) : null}
                </div>
            ),
        },
    ]

    return (
        <div className="min-w-0 space-y-5">
            <section aria-label="办理进度" className="min-w-0 space-y-3.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                    <h2 className="text-section-title font-semibold tracking-tight text-foreground">
                        办理进度
                    </h2>
                    <BusinessStatusBadge
                        context="detail"
                        label={status.label}
                        tone={status.tone}
                    />
                </div>

                <ol className="space-y-4">
                    {steps.map((step, index) => (
                        <li
                            key={step.key}
                            className={cn(
                                "relative pl-8",
                                index < steps.length - 1 &&
                                    "before:pointer-events-none before:absolute before:top-6 before:-bottom-4 before:left-3 before:w-px before:bg-border/75",
                            )}
                        >
                            <span
                                aria-hidden="true"
                                className={cn(
                                    "absolute top-0 left-0 flex size-6 items-center justify-center rounded-full border",
                                    STEP_NODE_STYLE[step.state],
                                )}
                            >
                                <StepIcon state={step.state} />
                            </span>
                            <div className="min-w-0 space-y-0.5">
                                <div className="text-body-compact font-medium text-foreground">
                                    {step.title}
                                </div>
                                <div className="text-xs text-muted-foreground">
                                    {step.detail}
                                </div>
                            </div>
                        </li>
                    ))}
                </ol>
            </section>

            <section
                aria-label="单据信息"
                className="space-y-2.5 border-t border-border/60 pt-5"
            >
                <h2 className="text-section-title font-semibold tracking-tight text-foreground">
                    单据信息
                </h2>
                <dl className="divide-y divide-border/50 border-y border-border/60">
                    <SidebarMetaRow label="申请单号">
                        <span className="inline-flex max-w-full min-w-0 items-center justify-end gap-1">
                            <span
                                className="num truncate select-all font-medium text-foreground"
                                title={request.request_no || undefined}
                            >
                                {request.request_no || "—"}
                            </span>
                            <CopyValueButton
                                id="invoice-request-sidebar-copy-no"
                                label="申请单号"
                                value={request.request_no || ""}
                                notify
                            />
                        </span>
                    </SidebarMetaRow>
                    <SidebarMetaRow label="关联销售单">
                        {salesOrderHref ? (
                            <Link
                                id="invoice-request-sidebar-sales-order"
                                href={salesOrderHref}
                                className="num inline-flex items-center gap-1 font-medium text-primary underline-offset-4 hover:underline"
                            >
                                <span>{request.sales_order_no || "—"}</span>
                                <ArrowUpRightIcon
                                    className="size-3.5 shrink-0"
                                    aria-hidden="true"
                                />
                            </Link>
                        ) : (
                            <span className="num">
                                {request.sales_order_no || "—"}
                            </span>
                        )}
                    </SidebarMetaRow>
                    {linkedSalesReturns.length > 0 ? (
                        <SidebarMetaRow label="关联销售售后单">
                            <div className="flex flex-col items-end gap-1">
                                {linkedSalesReturns.map((ret) => (
                                    <Link
                                        key={ret.id}
                                        id={`invoice-request-sidebar-return-${toAutomationIdSegment(ret.id)}`}
                                        href={`/sales/returns?tab=sales&q=${encodeURIComponent(ret.returnNo)}`}
                                        className="num inline-flex items-center gap-1 text-xs font-medium text-primary underline-offset-4 hover:underline"
                                    >
                                        <span>{ret.returnNo}</span>
                                        <span className="text-muted-foreground">
                                            ({ret.statusLabel})
                                        </span>
                                        <ArrowUpRightIcon
                                            className="size-3 shrink-0"
                                            aria-hidden="true"
                                        />
                                    </Link>
                                ))}
                            </div>
                        </SidebarMetaRow>
                    ) : null}
                    {applicantName ? (
                        <SidebarMetaRow label="申请人">
                            {applicantName}
                        </SidebarMetaRow>
                    ) : null}
                    {handlerName ? (
                        <SidebarMetaRow label="开票处理人">
                            {handlerName}
                        </SidebarMetaRow>
                    ) : null}
                    {salesOwnerName ? (
                        <SidebarMetaRow label="销售负责人">
                            {salesOwnerName}
                        </SidebarMetaRow>
                    ) : null}
                </dl>
            </section>

            {approval ? (
                <section
                    aria-label="审批记录"
                    className="space-y-3 border-t border-border/60 pt-5"
                >
                    <ApprovalReadonly
                        id={`invoice-request-${request.id}-approval`}
                        approval={approval}
                    />
                </section>
            ) : null}

            {showAmounts ? (
                <section
                    aria-label="本单开票额度"
                    className="space-y-3 border-t border-border/60 pt-5"
                >
                    <div className="flex items-baseline justify-between gap-2">
                        <h2 className="text-section-title font-semibold tracking-tight text-foreground">
                            本单开票额度
                        </h2>
                        <span className="text-xs text-muted-foreground">
                            所属应收
                        </span>
                    </div>
                    {amountsLoading && !amounts ? (
                        <div className="space-y-2.5" aria-busy="true">
                            <div className="h-7 w-28 animate-pulse rounded bg-muted" />
                            <div className="h-5 animate-pulse rounded bg-muted/80" />
                            <div className="h-5 animate-pulse rounded bg-muted/80" />
                        </div>
                    ) : amountsError && !amounts ? (
                        <div className="flex items-center justify-between gap-2 rounded-lg bg-surface-sunken px-3 py-2.5 text-xs text-muted-foreground">
                            <span>额度信息暂未取得</span>
                            <Button
                                id="invoice-request-sidebar-amounts-retry"
                                type="button"
                                variant="ghost"
                                size="xs"
                                onClick={onRetryAmounts}
                            >
                                <RefreshCwIcon
                                    data-icon="inline-start"
                                    aria-hidden="true"
                                />
                                重试
                            </Button>
                        </div>
                    ) : amounts ? (
                        <div className="space-y-3">
                            <div>
                                <div className="text-xs text-muted-foreground">
                                    当前可再申请
                                </div>
                                <div className="mt-1">
                                    <MoneyValue
                                        value={amounts.available_amount}
                                        size="compact"
                                        display="exact"
                                        emphasis="strong"
                                    />
                                </div>
                            </div>
                            <dl className="divide-y divide-border/50 border-y border-border/60">
                                <QuotaLedgerRow
                                    label="累计已开票"
                                    value={amounts.invoiced_amount}
                                />
                                <QuotaLedgerRow
                                    label="审批中占用"
                                    value={amounts.pending_amount}
                                />
                                <QuotaLedgerRow
                                    label="已批待开票"
                                    value={amounts.approved_remaining_amount}
                                />
                            </dl>
                        </div>
                    ) : null}
                </section>
            ) : null}
        </div>
    )
}
