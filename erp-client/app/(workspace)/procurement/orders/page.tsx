import { PagePulseBars } from "@/components/layout/page-pulse"
import type { Metadata } from "next"
import { Suspense } from "react"

import { PurchaseOrderCreateClient } from "./purchase-order-create-client"
import { PurchaseOrdersListPage } from "@/features/purchase-orders/pages/purchase-orders-list-page"

export const metadata: Metadata = {
    title: "采购单",
}

function PurchaseOrdersFallback() {
    return (
        <PagePulseBars
            bars={[
                "h-10 w-48 animate-pulse rounded-lg bg-muted",
                "h-24 animate-pulse rounded-lg bg-muted",
                "h-96 animate-pulse rounded-lg bg-muted",
            ]}
        />
    )
}

/**
 * SPA 壳：业务数据与筛选在客户端 TanStack Query 完成。
 *
 * 采购单、采购变更单与采购退货单均走通用 BPM 审批区；
 * 采购退货单审批通过后进入待执行（PENDING_EXECUTION）履约分工态。
 */
export default async function PurchaseOrdersPage({
    searchParams,
}: {
    searchParams: Promise<{
        mode?: string
        action?: string
        salesOrderId?: string
        workItemId?: string
    }>
}) {
    const params = await searchParams
    if (params.mode === "create" || params.action === "create") {
        return (
            <PurchaseOrderCreateClient
                initialSalesOrderId={params.salesOrderId}
                initialWorkItemId={params.workItemId}
            />
        )
    }

    return (
        <Suspense fallback={<PurchaseOrdersFallback />}>
            <PurchaseOrdersListPage />
        </Suspense>
    )
}
