/** 客户对象中心关联业务与应收汇总的 Wire 合同与金额规范化。 */

import { compactFixed, parseDecimal } from "@/lib/fixed-decimal"

export interface BackendCustomerCenterRelatedContract {
    id: string
    contract_no: string
    status: "EFFECTIVE" | "TERMINATED" | "EXPIRED"
}

export interface BackendCustomerCenterRelatedSalesOrder {
    id: string
    order_no: string
    commercial_status: "DRAFT" | "PENDING_REVIEW" | "EFFECTIVE" | "VOIDED"
    close_status: "NOT_SATISFIED" | "CLOSEABLE" | "CLOSED"
    created_at: number
}

export interface BackendCustomerCenterRelated {
    active_contract_count: number
    in_progress_sales_order_count: number
    contracts: BackendCustomerCenterRelatedContract[]
    sales_orders: BackendCustomerCenterRelatedSalesOrder[]
    projected_at: number
}

export interface BackendCustomerCenterReceivable {
    receivable_balance: string
    overdue_amount: string
    open_invoiceable_total: string
    earliest_overdue_date: string | null
    projected_at: number
}

function normalizeReceivableAmount(value: string): string {
    const normalized = compactFixed(value.trim())
    parseDecimal(normalized, { maxScale: 2 })
    return normalized
}

export function normalizeCustomerCenterReceivable(
    data: BackendCustomerCenterReceivable,
): BackendCustomerCenterReceivable {
    return {
        ...data,
        receivable_balance: normalizeReceivableAmount(data.receivable_balance),
        overdue_amount: normalizeReceivableAmount(data.overdue_amount),
        open_invoiceable_total: normalizeReceivableAmount(
            data.open_invoiceable_total,
        ),
    }
}
