/** Backend DTO shapes (snake_case; amounts as strings). */

import type { DocumentApprovalViewDto } from "@/features/approval-workflow/types"

export type BackendReceivableEntry = {
    id: string
    entry_type: string
    direction: "increase" | "decrease"
    amount: string
    due_date: string
    source_document_id: string
    source_sequence: number
    posted_at: number
    offset_total: string
    receipt_available?: string | null
    receipt_reserved?: string | null
}

export type BackendReceivableAccount = {
    id: string
    sales_order_id: string
    sales_order_no: string
    sales_order_revision_no?: number
    sales_order_snapshot_at?: number
    current_sales_order_revision_id?: string
    account_seq: number
    customer_id: string
    customer_name: string
    counterparty_party_id: string
    counterparty_party_name?: string | null
    gross_total: string | null
    settled_total: string | null
    open_total: string | null
    over_settled_total?: string | null
    invoiceable_total: string | null
    invoiced_total: string | null
    open_invoiceable_total?: string | null
    over_invoiced_total?: string | null
    status: string
    version: number
    created_at: number
    permission_limited?: boolean
    entries?: BackendReceivableEntry[]
}

export type BackendReceiptAllocation = {
    id: string
    allocation_seq: number
    allocation_action: "apply" | "reverse"
    receivable_entry_id: string
    allocated_amount: string
    allocated_at: number
    reverses_allocation_id?: string | null
}

export type BackendCustomerReceipt = {
    id: string
    receipt_no: string
    status: string
    counterparty_party_id: string
    counterparty_party_name?: string | null
    customer_id?: string | null
    customer_name?: string | null
    received_at: number
    amount: string
    bank_reference?: string | null
    permission_limited?: boolean
    version: number
    created_at: number
    allocated_total: string
    unallocated_amount: string
    pending_allocations?: {
        receivable_entry_id: string
        allocated_amount: string
    }[]
    allocations: BackendReceiptAllocation[]
    approval?: DocumentApprovalViewDto | null
}

export type BackendInvoiceAllocation = {
    id: string
    allocation_seq: number
    allocation_action: "apply" | "reverse"
    receivable_account_id: string
    allocated_gross_amount: string
    allocated_net_amount: string | null
    allocated_tax_amount: string | null
    reverses_allocation_id?: string | null
}

/** CustomerRefund 为 PROCESS_REQUIRED：创建/详情 DTO 必须携带只读审批绑定。 */
export type BackendCustomerRefund = {
    id: string
    refund_no: string
    status: string
    sales_return_case_id?: string | null
    sales_return_no?: string | null
    sales_order_id?: string | null
    customer_id: string
    original_receipt_id?: string | null
    original_receivable_entry_id?: string | null
    reason_code?: string | null
    reason_text: string
    amount: string
    handled_by: string
    reviewed_by: string
    occurred_at: number
    version: number
    created_at: number
    approval?: DocumentApprovalViewDto | null
}

/** ReceiptReversal 为 PROCESS_REQUIRED：创建/详情 DTO 必须携带只读审批绑定。 */
export type BackendReceiptReversal = {
    id: string
    reversal_no: string
    status: string
    original_customer_receipt_id: string
    reason_code?: string | null
    reason_text: string
    amount: string
    handled_by: string
    reviewed_by: string
    occurred_at: number
    version: number
    created_at: number
    approval?: DocumentApprovalViewDto | null
}

/** Invoice 为 NO_APPROVAL：创建/详情 DTO 不得携带审批绑定。 */
export type BackendInvoice = {
    id: string
    invoice_direction: string
    invoice_kind: "blue" | "red"
    party_id: string
    invoice_code?: string | null
    invoice_no: string | null
    invoice_date: string | null
    gross_amount: string
    net_amount: string | null
    tax_amount: string | null
    rounding_adjustment_amount: string
    rounding_reason?: string | null
    original_invoice_id?: string | null
    status: string
    version: number
    created_at: number
    allocated_total: string
    unallocated_amount: string
    allocations: BackendInvoiceAllocation[]
}
