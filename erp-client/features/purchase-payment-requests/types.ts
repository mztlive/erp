import type { DocumentApprovalViewDto } from "@/features/approval-workflow/types"

export type RequestStatus =
    | "draft"
    | "in_approval"
    | "approved"
    | "partially_paid"
    | "paid"
    | "rejected"
    | "withdrawn"
    | "closed"

export type PaymentRecipient = {
    bank_account_id: string
    version: number
    account_name: string
    bank_name: string
    bank_branch_name?: string | null
    bank_routing_number?: string | null
    account_number_masked: string
}

export type PaymentExecutionMethod =
    | { type: "bank_transfer" }
    | { type: "supplier_deposit"; account_id: string }
export type PaymentDepositAccount = {
    account_id: string
    identity: {
        payer_party_id: string
        supplier_id: string
        external_account_ref: string
        currency: "CNY"
    }
}
export type DepositAccountOption = { id: string; label: string }

export type PaymentCandidate = {
    payable_account_id: string
    purchase_order_id: string
    purchase_order_no: string
    purchase_version: number
    prepayment_gap?: string | null
    payment_term_code?: string
    prepay_gate?: boolean
    purchase_summary?: string
    supplier_id: string
    supplier_name: string
    our_company_id: string
    our_company_name: string
    payment_term_name: string
    total_amount: string
    paid_amount: string
    open_amount: string
    reserved_amount: string
    available_amount: string
    payment_recipient?: PaymentRecipient | null
    bank_accounts: PaymentRecipient[]
    deposit_accounts?: DepositAccountOption[]
}

export type SalesSourceLink = {
    sales_order_id: string
    sales_revision_id: string
    sales_order_no?: string
    revision_no?: number
    customer_name?: string
    payer_party_id?: string
    payer_party_name?: string
}

export type SalesFinancialSummary = {
    sales_order_id: string
    sales_revision_id: string
    payment_term_code?: string | null
    payment_term_name?: string | null
    has_receivable_accounts: boolean
    receivable_gross_total: string
    received_total: string
    receivable_open_total: string
    sales_invoiced_total: string
}

export type RequestLine = PaymentCandidate & {
    purchase_items: PurchaseSnapshot["items"]
    purchase_type?: string
    fulfillment_responsibility?: string
    purchase_totals?: { gross: string; net: string; tax: string }
    sales_sources?: SalesSourceLink[]
    requested_amount: string
    paid_amount: string
    closed_amount: string
    unpaid_amount: string
    current_open_amount?: string
    current_total_amount?: string
    current_settled_amount?: string
    current_reserved_amount?: string
    current_invoiceable_total?: string
    current_invoiced_total?: string
    current_open_invoiceable_total?: string
    current_fulfillment?: string
    source_paid_amount: string
    source_changed?: boolean
    payable_entries: { id: string; open_total: string }[]
}

export type RequestAttachment = {
    file_asset_id: string
    file_name: string
    content_type?: string
}
export type PaymentRequest = {
    approval_instance_id?: string | null
    id: string
    request_no: string
    version: number
    submission_version: number
    status: RequestStatus
    supplier_id: string
    supplier_name: string
    our_company_id: string
    our_company_name: string
    payment_recipient: PaymentRecipient | null
    execution_method: PaymentExecutionMethod
    deposit_account?: PaymentDepositAccount | null
    applicant_name: string
    desired_payment_date: string
    description: string
    total_amount: string
    paid_amount: string
    unpaid_amount: string
    closed_amount: string
    close_reason?: string
    withdraw_reason?: string
    lines: RequestLine[]
    /** 本申请上传的附件，编辑时不回写展示材料中的采购、销售来源附件。 */
    attachment_ids: string[]
    attachments: RequestAttachment[]
    approval?: DocumentApprovalViewDto | null
    allowed_actions: string[]
    credit_uses: {
        id: string
        payable_account_id: string
        amount: string
        created_at: number
    }[]
    payments: RequestPaymentRecord[]
    review_lines?: PaymentReviewLine[]
    /** 详情与任务上下文直接附带的冻结采购单预览。 */
    purchase_previews?: RequestMaterials["purchases"]
    /** 详情与任务上下文直接附带的冻结销售单预览。 */
    sales_previews?: SalesSnapshot[]
    /** 关联销售单的实时客户回款、销项开票与销售付款条件汇总。 */
    sales_summaries?: SalesFinancialSummary[]
    /** 详情接口实时返回的该供应商生效脱敏收款账户（含最新联行号与版本），不依赖来源采购单余额。 */
    supplier_bank_accounts?: PaymentRecipient[]
    /** 详情接口实时返回的同主体同供应商生效预存款账户候选。 */
    supplier_deposit_accounts?: DepositAccountOption[]
    materials?: RequestMaterials
}

