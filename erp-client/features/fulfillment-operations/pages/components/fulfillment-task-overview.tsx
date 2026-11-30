"use client"

import { useState } from "react"
import Link from "next/link"
import { ArrowUpRightIcon, ChevronDownIcon, ChevronUpIcon } from "lucide-react"
import {
    BusinessStatusBadge,
    DecisionKpiBar,
    FulfillmentRouteBadge,
    MoneyValue,
    TaskRiskSummaryBar,
    WorkspaceFactGrid,
    WorkspaceFactGroup,
    WorkspaceFactItem,
    type DecisionKpiItem,
    type SourceRouteCategory,
    type ValidationIssue,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import type { StatusTone } from "@/components/ui/status-badge"
import { useAccountProfileQuery } from "@/features/auth/queries"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { displayName } from "@/lib/display-name"
import { hasPermission } from "@/lib/permissions"
import { salesOrderHref } from "../lib/gate-copy"
import { sourceContextFields } from "../lib/presentation"
import { displayText } from "../../lib/readable-label"
import { paymentReminder } from "../../lib/validation"
import {
    OPERATION_TYPE_LABEL,
    type FulfillmentOperation,
    type FulfillmentOperationType,
} from "../../types"
import { FulfillmentPaymentLink } from "./fulfillment-payment-notice"
import type { fulfillmentBatchQuantities } from "./fulfillment-task-quantities"

export type FulfillmentTaskContext = {
    id: string
    blockers: readonly string[]
    impact?: string
    commitment?: { label: string; value: string }
    owner?: string
    headerNumbers: readonly string[]
    paymentStatus?: { label: string; tone: StatusTone }
    amount?: { label: string; value: string }
    onOpenReference?: () => void
    referenceLabel?: string
    referenceOpen?: boolean
    inspectorMode?: boolean
    fullPageHref?: string
}

function routeForOperation(
    type: FulfillmentOperationType,
): SourceRouteCategory {
    switch (type) {
        case "WAREHOUSE_SHIP":
            return "stock"
        case "RECEIPT":
            return "warehouse"
        case "SUPPLIER_DIRECT":
            return "direct_dropship"
        case "ELECTRONIC":
        case "SERVICE":
            return "other"
    }
}

const PENDING_ENTRY_ISSUE_PATTERN =
    /物流尚未填写|尚未选择物流公司|尚未填写物流单号|请为本项明细添加物流号|请选择质量结果|请选择成功或失败|请填写交付对象|请上传交付凭证|请上传现场图片|请填写服务地点|请填写完成说明|请选择入库时间|请选择实际时间|请选择服务时间/

/** 区分「常规尚未填写」与「实质输入错误/冲突」，避免刚进页面就被重复黄条轰炸。 */
export function isPendingEntryIssue(issue: ValidationIssue): boolean {
    if (issue.id === "gate") return false
    return PENDING_ENTRY_ISSUE_PATTERN.test(issue.message)
}

export function FulfillmentRiskStrip({
    id,
    task,
    operation,
    actionError,
    pendingAddresses,
    validationIssues = [],
    onLocate,
    onLocateIssue,
}: {
    id?: string
    task: FulfillmentTaskContext
    operation: FulfillmentOperation
    actionError?: string | null
    pendingAddresses: number
    validationIssues?: readonly ValidationIssue[]
    onLocate: () => void
    onLocateIssue?: (issue?: ValidationIssue) => void
}) {
    const blockers = [
        ...new Set(
            [
                ...task.blockers,
                ...operation.actionBlockers
                    .filter(({ action }) => action === "POST")
                    .map(({ message }) => message),
                actionError,
            ].flatMap((message) => message?.trim() || []),
        ),
    ]
    const alertIssues = validationIssues.filter(
        (issue) => issue.id !== "gate" && !isPendingEntryIssue(issue),
    )
    const firstAlertIssue =
        alertIssues.find((issue) => issue.targetId) ?? alertIssues[0]
    const impact = [
        ...new Set(
            [
                task.impact,
                pendingAddresses > 0
                    ? `${pendingAddresses} 个收货地址待补充`
                    : undefined,
                operation.impact === "请读取关联资料后核对并处理"
                    ? undefined
                    : operation.impact,
                ...(operation.loadWarnings ?? []),
            ].flatMap((message) => message?.trim() || []),
        ),
    ].filter((message) => !blockers.includes(message))
    const paymentPending = operation.gate.state === "BLOCKED"
    const blocked = blockers.length > 0
    if (
        !blocked &&
        !impact.length &&
        !paymentPending &&
        alertIssues.length === 0
    ) {
        return null
    }

    return (
        <TaskRiskSummaryBar
            id={id}
            role="status"
            aria-label="履约核对事项"
            severity={
                blocked || alertIssues.length > 0 ? "destructive" : "warning"
            }
            leadLabel={null}
            summary={
                <span className="inline-flex flex-col gap-0.5">
                    {blockers.map((message) => (
                        <span key={message} className="font-medium">
                            {message}
                        </span>
                    ))}
                    {firstAlertIssue ? (
                        <span>
                            {alertIssues.length === 1
                                ? `${firstAlertIssue.label}：${firstAlertIssue.message}`
                                : `发现 ${alertIssues.length} 处填写异常（${firstAlertIssue.label}：${firstAlertIssue.message}）`}
                        </span>
                    ) : null}
                    {impact.map((message) => (
                        <span key={message} className="whitespace-pre-line">
                            {message}
                        </span>
                    ))}
                    {paymentPending ? (
                        <span className="inline-flex flex-wrap items-center gap-2">
                            <span className="font-medium">预付待完成</span>
                            <span>{paymentReminder(operation)}</span>
                            <FulfillmentPaymentLink
                                operation={operation}
                                id={`${task.id}-risk-payment`}
                            />
                        </span>
                    ) : null}
                </span>
            }
            actions={
                firstAlertIssue
                    ? [
                          {
                              id: "locate-issue",
                              buttonId: `${task.id}-risk-locate`,
                              label: "定位核对",
                              count: alertIssues.length,
                              onClick: () =>
                                  onLocateIssue
                                      ? onLocateIssue(firstAlertIssue)
                                      : onLocate(),
                          },
                      ]
                    : impact.length > 0 && operation.lines.length > 0
                      ? [
                            {
                                id: "locate",
                                buttonId: `${task.id}-risk-locate`,
                                label: "定位履约明细",
                                onClick: onLocate,
                            },
                        ]
                      : undefined
            }
        />
    )
}

const GATE_STATUS = {
    BLOCKED: { label: "预付待完成", tone: "warning" },
    SATISFIED: { label: "预付已满足", tone: "success" },
    NOT_APPLICABLE: { label: "无预付要求", tone: "neutral" },
} as const

export function FulfillmentTaskKpis({
    task,
    operation,
    pending,
    progress,
    quantities,
    addressProgress,
    pendingAddresses = 0,
    sidebar = false,
}: {
    task: FulfillmentTaskContext
    operation: FulfillmentOperation
    pending: string
    progress: string
    quantities?: ReturnType<typeof fulfillmentBatchQuantities>
    addressProgress?: { ready: number; total: number }
    pendingAddresses?: number
    sidebar?: boolean
}) {
    const showGateKpi =
        operation.gate.state !== "NOT_APPLICABLE" ||
        operation.gate.requiredAmount != null
    const gate = GATE_STATUS[operation.gate.state]

    const readinessFootnote =
        addressProgress && addressProgress.total > 0
            ? pendingAddresses > 0
                ? {
                      text: `待补地址 ${pendingAddresses} · 物流就绪 ${addressProgress.ready}/${addressProgress.total}`,
                      tone: "warning" as const,
                  }
                : addressProgress.ready === addressProgress.total
                  ? {
                        text: `物流已就绪 ${addressProgress.ready}/${addressProgress.total}`,
                        tone: "success" as const,
                    }
                  : {
                        text: `物流就绪 ${addressProgress.ready}/${addressProgress.total}`,
                        tone: "muted" as const,
                    }
            : operation.lines.length > 1
              ? {
                    text: `共 ${operation.lines.length} 项商品`,
                    tone: "muted" as const,
                }
              : undefined

    const rawItems: Array<DecisionKpiItem | null> = [
        {
            id: "pending",
            label: "本次待履约量",
            basis: "按单位汇总",
            emphasis: "primary",
            value: pending,
            formulaTooltip:
                "统计当前批次已有的待履约余量，按计量单位分别汇总。",
            formulaTooltipId: `${task.id}-quantity-help`,
            formulaTooltipLabel: "待履约量统计口径",
            footnote: quantities ? (
                <span className="inline-flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5">
                    <span className="whitespace-nowrap">
                        本次登记 {quantities.total}
                    </span>
                    <span aria-hidden="true">·</span>
                    <span className="whitespace-nowrap">
                        预计余 {quantities.remaining}
                    </span>
                </span>
            ) : undefined,
        },
        {
            id: "progress",
            label: "已履约进度",
            basis: "各明细均摊",
            emphasis: "secondary",
            value: progress === "—" ? progress : `${progress}%`,
            formulaTooltip:
                "按服务端已提交记录计算各明细 (应履约量 − 剩余待履约量) ÷ 应履约量 后取均值；本次草稿提交后更新。",
            formulaTooltipId: `${task.id}-progress-help`,
            formulaTooltipLabel: "已履约进度计算口径",
            footnote: readinessFootnote?.text,
            footnoteTone: readinessFootnote?.tone,
            extra:
                progress !== "—" ? (
                    <div
                        aria-hidden="true"
                        className="h-1.5 max-w-52 overflow-hidden rounded-full bg-border"
                    >
                        <div
                            className="h-full rounded-full bg-success"
                            style={{ width: `${progress}%` }}
                        />
                    </div>
                ) : null,
        },
        task.amount
            ? {
                  id: "amount",
                  label: task.amount.label,
                  emphasis: "secondary",
                  value: (
                      <span className="num select-all">
                          {task.amount.value}
                      </span>
                  ),
              }
            : null,
        showGateKpi
            ? {
                  id: "gate",
                  label: "先款条件",
                  basis: "不阻断履约",
                  emphasis: "terms",
                  value: (
                      <span className="flex flex-wrap items-center gap-1.5">
                          <BusinessStatusBadge {...gate} />
                          {task.paymentStatus ? (
                              <BusinessStatusBadge
                                  appearance="text"
                                  {...task.paymentStatus}
                              />
                          ) : null}
                      </span>
                  ),
                  formulaTooltip:
                      "采购预付进度仅作核对提醒，不阻止按实际履约情况确认。",
                  formulaTooltipId: `${task.id}-gate-help`,
                  formulaTooltipLabel: "先款条件说明",
                  footnote:
                      operation.gate.effectivePaidAmount != null ||
                      operation.gate.requiredAmount != null ? (
                          <span className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                              {operation.gate.effectivePaidAmount != null ? (
                                  <span>
                                      有效已付{" "}
                                      <MoneyValue
                                          value={
                                              operation.gate.effectivePaidAmount
                                          }
                                      />
                                  </span>
                              ) : null}
                              {operation.gate.requiredAmount != null ? (
                                  <span>
                                      约定预付{" "}
                                      <MoneyValue
                                          value={operation.gate.requiredAmount}
                                      />
                                  </span>
                              ) : null}
                          </span>
                      ) : undefined,
              }
            : null,
    ]

    const visibleItems = rawItems.filter((item): item is DecisionKpiItem =>
        Boolean(item),
    )
    const items = visibleItems.map((item, index) =>
        sidebar && visibleItems.length === 3 && index === 2
            ? {
                  ...item,
                  className:
                      "@[260px]/decision-kpi:col-span-2 @[720px]/decision-kpi:col-span-1",
              }
            : item,
    )

    return (
        <DecisionKpiBar
            idPrefix={task.id}
            ariaLabel="本次履约核心指标"
            items={items}
            gridClassName={
                sidebar
                    ? "gap-x-4 gap-y-3 px-3.5 py-3 @[260px]/decision-kpi:grid-cols-2"
                    : undefined
            }
        />
    )
}

export function FulfillmentBatchSummary({
    quantities,
    operation,
}: {
    quantities: ReturnType<typeof fulfillmentBatchQuantities>
    operation: FulfillmentOperation
}) {
    const remainingLabel =
        operation.operationType === "RECEIPT"
            ? "预计剩余待收"
            : operation.operationType === "WAREHOUSE_SHIP" ||
                operation.operationType === "SUPPLIER_DIRECT"
              ? "预计剩余待发"
              : "预计剩余"
    return (
        <dl
            className="flex min-w-0 flex-wrap items-baseline gap-x-4 gap-y-1 text-xs"
            aria-live="polite"
            aria-label="本次登记汇总"
        >
            {[
                { label: "本次登记", value: `${quantities.lineCount} 行` },
                { label: "总数量", value: quantities.total },
                { label: remainingLabel, value: quantities.remaining },
            ].map(({ label, value }) => (
                <div key={label} className="flex min-w-0 items-baseline gap-1">
                    <dt className="shrink-0 text-muted-foreground">{label}</dt>
                    <dd className="num min-w-0 wrap-anywhere font-medium">
                        {value}
                    </dd>
                </div>
            ))}
        </dl>
    )
}

export function FulfillmentSourceContext({
    operation,
    currentUrl,
    customerInTitle = false,
    task,
    sidebar = false,
    hidePaymentLink = false,
}: {
    operation: FulfillmentOperation
    currentUrl: string
    customerInTitle?: boolean
    task?: FulfillmentTaskContext
    sidebar?: boolean
    hidePaymentLink?: boolean
}) {
    const profile = useAccountProfileQuery()
    const canViewPurchase = hasPermission(
        profile.data?.permissions,
        "purchase_order:detail",
    )
    const canViewSales = hasPermission(
        profile.data?.permissions,
        "sales_order:detail",
    )

    if (task) {
        const supplier = displayName(operation.source.supplierLabel)
        const warehouse = displayText(
            operation.source.warehouseLabel,
            operation.source.warehouseId,
        )
        const showWarehouse =
            Boolean(warehouse) &&
            warehouse !== "不涉及仓库" &&
            (operation.operationType === "RECEIPT" ||
                operation.operationType === "WAREHOUSE_SHIP")
        const showSupplier =
            Boolean(supplier) && operation.operationType !== "WAREHOUSE_SHIP"
        const customer = displayName(operation.source.customerLabel)
        const salesOrderNo = displayText(
            operation.source.salesOrderNo,
            operation.source.salesOrderId,
        )
        const purchaseNo = displayText(
            operation.source.purchaseNo,
            operation.source.purchaseOrderId,
        )
        const salesHref =
            canViewSales && operation.source.salesOrderId
                ? salesOrderHref(operation.source.salesOrderId, currentUrl)
                : undefined
        const purchaseHref =
            canViewPurchase && operation.source.purchaseOrderId
                ? `/procurement/orders/${encodeURIComponent(operation.source.purchaseOrderId)}`
                : undefined
        const showPaymentInFacts =
            Boolean(task.paymentStatus) &&
            operation.gate.state === "NOT_APPLICABLE" &&
            operation.gate.requiredAmount == null
        const owner = task.owner || operation.responsibleLabel
        const deadlineLabel = task.commitment?.label ?? "处理时限"
        const deadlineValue = task.commitment?.value || operation.dueLabel

        return (
            <div
                className={
                    sidebar
                        ? "space-y-4"
                        : "space-y-3 border-b border-border/60 pb-3"
                }
            >
                <WorkspaceFactGroup
                    title={sidebar ? "履约概览" : undefined}
                    ariaLabel="履约核心信息"
                >
                    <WorkspaceFactGrid
                        columns={2}
                        className="gap-x-4 gap-y-3 @[260px]/facts:grid-cols-2 @[640px]/facts:grid-cols-4"
                    >
                        <WorkspaceFactItem label="履约方式">
                            <FulfillmentRouteBadge
                                route={routeForOperation(
                                    operation.operationType,
                                )}
                                label={
                                    OPERATION_TYPE_LABEL[
                                        operation.operationType
                                    ]
                                }
                            />
                        </WorkspaceFactItem>
                        {deadlineValue ? (
                            <WorkspaceFactItem
                                label={deadlineLabel}
                                value={deadlineValue}
                                numeric
                                tone={
                                    operation.overdue
                                        ? "destructive"
                                        : "default"
                                }
                            />
                        ) : null}
                        {showSupplier ? (
                            <WorkspaceFactItem
                                label="履约供应商"
                                value={supplier}
                                className="@[260px]/facts:col-span-2 @[640px]/facts:col-span-1"
                            />
                        ) : null}
                        {customer ? (
                            <WorkspaceFactItem
                                label="客户"
                                value={customer}
                                className="@[260px]/facts:col-span-2 @[640px]/facts:col-span-1"
                            />
                        ) : null}
                        {showWarehouse ? (
                            <WorkspaceFactItem
                                label="履约仓库"
                                value={warehouse}
                            />
                        ) : null}
                        {owner ? (
                            <WorkspaceFactItem
                                label="当前负责人"
                                value={owner}
                            />
                        ) : null}
                        {showPaymentInFacts && task.paymentStatus ? (
                            <WorkspaceFactItem label="付款状态">
                                <BusinessStatusBadge
                                    appearance="text"
                                    {...task.paymentStatus}
                                />
                            </WorkspaceFactItem>
                        ) : null}
                    </WorkspaceFactGrid>
                </WorkspaceFactGroup>

                {salesOrderNo || purchaseNo ? (
                    <WorkspaceFactGroup
                        title="来源单据"
                        divider
                        ariaLabel="来源单据"
                    >
                        <div className="@container/source-docs">
                            <ul className="divide-y divide-border/60 @[640px]/source-docs:grid @[640px]/source-docs:grid-cols-2 @[640px]/source-docs:gap-x-6 @[640px]/source-docs:divide-y-0">
                                {salesOrderNo ? (
                                    <li className="min-w-0 space-y-1 py-2.5 first:pt-0 last:pb-0 @[640px]/source-docs:py-0">
                                        <div className="flex items-center justify-between gap-2">
                                            <span className="text-xs font-medium text-muted-foreground">
                                                来源销售单
                                            </span>
                                            {salesHref ? (
                                                <Button
                                                    id={`${task.id}-source-open-sales`}
                                                    variant="ghost"
                                                    size="xs"
                                                    className="-mr-1.5 h-6 text-xs text-muted-foreground hover:text-foreground"
                                                    render={
                                                        <Link
                                                            href={salesHref}
                                                        />
                                                    }
                                                >
                                                    查看详情
                                                    <ArrowUpRightIcon
                                                        aria-hidden="true"
                                                        data-icon="inline-end"
                                                    />
                                                </Button>
                                            ) : null}
                                        </div>
                                        <p
                                            id={`${task.id}-source-${toAutomationIdSegment("销售单")}`}
                                            className="num break-all text-body-compact font-medium text-foreground select-all"
                                        >
                                            {salesOrderNo}
                                        </p>
                                    </li>
                                ) : null}
                                {purchaseNo ? (
                                    <li className="min-w-0 space-y-1 py-2.5 first:pt-0 last:pb-0 @[640px]/source-docs:py-0">
                                        <div className="flex items-center justify-between gap-2">
                                            <span className="text-xs font-medium text-muted-foreground">
                                                来源采购单
                                            </span>
                                            {purchaseHref ? (
                                                <Button
                                                    id={`${task.id}-source-open-purchase`}
                                                    variant="ghost"
                                                    size="xs"
                                                    className="-mr-1.5 h-6 text-xs text-muted-foreground hover:text-foreground"
                                                    render={
                                                        <Link
                                                            href={purchaseHref}
                                                        />
                                                    }
                                                >
                                                    查看详情
                                                    <ArrowUpRightIcon
                                                        aria-hidden="true"
                                                        data-icon="inline-end"
                                                    />
                                                </Button>
                                            ) : null}
                                        </div>
                                        <p
                                            id={`${task.id}-source-${toAutomationIdSegment("采购单")}`}
                                            className="num break-all text-body-compact font-medium text-foreground select-all"
                                        >
                                            {purchaseNo}
                                        </p>
                                        {!hidePaymentLink ? (
                                            <div className="-ml-1.5 flex flex-wrap items-center gap-1 pt-0.5 empty:hidden">
                                                <FulfillmentPaymentLink
                                                    operation={operation}
                                                    id="fulfillment-operations-gate-view-payment"
                                                    size="xs"
                                                    className="h-6 text-xs text-muted-foreground hover:text-foreground"
                                                />
                                            </div>
                                        ) : null}
                                    </li>
                                ) : null}
                            </ul>
                        </div>
                    </WorkspaceFactGroup>
                ) : null}
            </div>
        )
    }

    const fields = [
        ...sourceContextFields(
            operation,
            salesOrderHref(operation.source.salesOrderId, currentUrl),
        ),
    ]
        .filter((field) => !customerInTitle || field.label !== "客户")
        .sort((left, right) => {
            const order = ["客户", "供应商", "仓库", "销售单", "采购单"]
            return order.indexOf(left.label) - order.indexOf(right.label)
        })
    if (fields.length === 0) return null
    return (
        <section aria-label="来源单据">
            <WorkspaceFactGrid columns={3}>
                {fields.map((field) => {
                    const purchaseLink =
                        field.label === "采购单" &&
                        operation.source.purchaseOrderId &&
                        canViewPurchase
                            ? `/procurement/orders/${encodeURIComponent(operation.source.purchaseOrderId)}`
                            : undefined
                    const href =
                        purchaseLink || (canViewSales ? field.href : undefined)
                    const isDocument =
                        field.label === "销售单" || field.label === "采购单"
                    const isLong = /地址|备注|说明/.test(field.label)
                    return (
                        <WorkspaceFactItem
                            key={field.label}
                            label={field.label}
                            numeric={isDocument}
                            selectable={isDocument}
                            span={isLong ? "full" : 1}
                        >
                            {href ? (
                                <Link
                                    id={`fulfillment-operations-work-surface-source-${toAutomationIdSegment(field.label)}`}
                                    href={href}
                                    title={isDocument ? field.value : undefined}
                                    className="text-primary underline underline-offset-4"
                                >
                                    {field.value}
                                </Link>
                            ) : isDocument ? (
                                <span title={field.value}>{field.value}</span>
                            ) : (
                                field.value
                            )}
                        </WorkspaceFactItem>
                    )
                })}
            </WorkspaceFactGrid>
        </section>
    )
}

/** B1 全宽工作台顶部紧凑摘要条：释放右侧空间给装箱配平，并保留核心单据与付款直达。 */
export function FulfillmentPackingOverviewStrip({
    task,
    operation,
    quantities,
    addressProgress,
    pendingAddresses,
    currentUrl,
}: {
    task: FulfillmentTaskContext
    operation: FulfillmentOperation
    quantities: ReturnType<typeof fulfillmentBatchQuantities>
    addressProgress?: { ready: number; total: number }
    pendingAddresses: number
    currentUrl: string
}) {
    const [expanded, setExpanded] = useState(false)
    const profile = useAccountProfileQuery()
    const canViewPurchase = hasPermission(
        profile.data?.permissions,
        "purchase_order:detail",
    )
    const canViewSales = hasPermission(
        profile.data?.permissions,
        "sales_order:detail",
    )
    const supplier = displayName(operation.source.supplierLabel)
    const warehouse = displayText(
        operation.source.warehouseLabel,
        operation.source.warehouseId,
    )
    const customer = displayName(operation.source.customerLabel)
    const salesOrderNo = displayText(
        operation.source.salesOrderNo,
        operation.source.salesOrderId,
    )
    const purchaseNo = displayText(
        operation.source.purchaseNo,
        operation.source.purchaseOrderId,
    )
    const salesHref =
        canViewSales && operation.source.salesOrderId
            ? salesOrderHref(operation.source.salesOrderId, currentUrl)
            : undefined
    const purchaseHref =
        canViewPurchase && operation.source.purchaseOrderId
            ? `/procurement/orders/${encodeURIComponent(operation.source.purchaseOrderId)}`
            : undefined
    const deadlineValue = task.commitment?.value || operation.dueLabel
    const showSupplier =
        Boolean(supplier) && operation.operationType !== "WAREHOUSE_SHIP"
    const showWarehouse =
        Boolean(warehouse) &&
        warehouse !== "不涉及仓库" &&
        operation.operationType === "WAREHOUSE_SHIP"

    return (
        <section
            aria-label="履约概览与来源单据"
            className="border-b border-border/60 bg-surface-sunken/50 px-3 py-2"
        >
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 text-xs">
                <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
                    <FulfillmentRouteBadge
                        route={routeForOperation(operation.operationType)}
                        label={OPERATION_TYPE_LABEL[operation.operationType]}
                    />
                    {customer ? (
                        <span className="truncate font-medium text-foreground">
                            {customer}
                        </span>
                    ) : null}
                    {showSupplier ? (
                        <span className="text-muted-foreground">
                            供应商 {supplier}
                        </span>
                    ) : null}
                    {showWarehouse ? (
                        <span className="text-muted-foreground">
                            仓库 {warehouse}
                        </span>
                    ) : null}
                    {deadlineValue ? (
                        <span
                            className={
                                operation.overdue
                                    ? "num font-medium text-destructive"
                                    : "num text-muted-foreground"
                            }
                        >
                            {task.commitment?.label ?? "处理时限"}{" "}
                            {deadlineValue}
                        </span>
                    ) : null}
                    {operation.gate.state === "BLOCKED" ? (
                        <BusinessStatusBadge
                            tone="warning"
                            label="预付待完成"
                        />
                    ) : null}
                    {salesOrderNo ? (
                        salesHref ? (
                            <Link
                                id={`${task.id}-strip-sales`}
                                href={salesHref}
                                className="num inline-flex items-center gap-0.5 text-primary hover:underline"
                            >
                                销售 {salesOrderNo}
                                <ArrowUpRightIcon
                                    aria-hidden="true"
                                    className="size-3"
                                />
                            </Link>
                        ) : (
                            <span className="num text-muted-foreground">
                                销售 {salesOrderNo}
                            </span>
                        )
                    ) : null}
                    {purchaseNo ? (
                        purchaseHref ? (
                            <Link
                                id={`${task.id}-strip-purchase`}
                                href={purchaseHref}
                                className="num inline-flex items-center gap-0.5 text-primary hover:underline"
                            >
                                采购 {purchaseNo}
                                <ArrowUpRightIcon
                                    aria-hidden="true"
                                    className="size-3"
                                />
                            </Link>
                        ) : (
                            <span className="num text-muted-foreground">
                                采购 {purchaseNo}
                            </span>
                        )
                    ) : null}
                    <FulfillmentPaymentLink
                        operation={operation}
                        id="fulfillment-operations-gate-view-payment"
                        size="xs"
                        className="h-6 px-1.5 text-xs text-muted-foreground hover:text-foreground"
                    />
                </div>

                <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                    <span className="num text-muted-foreground">
                        待发{" "}
                        <strong className="font-medium text-foreground">
                            {quantities.pending}
                        </strong>
                    </span>
                    <span className="num text-muted-foreground">
                        本次登记{" "}
                        <strong className="font-medium text-foreground">
                            {quantities.total}
                        </strong>
                    </span>
                    {addressProgress && addressProgress.total > 0 ? (
                        <span className="num text-muted-foreground">
                            物流就绪{" "}
                            <strong className="font-medium text-foreground">
                                {addressProgress.ready}/{addressProgress.total}
                            </strong>
                        </span>
                    ) : null}
                    <Button
                        id={`${task.id}-overview-toggle`}
                        type="button"
                        variant="ghost"
                        size="xs"
                        aria-expanded={expanded}
                        onClick={() => setExpanded((value) => !value)}
                    >
                        {expanded ? "收起概览" : "展开概览"}
                        {expanded ? (
                            <ChevronUpIcon aria-hidden="true" />
                        ) : (
                            <ChevronDownIcon aria-hidden="true" />
                        )}
                    </Button>
                </div>
            </div>
            {expanded ? (
                <div className="mt-3 space-y-4 border-t border-border/60 pt-3">
                    <FulfillmentTaskKpis
                        task={task}
                        operation={operation}
                        pending={quantities.pending}
                        progress={quantities.progress}
                        quantities={quantities}
                        addressProgress={addressProgress}
                        pendingAddresses={pendingAddresses}
                    />
                    <FulfillmentSourceContext
                        operation={operation}
                        currentUrl={currentUrl}
                        customerInTitle
                        task={task}
                        hidePaymentLink
                    />
                </div>
            ) : null}
        </section>
    )
}
