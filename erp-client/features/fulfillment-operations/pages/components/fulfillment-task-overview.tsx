"use client"

import Link from "next/link"
import {
    ArrowUpRightIcon,
    FileTextIcon,
    PanelRightCloseIcon,
} from "lucide-react"
import {
    BusinessStatusBadge,
    DecisionKpiBar,
    FulfillmentRouteBadge,
    MoneyValue,
    TaskRiskSummaryBar,
    WorkspaceFactGrid,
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
}: {
    task: FulfillmentTaskContext
    operation: FulfillmentOperation
    pending: string
    progress: string
    quantities?: ReturnType<typeof fulfillmentBatchQuantities>
    addressProgress?: { ready: number; total: number }
}) {
    const showGateKpi =
        operation.gate.state !== "NOT_APPLICABLE" ||
        operation.gate.requiredAmount != null
    const gate = GATE_STATUS[operation.gate.state]

    const items: Array<DecisionKpiItem | null> = [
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
            footnote: quantities
                ? `本次登记 ${quantities.total} · 剩余 ${quantities.remaining}`
                : undefined,
        },
        {
            id: "progress",
            label: "履约完成进度",
            basis: "各明细均摊",
            emphasis: "secondary",
            value: progress === "—" ? progress : `${progress}%`,
            formulaTooltip:
                "按各明细 (应履约量 − 剩余待履约量) ÷ 应履约量 分别计算后取均值，避免跨单位直接相加。",
            formulaTooltipId: `${task.id}-progress-help`,
            formulaTooltipLabel: "履约完成进度计算口径",
            footnote:
                addressProgress && addressProgress.total > 0
                    ? `地址就绪 ${addressProgress.ready}/${addressProgress.total}`
                    : operation.lines.length > 1
                      ? `共 ${operation.lines.length} 项商品`
                      : undefined,
            extra:
                progress !== "—" ? (
                    <div
                        aria-hidden="true"
                        className="h-1.5 overflow-hidden rounded-full bg-border"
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

    return (
        <DecisionKpiBar
            idPrefix={task.id}
            ariaLabel="本次履约核心指标"
            items={items}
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
            ? "剩余待收"
            : operation.operationType === "WAREHOUSE_SHIP" ||
                operation.operationType === "SUPPLIER_DIRECT"
              ? "剩余待发"
              : "剩余待履约"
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
}: {
    operation: FulfillmentOperation
    currentUrl: string
    customerInTitle?: boolean
    task?: FulfillmentTaskContext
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
            <div className="space-y-3 border-b border-border/60 pb-3">
                <section aria-label="履约核心信息">
                    <WorkspaceFactGrid columns={3}>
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
                        {showSupplier ? (
                            <WorkspaceFactItem
                                label="履约供应商"
                                value={supplier}
                            />
                        ) : null}
                        {showWarehouse ? (
                            <WorkspaceFactItem
                                label="履约仓库"
                                value={warehouse}
                            />
                        ) : null}
                        {customer ? (
                            <WorkspaceFactItem label="客户" value={customer} />
                        ) : null}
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
                </section>

                {salesOrderNo || purchaseNo ? (
                    <section
                        aria-label="来源单据"
                        className="divide-y divide-border/50 border-t border-border/60 pt-2"
                    >
                        {salesOrderNo ? (
                            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 py-1.5 first:pt-0 last:pb-0">
                                <div className="flex min-w-0 flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                                    <span className="text-xs font-medium text-muted-foreground">
                                        来源销售单
                                    </span>
                                    <span
                                        id={`${task.id}-source-${toAutomationIdSegment("销售单")}`}
                                        className="num text-body-compact font-medium text-foreground select-all"
                                    >
                                        {salesOrderNo}
                                    </span>
                                </div>
                                <div className="flex shrink-0 flex-wrap items-center gap-1">
                                    {task.onOpenReference &&
                                    task.referenceLabel === "对照销售单" ? (
                                        <Button
                                            id={`${task.id}-source-compare-sales`}
                                            type="button"
                                            variant={
                                                task.referenceOpen
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            size="xs"
                                            onClick={task.onOpenReference}
                                        >
                                            {task.referenceOpen ? (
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
                                            {task.referenceOpen
                                                ? "收起对照"
                                                : "对照销售单"}
                                        </Button>
                                    ) : null}
                                    {salesHref ? (
                                        <Button
                                            id={`${task.id}-source-open-sales`}
                                            variant="ghost"
                                            size="xs"
                                            render={<Link href={salesHref} />}
                                        >
                                            查看详情
                                            <ArrowUpRightIcon
                                                aria-hidden="true"
                                                data-icon="inline-end"
                                            />
                                        </Button>
                                    ) : null}
                                </div>
                            </div>
                        ) : null}
                        {purchaseNo ? (
                            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 py-1.5 first:pt-0 last:pb-0">
                                <div className="flex min-w-0 flex-wrap items-baseline gap-x-2.5 gap-y-0.5">
                                    <span className="text-xs font-medium text-muted-foreground">
                                        来源采购单
                                    </span>
                                    <span
                                        id={`${task.id}-source-${toAutomationIdSegment("采购单")}`}
                                        className="num text-body-compact font-medium text-foreground select-all"
                                    >
                                        {purchaseNo}
                                    </span>
                                </div>
                                <div className="flex shrink-0 flex-wrap items-center gap-1">
                                    <FulfillmentPaymentLink
                                        operation={operation}
                                        id="fulfillment-operations-gate-view-payment"
                                    />
                                    {task.onOpenReference &&
                                    task.referenceLabel === "对照采购单" ? (
                                        <Button
                                            id={`${task.id}-source-compare-purchase`}
                                            type="button"
                                            variant={
                                                task.referenceOpen
                                                    ? "secondary"
                                                    : "ghost"
                                            }
                                            size="xs"
                                            onClick={task.onOpenReference}
                                        >
                                            {task.referenceOpen ? (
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
                                            {task.referenceOpen
                                                ? "收起对照"
                                                : "对照采购单"}
                                        </Button>
                                    ) : null}
                                    {purchaseHref ? (
                                        <Button
                                            id={`${task.id}-source-open-purchase`}
                                            variant="ghost"
                                            size="xs"
                                            render={
                                                <Link href={purchaseHref} />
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
                            </div>
                        ) : null}
                    </section>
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