/** 当前采购范围内的核销与占用，不包含其他采购金额或回单权限。 */
export type PaymentReviewLine = {
    payable_account_id: string
    due_dates: string[]
    settlements: {
        id: string
        payment_id?: string | null
        document_no?: string | null
        method_label: string
        occurred_at: number
        amount: string
        reversed_amount: string
        effective_amount: string
    }[]
    other_requests: {
        request_id: string
        request_no: string
        created_at: number
        status: RequestStatus
        amount: string
    }[]
}

export type RequestPaymentRecord = {
    payment_id: string
    payment_no: string
    paid_at: number
    amount: string
    reversed_amount: string
    effective_amount: string
    allocations: { payable_account_id: string; amount: string }[]
    receipt?: RequestAttachment | null
}

export type RequestDraftInput = {
    supplier_id: string
    desired_payment_date: string
    description: string
    bank_account_id?: string
    bank_account_version?: number
    execution_method?: PaymentExecutionMethod
    lines: { payable_account_id: string; amount: string }[]
    attachment_ids: string[]
}
export type RequestCommand = {
    resubmission_reason?: string
    expected_version: number
    idempotency_key: string
    reason?: string
}
export type PaymentInput = {
    requestId: string
    expectedVersion: number
    workItemId: string
    expectedTaskVersion: string
    amount: string
    paidAt: string
    bankReference: string
    receipt: File
    lines: { payable_account_id: string; amount: string }[]
    allocations: { payable_entry_id: string; allocated_amount: string }[]
    idempotencyKey: string
    supplierId: string
}
export type RequestMaterials = {
    sales: SalesSnapshot[]
    purchases: {
        purchase_order_id: string
        purchase_order_no: string
        version: number
        snapshot: PurchaseSnapshot
    }[]
}
export type SalesSnapshot = {
    sales_order_id: string
    sales_order_no: string
    status?: string
    revision_id: string
    revision_no: number
    customer_name: string
    sales_owner_name?: string | null
    contract_no?: string | null
    totals: { gross: string; net: string; tax: string }
    lines: {
        sales_order_revision_line_id: string
        sales_order_line_id?: string
        line_no: number
        item_name: string
        specification?: string | null
        quantity: string
        unit: string
        unit_price_gross: string
        gross_amount: string
    }[]
    materials: (RequestAttachment & { kind?: string })[]
    materials_unavailable?: boolean
}
export type PurchaseSnapshotItem = {
    id: string
    line_no?: number
    line_type?: string
    item_name: string
    spec?: string
    quantity: string
    unit?: string
    unit_price: string
    input_tax_rate?: string | null
    net_amount?: string
    tax_amount?: string
    amount: string
    expected_delivery_date?: string | null
    sales_order_line_id?: string | null
    sales_order_revision_line_id?: string | null
    allocated_quantity?: string | null
    expense_category?: string | null
    expense_description?: string | null
}
export type PurchaseSnapshot = {
    supplier_name: string
    our_company_name: string
    payment_term_name: string
    purchase_type?: string
    fulfillment_responsibility?: string
    total_amount: string
    totals?: { gross: string; net: string; tax: string }
    items: PurchaseSnapshotItem[]
}

export type PaymentSourceInspectTarget = {
    mode: "compare" | "purchase" | "sales"
    purchaseOrderId?: string
    salesRevisionId?: string
    openPaper?: boolean
}

export type PaymentTaskContext = {
    subjectVersion?: string
    approvalProcessInstanceId?: string
    workItemId: string
    taskVersion: string
    workItemType: string
    businessObjectId: string
    allowedActions: readonly string[]
}

export type PaymentRejectionNoticeInfo = {
    rejector?: string
    node?: string
    rejectedAt?: { dateTime: string; label: string }
    reason?: string
    loading?: boolean
    isError?: boolean
    isFetching?: boolean
    onRetry?: () => void
}

/** 当前任务经敏感权限及账户版本验证后的收款资料，仅在读取期间使用。 */
export type RevealedPaymentRecipient = {
    bank_account_id: string
    account_name: string
    account_number: string
    bank_name: string
    bank_branch_name: string | null
    bank_routing_number: string | null
}
