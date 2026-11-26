"use client"

import { useMemo, useState } from "react"
import Link from "next/link"

import {
    BusinessEmptyState,
    BusinessFailureState,
    BusinessStatusBadge,
    DetailWorkspaceSection,
} from "@/components/business"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { StatusBadge } from "@/components/ui/status-badge"
import { useAccountProfileQuery } from "@/features/auth/queries"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/contracts"
import type {
    SalesReturnCaseRow,
    SalesReturnCaseStatus,
} from "@/features/sales-orders/api/sales-return-cases"
import {
    SalesReturnCompleteDialog,
    SalesReturnReshipDialog,
    SalesReturnVoidDialog,
    SalesReturnWarehouseInspectDialog,
} from "@/features/sales-orders/components/sales-return-case-action-dialogs"
import { SalesReturnCaseCreateDialog } from "@/features/sales-orders/components/sales-return-case-create-dialog"
import { useSalesReturnCasesQuery } from "@/features/sales-orders/hooks/use-sales-return-cases"
import {
    formatOccurredAt,
    formatQty,
    isPositiveQty,
} from "@/features/sales-orders/lib/acceptance-model"
import { toAutomationIdSegment } from "@/lib/automation-id"
import { hasPermission } from "@/lib/permissions"

export function SalesReturnCasesSection({
    order,
    statusFilter,
    returnNoSearch,
    showOrderLink = false,
}: {
    /** 传入销售单详情时按本单过滤并展示「登记履约异常 / 售后」入口；不传时用于全局售后处理列表。 */
    order?: SalesOrderDetailView
    statusFilter?: SalesReturnCaseStatus | ""
    returnNoSearch?: string
    showOrderLink?: boolean
}) {
    const profileQuery = useAccountProfileQuery()
    const permissions = profileQuery.data?.permissions
    const canList = hasPermission(permissions, "sales_return_case:list")
    const canCreate = hasPermission(permissions, "sales_return_case:create")
    const canReship = hasPermission(permissions, "sales_return_case:reship")
    const canInspect = hasPermission(permissions, "sales_return_case:inspect")
    const canComplete = hasPermission(permissions, "sales_return_case:complete")
    const canVoid = hasPermission(permissions, "sales_return_case:void")

    const query = useSalesReturnCasesQuery(
        {
            salesOrderId: order?.id,
            status: statusFilter,
            returnNo: returnNoSearch,
        },
        canList,
    )

    const [createOpen, setCreateOpen] = useState(false)
    const [reshipTarget, setReshipTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [inspectTarget, setInspectTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [completeTarget, setCompleteTarget] =
        useState<SalesReturnCaseRow | null>(null)
    const [voidTarget, setVoidTarget] = useState<SalesReturnCaseRow | null>(
        null,
    )
    const [banner, setBanner] = useState<string | null>(null)

    const lineLabels = useMemo(() => {
        const map = new Map<string, string>()
        if (order) {
            for (const line of order.lineItems) {
                map.set(line.id, line.name)
            }
        }
        return map
    }, [order])

    if (!canList) {
        return (
            <DetailWorkspaceSection width="form" title="履约异常与售后处理">
                <p className="text-xs text-muted-foreground">
                    当前账号没有查看售后处理单的权限。
                </p>
            </DetailWorkspaceSection>
        )
    }

    const items = query.data?.items ?? []

    return (
        <DetailWorkspaceSection
            width={order ? "form" : "full"}
            title="履约异常与售后处理"
            badge={
                items.length > 0 ? (
                    <span className="num text-xs text-muted-foreground">
                        共 {query.data?.total ?? items.length} 单
                    </span>
                ) : undefined
            }
            subtitle="短少、拒收、退货与服务不通过独立建单；补发完成后自动唤醒客户验收，退回公司仓由仓储验收合格后重新入库。"
            actions={
                order && canCreate && order.nature === "physical_service" ? (
                    <Button
                        id="sales-return-cases-open-create"
                        type="button"
                        size="sm"
                        onClick={() => setCreateOpen(true)}
                    >
                        登记履约异常 / 售后
                    </Button>
                ) : undefined
            }
        >
            <div className="space-y-3">
                {banner ? (
                    <Alert role="status">
                        <AlertTitle>操作已完成</AlertTitle>
                        <AlertDescription>{banner}</AlertDescription>
                    </Alert>
                ) : null}

                {query.isPending ? (
                    <p className="text-xs text-muted-foreground">
                        正在加载售后处理单…
                    </p>
                ) : query.isError ? (
                    <BusinessFailureState
                        title="售后处理单加载失败"
                        error={query.error}
                        action={
                            <Button
                                id="sales-return-cases-retry"
                                type="button"
                                size="sm"
                                variant="outline"
                                onClick={() => void query.refetch()}
                            >
                                重试
                            </Button>
                        }
                    />
                ) : items.length === 0 ? (
                    <BusinessEmptyState
                        kind="no-data"
                        title="暂无履约异常或售后处理单"
                        description={
                            order
                                ? "如客户反馈短少、拒收、破损退货或服务不通过，可在此登记处理单。"
                                : "当前筛选条件下没有待处理或历史售后单。"
                        }
                    />
                ) : (
                    <ul className="space-y-3">
                        {items.map((row) => {
                            const seg = toAutomationIdSegment(row.id)
                            const isTerminal =
                                row.status === "completed" ||
                                row.status === "voided"
                            const hasRemainingReship = row.lines.some((line) =>
                                isPositiveQty(line.remainingReshipQuantity),
                            )
                            const hasUninspected = row.lines.some(
                                (line) => line.receivedQuantity == null,
                            )
                            const hasAnyExecution = row.lines.some(
                                (line) =>
                                    line.receivedQuantity != null ||
                                    isPositiveQty(line.reshippedQuantity),
                            )
                            const showReship =
                                canReship &&
                                !isTerminal &&
                                row.resolutionMode === "reship" &&
                                hasRemainingReship
                            const showInspect =
                                canInspect &&
                                !isTerminal &&
                                row.returnRoute === "company_warehouse" &&
                                hasUninspected
                            const showComplete = canComplete && !isTerminal
                            const showVoid =
                                canVoid && !isTerminal && !hasAnyExecution

                            return (
                                <li
                                    key={row.id}
                                    id={`sales-return-case-${seg}`}
                                    className="rounded-lg border border-border/80 bg-card p-4 space-y-3"
                                >
                                    <div className="flex flex-wrap items-start justify-between gap-2">
                                        <div className="min-w-0 space-y-1">
                                            <div className="flex flex-wrap items-center gap-1.5">
                                                <span className="num font-mono text-body-compact font-semibold text-foreground">
                                                    {row.returnNo}
                                                </span>
                                                <StatusBadge
                                                    tone={
                                                        row.resolutionMode ===
                                                        "reship"
                                                            ? "info"
                                                            : "warning"
                                                    }
                                                    label={
                                                        row.resolutionModeLabel
                                                    }
                                                />
                                                <StatusBadge
                                                    tone="neutral"
                                                    appearance="quiet"
                                                    label={row.caseTypeLabel}
                                                />
                                                <StatusBadge
                                                    tone="neutral"
                                                    appearance="quiet"
                                                    label={row.returnRouteLabel}
                                                />
                                                <BusinessStatusBadge
                                                    context="list"
                                                    label={row.statusLabel}
                                                    tone={row.statusTone}
                                                />
                                            </div>
                                            <p className="text-xs text-muted-foreground">
                                                发现时间{" "}
                                                {formatOccurredAt(
                                                    new Date(
                                                        row.discoveredAt * 1000,
                                                    ).toISOString(),
                                                )}
                                                {showOrderLink ? (
                                                    <>
                                                        {" · "}
                                                        <Link
                                                            href={`/sales/orders/${encodeURIComponent(row.salesOrderId)}?section=returns`}
                                                            className="text-primary underline-offset-2 hover:underline"
                                                        >
                                                            查看原销售单
                                                        </Link>
                                                    </>
                                                ) : null}
                                            </p>
                                        </div>

                                        <div className="flex flex-wrap items-center gap-1.5">
                                            {showInspect ? (
                                                <Button
                                                    id={`sales-return-case-${seg}-inspect`}
                                                    type="button"
                                                    size="xs"
                                                    variant="secondary"
                                                    onClick={() =>
                                                        setInspectTarget(row)
                                                    }
                                                >
                                                    仓储退货验收
                                                </Button>
                                            ) : null}
                                            {showReship ? (
                                                <Button
                                                    id={`sales-return-case-${seg}-reship`}
                                                    type="button"
                                                    size="xs"
                                                    onClick={() =>
                                                        setReshipTarget(row)
                                                    }
                                                >
                                                    执行补发 / 重做
                                                </Button>
                                            ) : null}
                                            {showComplete ? (
                                                <Button
                                                    id={`sales-return-case-${seg}-complete`}
                                                    type="button"
                                                    size="xs"
                                                    variant="outline"
                                                    onClick={() =>
                                                        setCompleteTarget(row)
                                                    }
                                                >
                                                    确认结案
                                                </Button>
                                            ) : null}
                                            {showVoid ? (
                                                <Button
                                                    id={`sales-return-case-${seg}-void`}
                                                    type="button"
                                                    size="xs"
                                                    variant="ghost"
                                                    className="text-destructive hover:text-destructive"
                                                    onClick={() =>
                                                        setVoidTarget(row)
                                                    }
                                                >
                                                    作废
                                                </Button>
                                            ) : null}
                                        </div>
                                    </div>

                                    <p className="rounded-md bg-surface-sunken/60 px-3 py-2 text-xs text-foreground">
                                        {row.reason}
                                    </p>

                                    <ul className="divide-y divide-border/50 rounded-md border border-border/60 bg-surface-sunken/30 px-3 py-1 text-xs">
                                        {row.lines.map((line) => (
                                            <li
                                                key={line.id}
                                                className="flex flex-wrap items-center justify-between gap-2 py-1.5"
                                            >
                                                <span className="font-medium text-foreground">
                                                    {lineLabels.get(
                                                        line.salesOrderLineId,
                                                    ) || "销售明细"}
                                                </span>
                                                <span className="num flex flex-wrap items-center gap-x-3 gap-y-0.5 text-muted-foreground">
                                                    <span>
                                                        申请{" "}
                                                        <strong className="font-medium text-foreground">
                                                            {formatQty(
                                                                line.requestedQuantity,
                                                            )}
                                                        </strong>
                                                    </span>
                                                    {row.resolutionMode ===
                                                    "reship" ? (
                                                        <span>
                                                            已补{" "}
                                                            <strong className="font-medium text-foreground">
                                                                {formatQty(
                                                                    line.reshippedQuantity,
                                                                )}
                                                            </strong>{" "}
                                                            / 剩余{" "}
                                                            {formatQty(
                                                                line.remainingReshipQuantity,
                                                            )}
                                                        </span>
                                                    ) : null}
                                                    {line.receivedQuantity !=
                                                    null ? (
                                                        <span>
                                                            仓储实收{" "}
                                                            <strong className="font-medium text-foreground">
                                                                {formatQty(
                                                                    line.receivedQuantity,
                                                                )}
                                                            </strong>
                                                            {line.qualityResult
                                                                ? `（${line.qualityResult === "qualified" ? "合格" : "不合格"}，入库 ${formatQty(line.restockableQuantity ?? "0")}）`
                                                                : ""}
                                                        </span>
                                                    ) : null}
                                                </span>
                                            </li>
                                        ))}
                                    </ul>
                                </li>
                            )
                        })}
                    </ul>
                )}
            </div>

            {order ? (
                <SalesReturnCaseCreateDialog
                    open={createOpen}
                    onOpenChange={setCreateOpen}
                    order={order}
                    onCreated={(created) =>
                        setBanner(`已创建处理单 ${created.returnNo}。`)
                    }
                />
            ) : null}

            <SalesReturnReshipDialog
                target={reshipTarget}
                lineLabels={lineLabels}
                onClose={() => setReshipTarget(null)}
                onSucceeded={(updated) =>
                    setBanner(
                        `${updated.returnNo} 已完成补发/重做，并已唤醒销售客户验收待办。`,
                    )
                }
            />

            <SalesReturnWarehouseInspectDialog
                target={inspectTarget}
                lineLabels={lineLabels}
                onClose={() => setInspectTarget(null)}
                onSucceeded={(updated) =>
                    setBanner(
                        `${updated.returnNo} 已完成仓储退货验收与入库登记。`,
                    )
                }
            />

            <SalesReturnCompleteDialog
                target={completeTarget}
                onClose={() => setCompleteTarget(null)}
                onSucceeded={(updated) =>
                    setBanner(`${updated.returnNo} 已确认结案。`)
                }
            />

            <SalesReturnVoidDialog
                target={voidTarget}
                onClose={() => setVoidTarget(null)}
                onSucceeded={(updated) =>
                    setBanner(
                        `${updated.returnNo} 已作废，原交付批次已恢复待验额度。`,
                    )
                }
            />
        </DetailWorkspaceSection>
    )
}
