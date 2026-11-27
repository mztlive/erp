import type { DocumentApprovalViewDto } from "@/features/approval-workflow/types"

/**
 * 采购退货单 · 后端 wire 类型（真实 HTTP 响应形状）。
 */

export type BackendPurchaseReturnLine = {
    id: string
    purchase_order_revision_line_id: string
    return_quantity: string
    warehouse_id?: string | null
    reference_unit_cost_gross?: string | null
    line_debit_amount?: string | null
}

export type BackendPurchaseReturnOrder = {
    id: string
    purchase_return_no: string
    purchase_order_id: string
    purchase_order_no?: string | null
    supplier_name?: string | null
    sales_return_case_id?: string | null
    sales_return_no?: string | null
    return_mode: string
    status: string
    version: number
    created_at: number
    void_reason?: string | null
    outbound_note?: string | null
    completion_note?: string | null
    approval_subject_version?: number
    debit_amount?: string | null
    amount_adjustment_reason?: string | null
    supplier_confirmation?: string | null
    debit_posted_amount?: string | null
    debit_posted_at?: number | null
    approval?: DocumentApprovalViewDto | null
    lines: BackendPurchaseReturnLine[]
}

export type BackendPurchaseReturnOrderPage = {
    items: BackendPurchaseReturnOrder[]
    total: number
    page?: number
    page_size?: number
    empty_reason?: string | null
    scope_version?: string
    policy_version?: number
    organization_version?: number
    scope_summary?: string
}
