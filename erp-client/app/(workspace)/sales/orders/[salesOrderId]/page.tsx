import type { Metadata } from "next"
import { Suspense } from "react"

import { DetailWorkspaceSkeleton } from "@/components/business"
import { SalesOrderDetailPage } from "@/features/sales-orders/pages/sales-order-detail-page"

export const metadata: Metadata = {
    title: "销售单详情",
}

/**
 * SPA 壳：销售单详情由客户端取数。
 *
 * 实物/卡券销售单、销售变更单与销售退货/售后单均走通用 BPM 审批区；
 * 售后单审批通过后流转至待仓储验收 / 待采购处理 / 待财务处理等履约分工态。
 */

export default async function Page({
    params,
    searchParams,
}: {
    params: Promise<{ salesOrderId: string }>
    searchParams: Promise<{ section?: string; mode?: string }>
}) {
    const { salesOrderId } = await params
    const { section } = await searchParams
    return (
        <Suspense
            fallback={
                <DetailWorkspaceSkeleton
                    title="销售单"
                    description="正在加载销售单…"
                    summary
                    sidebar
                />
            }
        >
            <SalesOrderDetailPage
                key={salesOrderId}
                salesOrderId={salesOrderId}
                section={section}
            />
        </Suspense>
    )
}
