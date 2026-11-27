import type { Metadata } from "next"
import { Suspense } from "react"

import { DetailWorkspaceSkeleton } from "@/components/business"
import { PurchaseOrderDetailPage } from "@/features/purchase-orders/pages/purchase-order-detail-page"

export const metadata: Metadata = {
    title: "采购单详情",
}

/**
 * 采购单对象页壳。审批任务从 URL `workItemId` 进入；
 * 采购变更单由 `changeOrderId` 或任务对象类型定位，业务取数在客户端完成。
 *
 * 采购单、采购变更单与采购退货单均走通用 BPM 审批区；
 * 采购退货单终审通过后进入待执行（PENDING_EXECUTION）履约分工态。
 */
export default async function PurchaseOrderObjectPage({
    params,
    searchParams,
}: {
    params: Promise<{ purchaseOrderId: string }>
    searchParams: Promise<{
        section?: string
        mode?: string
        workItemId?: string
        changeOrderId?: string
    }>
}) {
    const { purchaseOrderId } = await params
    const { section, mode, workItemId, changeOrderId } = await searchParams
    return (
        <Suspense
            fallback={
                <DetailWorkspaceSkeleton title="采购单" summary sidebar />
            }
        >
            <PurchaseOrderDetailPage
                key={`${purchaseOrderId}-${workItemId ?? ""}-${changeOrderId ?? ""}`}
                purchaseOrderId={purchaseOrderId}
                section={section}
                mode={mode}
                workItemId={workItemId}
                changeOrderId={changeOrderId}
            />
        </Suspense>
    )
}
