"use client"

import { useQuery } from "@tanstack/react-query"
import { RotateCcwIcon } from "lucide-react"

import {
    BusinessFailureState,
    DetailWorkspaceSection,
} from "@/components/business"
import { Button } from "@/components/ui/button"
import { Skeleton } from "@/components/ui/skeleton"
import { fetchCustomerAcceptanceWorkspace } from "@/features/sales-orders/api/acceptance"
import type { SalesOrderDetailView } from "@/features/sales-orders/api/sales-orders"
import { salesOrderKeys } from "@/features/sales-orders/hooks/queries"
import {
    buildOrderProgress,
    isPositiveQty,
} from "@/features/sales-orders/lib/acceptance-model"
import type { AcceptanceHistoryItem } from "@/features/sales-orders/lib/acceptance-types"
import { AcceptanceHistoryList } from "./acceptance-history-list"
import {
    AcceptanceProgressTable,
    AcceptanceSummaryMetrics,
} from "./acceptance-progress-table"

/** 验收查阅不消费登记 URL，也不挂载登记或冲正表单；与可操作态共用纯白详情布局。 */
export function AcceptancePanel({
    order,
    canCreateReturn = false,
    activeReturnLineCounts,
    onReportException,
    onCreateReturnFromAcceptance,
}: {
    order: SalesOrderDetailView
    canCreateReturn?: boolean
    activeReturnLineCounts?: ReadonlyMap<string, number>
    onReportException?: () => void
    onCreateReturnFromAcceptance?: (item: AcceptanceHistoryItem) => void
}) {
    const query = useQuery({
        queryKey: [...salesOrderKeys.acceptanceRoot(order.id), "readonly"],
        staleTime: 0,
        queryFn: () =>
            fetchCustomerAcceptanceWorkspace({ salesOrderId: order.id }),
    })
    if (query.isPending)
        return (
            <DetailWorkspaceSection width="form">
                <div className="@container space-y-4" aria-busy="true">
                    <span className="sr-only">正在加载验收记录…</span>
                    <div className="grid grid-cols-1 gap-4 @sm:grid-cols-3">
                        <Skeleton className="h-14 w-full rounded-md" />
                        <Skeleton className="h-14 w-full rounded-md" />
                        <Skeleton className="h-14 w-full rounded-md" />
                    </div>
                    <Skeleton className="h-32 w-full rounded-md" />
                </div>
            </DetailWorkspaceSection>
        )
    if (query.isError)
        return (
            <DetailWorkspaceSection width="form">
                <BusinessFailureState
                    id="sales-order-acceptance-retry"
                    title="验收记录加载失败"
                    error={query.error}
                    onRetry={() => void query.refetch()}
                />
            </DetailWorkspaceSection>
        )
    if (!query.data)
        return (
            <DetailWorkspaceSection width="form">
                <p className="text-xs text-muted-foreground">
                    当前未查到可查看的验收记录。
                </p>
            </DetailWorkspaceSection>
        )
    const progress = buildOrderProgress(query.data.salesLines)
    const hasDelivered = progress.lines.some((line) =>
        isPositiveQty(line.deliveredQuantity),
    )
    const pendingHint =
        progress.pendingFactCount > 0
            ? `还有 ${progress.pendingFactCount} 批待客户验收，由${order.ownerName || "负责销售"}登记。`
            : undefined

    return (
        <>
            <AcceptanceSummaryMetrics progress={progress} />

            <AcceptanceProgressTable
                surface="detail"
                progress={progress}
                activeReturnLineCounts={activeReturnLineCounts}
                showSummary={false}
                pendingHint={pendingHint}
                actions={
                    canCreateReturn && onReportException && hasDelivered ? (
                        <Button
                            id="sales-order-acceptance-report-exception"
                            type="button"
                            size="sm"
                            variant="outline"
                            onClick={onReportException}
                        >
                            <RotateCcwIcon
                                data-icon="inline-start"
                                aria-hidden="true"
                            />
                            登记履约异常 / 售后
                        </Button>
                    ) : undefined
                }
            />

            <AcceptanceHistoryList
                surface="detail"
                history={query.data.history}
                canReverse={false}
                onReverse={() => undefined}
                canCreateReturn={
                    canCreateReturn && Boolean(onCreateReturnFromAcceptance)
                }
                onCreateReturn={onCreateReturnFromAcceptance}
                showGuidance={false}
            />
        </>
    )
}
