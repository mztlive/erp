import { PagePulseBars } from "@/components/layout/page-pulse"
import type { Metadata } from "next"
import { Suspense } from "react"

import { SalesOrdersListPage } from "@/features/sales-orders/pages/sales-orders-list-page"
import { SalesOrderCreatePage } from "@/features/sales-orders/pages/sales-order-create-page"

export const metadata: Metadata = {
    title: "销售单",
}

function SalesOrdersListFallback() {
    return (
        <PagePulseBars
            bars={[
                "h-10 w-56 animate-pulse rounded-lg bg-muted",
                "h-16 animate-pulse rounded-xl bg-muted",
                "h-24 animate-pulse rounded-lg bg-muted",
                "h-72 animate-pulse rounded-lg bg-muted",
            ]}
        />
    )
}

/**
 * SPA 壳：URL 查询由客户端恢复 mode / nature / customerId 等。
 * 业务数据不在服务端 fetch。
 *
 * 实物/卡券销售单、销售变更单与销售退货/售后单均走通用 BPM 审批区。
 */
export default async function SalesOrdersPage({
    searchParams,
}: {
    searchParams: Promise<{
        search?: string
        nature?: string
        businessType?: string
        mode?: string
        customerId?: string
        contractId?: string
        contractRevisionId?: string
        selectionProposalId?: string
        inquiryId?: string
        round?: string
        salesOrderId?: string
    }>
}) {
    const params = await searchParams
    const { nature, businessType } = params
    const requestedNature = nature ?? businessType?.toLowerCase()
    const initialNature =
        requestedNature === "card_voucher" || requestedNature === "voucher"
            ? "card_voucher"
            : requestedNature === "physical_service" ||
                requestedNature === "goods_service"
              ? "physical_service"
              : "all"

    if (params.mode === "create") {
        return (
            <SalesOrderCreatePage
                initialCustomerId={params.customerId}
                initialContractId={params.contractId}
                initialContractRevisionId={params.contractRevisionId}
                initialNature={
                    initialNature === "card_voucher"
                        ? "card_voucher"
                        : "physical_service"
                }
                initialSalesOrderId={params.salesOrderId}
                initialSelectionProposalId={params.selectionProposalId}
                initialInquiryId={params.inquiryId}
                initialInquiryRound={
                    params.round && /^\d+$/.test(params.round)
                        ? parseInt(params.round, 10)
                        : undefined
                }
            />
        )
    }

    return (
        <Suspense fallback={<SalesOrdersListFallback />}>
            <SalesOrdersListPage />
        </Suspense>
    )
}
