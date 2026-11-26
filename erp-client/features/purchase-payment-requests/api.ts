import type {
    CandidateFilters,
    CandidateListQuery,
} from "./lib/candidate-list-query"
import type { RequestListQuery } from "./lib/list-query"
import {
    apiGet,
    apiGetBlob,
    apiPost,
    apiPostForm,
    apiPut,
    type Page,
} from "@/lib/api"
import { paymentTermLabel } from "@/lib/business-options"
import { downloadBlob } from "@/lib/download-blob"
import { BANK_RECEIPT_PENDING_REFERENCE } from "@/features/supplier-payables/lib/allocation-model"
import { subtractFixed, sumFixed } from "@/lib/fixed-decimal"
import type { DocumentApprovalViewDto } from "@/features/approval-workflow/types"
import type {
    PaymentCandidate,
    RevealedPaymentRecipient,
    PaymentExecutionMethod,
    PaymentDepositAccount,
    DepositAccountOption,
    PaymentInput,
    PaymentRecipient,
    PaymentRequest,
    RequestAttachment,
    RequestCommand,
    RequestDraftInput,
    RequestMaterials,
    RequestPaymentRecord,
    RequestStatus,
    SalesFinancialSummary,
    SalesSnapshot,
    PurchaseSnapshot,
    PurchaseSnapshotItem,
} from "./types"

const ROOT = "/admin/purchase-payment-requests"
const moneyOptions = { maxScale: 2, outputScale: 2 } as const
type PaymentTerms = {
    payment_term_name?: string
    payment_term_code?: string
    prepay_gate?: boolean
    prepay_minimum_amount?: string | null
    prepay_minimum_ratio?: string | null
}
function termLabel(terms: PaymentTerms) {
    return (
        terms.payment_term_name ||
        (terms.payment_term_code
            ? paymentTermLabel(terms.payment_term_code)
            : "未标注付款条件")
    )
}
type BankAccount = {
    id: string
    version: number
    account_name: string
    bank_name: string
    bank_branch_name?: string | null
    bank_routing_number?: string | null
    account_number_masked: string
    is_default?: boolean
}
type CandidateDto = {
    purchase_summary?: string
    prepayment_gap?: string | null
    payable_account_id: string
    purchase_order_id: string
    purchase_no: string
    purchase_revision_id: string
    supplier_id: string
    supplier_name: string
    payer_party_id: string
    payer_party_name: string
    gross_total: string
    settled_total: string
    open_total: string
    reserved_total: string
    available_total: string
    payment_terms: PaymentTerms
    bank_accounts: BankAccount[]
    deposit_accounts?: DepositAccountOption[]
}
type PurchasePreviewLineDto = {
    line_id: string
    line_no?: number
    line_type?: string
    product_name?: string | null
    specification?: string | null
    quantity?: string | null
    base_unit_code?: string | null
    unit_cost_gross?: string | null
    input_tax_rate?: string | null
    gross_amount: string
    net_amount?: string
    tax_amount?: string
    expected_delivery_date?: string | null
    sales_order_line_id?: string | null
    sales_order_revision_line_id?: string | null
    allocated_quantity?: string | null
    expense?: {
        category?: string | null
        description?: string | null
    } | null
}
type PurchasePreviewDto = {
    purchase_order_id: string
    purchase_no: string
    revision_id: string
    revision_no: number
    supplier_name: string
    purchase_type?: string
    fulfillment_responsibility?: string
    payment_term_snapshot: PaymentTerms
    totals: { gross: string; net: string; tax: string }
    lines: PurchasePreviewLineDto[]
}
type RequestLineSalesSourceDto = {
    sales_order_id: string
    sales_revision_id: string
    customer_id?: string
    payer_party_id?: string
    payer_party_name?: string
    preview?: Partial<SalesSnapshot>
}
type RequestLineDto = {
    payable_account_id: string
    purchase_order_id: string
    purchase_revision_id: string
    requested_amount: string
    paid_amount: string
    closed_amount: string
    gross_total: string
    settled_total: string
    open_total: string
    other_reserved_total: string
    payment_terms: PaymentTerms
    source_snapshot: {
        purchase_preview: PurchasePreviewDto
        sales_sources?: RequestLineSalesSourceDto[]
        allowed_attachment_ids: string[]
    }
}
type RequestDto = {
    id: string
    version: number
    submission_version: number
    request_no: string
    status: RequestStatus
    supplier_id: string
    supplier_name?: string
    payer_party_id: string
    payer_party_name: string
    created_by_name?: string
    payee_account?: {
        account_id: string
        version: number
        account_name: string
        bank_name: string
        masked_account_number: string
    } | null
    payee_bank_meta?: {
        bank_account_id: string
        bank_branch_name?: string | null
        bank_routing_number?: string | null
    } | null
    deposit_account?: PaymentDepositAccount | null
    data: {
        supplier_id: string
        execution_method?: PaymentExecutionMethod
        payee_bank_account_id?: string
        desired_payment_date: string
        reason: string
        attachment_ids: string[]
    }
    total_amount: string
    last_reason?: string | null
    lines: RequestLineDto[]
    approval_instance_id?: string | null
    approval?: DocumentApprovalViewDto | null
    allowed_actions?: string[]
    purchase_previews?: PurchasePreviewDto[]
    sales_previews?: SalesSnapshot[]
    sales_summaries?: SalesFinancialSummary[]
    attachments?: RequestAttachment[]
    credit_uses?: PaymentRequest["credit_uses"]
    payments?: RequestPaymentRecord[]
    review_lines?: PaymentRequest["review_lines"]
    supplier_bank_accounts?: BankAccount[]
    supplier_deposit_accounts?: DepositAccountOption[]
    current_lines?: {
        purchase_order_id: string
        current_open_total: string
        current_gross_total: string
        current_settled_total: string
        current_reserved_total: string
        current_invoiceable_total?: string
        current_invoiced_total?: string
        current_open_invoiceable_total?: string
        receiving_progress: string
        source_changed: boolean
        payable_entries: { id: string; open_total: string }[]
    }[]
}

const EXPENSE_CATEGORY_LABELS: Record<string, string> = {
    logistics: "物流",
    LOGISTICS: "物流",
    printing: "印刷",
    PRINTING: "印刷",
    packaging: "包装",
    PACKAGING: "包装",
    other: "费用",
    OTHER: "费用",
}

function mapPurchasePreviewItem(
    line: PurchasePreviewLineDto,
): PurchaseSnapshotItem {
    const expenseCategory = line.expense?.category?.trim() || null
    const expenseDescription = line.expense?.description?.trim() || null
    const expenseLabel = expenseDescription
        ? expenseCategory && EXPENSE_CATEGORY_LABELS[expenseCategory]
            ? `${EXPENSE_CATEGORY_LABELS[expenseCategory]}：${expenseDescription}`
            : expenseDescription
        : null
    return {
        id: line.line_id,
        line_no: line.line_no,
        line_type: line.line_type,
        item_name:
            line.product_name ||
            expenseLabel ||
            (line.line_type === "LOGISTICS_FEE" ||
            line.line_type === "logistics_fee"
                ? "物流费用"
                : "费用"),
        spec: line.specification ?? undefined,
        quantity: line.quantity ?? "1",
        unit: line.base_unit_code ?? undefined,
        unit_price: line.unit_cost_gross ?? line.gross_amount,
        input_tax_rate: line.input_tax_rate ?? null,
        net_amount: line.net_amount,
        tax_amount: line.tax_amount,
        amount: line.gross_amount,
        expected_delivery_date: line.expected_delivery_date ?? null,
        sales_order_line_id: line.sales_order_line_id ?? null,
        sales_order_revision_line_id: line.sales_order_revision_line_id ?? null,
        allocated_quantity: line.allocated_quantity ?? null,
        expense_category: expenseCategory,
        expense_description: expenseDescription,
    }
}

function mapPurchasePreviewEntry(
    preview: PurchasePreviewDto,
    payerPartyName: string,
): RequestMaterials["purchases"][number] {
    return {
        purchase_order_id: preview.purchase_order_id,
        purchase_order_no: preview.purchase_no,
        version: preview.revision_no,
        snapshot: {
            supplier_name: preview.supplier_name,
            our_company_name: payerPartyName,
            payment_term_name: termLabel(preview.payment_term_snapshot),
            purchase_type: preview.purchase_type,
            fulfillment_responsibility: preview.fulfillment_responsibility,
            total_amount: preview.totals.gross,
            totals: preview.totals,
            items: preview.lines.map(mapPurchasePreviewItem),
        } satisfies PurchaseSnapshot,
    }
}

function recipient(account: BankAccount): PaymentRecipient {
    return { ...account, bank_account_id: account.id }
}
function mapCandidate(item: CandidateDto): PaymentCandidate {
    const accounts = item.bank_accounts.map(recipient)
    return {
        payable_account_id: item.payable_account_id,
        purchase_order_id: item.purchase_order_id,
        purchase_order_no: item.purchase_no,
        purchase_version: 0,
        purchase_summary: item.purchase_summary,
        prepayment_gap: item.prepayment_gap,
        payment_term_code: item.payment_terms.payment_term_code,
        prepay_gate: item.payment_terms.prepay_gate,
        supplier_id: item.supplier_id,
        supplier_name: item.supplier_name,
        our_company_id: item.payer_party_id,
        our_company_name: item.payer_party_name,
        payment_term_name: termLabel(item.payment_terms),
        total_amount: item.gross_total,
        paid_amount: item.settled_total,
        open_amount: item.open_total,
        reserved_amount: item.reserved_total,
        available_amount: item.available_total,
        payment_recipient:
            accounts.find(
                (_, index) => item.bank_accounts[index]?.is_default,
            ) ?? accounts[0],
        bank_accounts: accounts,
        deposit_accounts: item.deposit_accounts ?? [],
    }
}
function mapRequest(dto: RequestDto): PaymentRequest {
    const paid = sumFixed(
        dto.lines.map((line) => line.paid_amount),
        moneyOptions,
    )
    const closed = sumFixed(
        dto.lines.map((line) => line.closed_amount),
        moneyOptions,
    )
    const unpaid = subtractFixed(
        subtractFixed(dto.total_amount, paid, moneyOptions),
        closed,
        moneyOptions,
    )
    return {
        id: dto.id,
        version: dto.version,
        submission_version: dto.submission_version,
        request_no: dto.request_no,
        status: dto.status,
        supplier_id: dto.supplier_id,
        supplier_name:
            dto.supplier_name ||
            dto.purchase_previews?.[0]?.supplier_name ||
            dto.lines[0]?.source_snapshot.purchase_preview.supplier_name ||
            "未记录供应商名称",
        our_company_id: dto.payer_party_id,
        our_company_name: dto.payer_party_name,
        applicant_name: dto.created_by_name || "未记录姓名",
        desired_payment_date: dto.data.desired_payment_date,
        description: dto.data.reason,
        execution_method: dto.data.execution_method ?? {
            type: "bank_transfer",
        },
        deposit_account: dto.deposit_account,
        payment_recipient:
            dto.data.execution_method?.type === "supplier_deposit"
                ? null
                : {
                      bank_account_id:
                          dto.payee_account?.account_id ??
                          dto.data.payee_bank_account_id ??
                          "",
                      version: dto.payee_account?.version ?? 0,
                      account_name: dto.payee_account?.account_name ?? "未记录",
                      bank_name: dto.payee_account?.bank_name ?? "未记录",
                      bank_branch_name:
                          dto.payee_bank_meta &&
                          dto.payee_bank_meta.bank_account_id ===
                              dto.payee_account?.account_id
                              ? (dto.payee_bank_meta.bank_branch_name ?? null)
                              : null,
                      bank_routing_number:
                          dto.payee_bank_meta &&
                          dto.payee_bank_meta.bank_account_id ===
                              dto.payee_account?.account_id
                              ? (dto.payee_bank_meta.bank_routing_number ??
                                null)
                              : null,
                      account_number_masked:
                          dto.payee_account?.masked_account_number ?? "未记录",
                  },
        total_amount: dto.total_amount,
        paid_amount: paid,
        closed_amount: closed,
        unpaid_amount: unpaid,
        close_reason:
            dto.status === "closed"
                ? (dto.last_reason ?? undefined)
                : undefined,
        withdraw_reason:
            dto.status === "withdrawn"
                ? (dto.last_reason ?? undefined)
                : undefined,
        attachment_ids: dto.data.attachment_ids,
        attachments: dto.attachments ?? [],
        approval: dto.approval,
        approval_instance_id: dto.approval_instance_id,
        allowed_actions: dto.allowed_actions ?? [],
        payments: dto.payments ?? [],
        review_lines: dto.review_lines,
        purchase_previews: (dto.purchase_previews ?? []).map((preview) =>
            mapPurchasePreviewEntry(preview, dto.payer_party_name),
        ),
        sales_previews: dto.sales_previews ?? [],
        sales_summaries: dto.sales_summaries,
        supplier_bank_accounts: dto.supplier_bank_accounts?.map(recipient),
        supplier_deposit_accounts: dto.supplier_deposit_accounts,
        credit_uses: dto.credit_uses ?? [],
        lines: dto.lines.map((line) => {
            const preview =
                (dto.purchase_previews ?? []).find(
                    (item) => item.purchase_order_id === line.purchase_order_id,
                ) ?? line.source_snapshot.purchase_preview
            const current = dto.current_lines?.find(
                (item) => item.purchase_order_id === line.purchase_order_id,
            )
            const salesSources = (line.source_snapshot.sales_sources ?? []).map(
                (source) => {
                    const matchedSales = (dto.sales_previews ?? []).find(
                        (sales) =>
                            sales.sales_order_id === source.sales_order_id &&
                            sales.revision_id === source.sales_revision_id,
                    )
                    return {
                        sales_order_id: source.sales_order_id,
                        sales_revision_id: source.sales_revision_id,
                        sales_order_no:
                            matchedSales?.sales_order_no ??
                            source.preview?.sales_order_no,
                        revision_no:
                            matchedSales?.revision_no ??
                            source.preview?.revision_no,
                        customer_name:
                            matchedSales?.customer_name ??
                            source.preview?.customer_name,
                        payer_party_id: source.payer_party_id,
                        payer_party_name: source.payer_party_name,
                    }
                },
            )
            return {
                payable_account_id: line.payable_account_id,
                purchase_order_id: line.purchase_order_id,
                purchase_order_no: preview.purchase_no,
                purchase_version: preview.revision_no,
                purchase_type: preview.purchase_type,
                fulfillment_responsibility: preview.fulfillment_responsibility,
                purchase_totals: preview.totals,
                purchase_items: preview.lines.map(mapPurchasePreviewItem),
                sales_sources: salesSources,
                supplier_id: dto.supplier_id,
                supplier_name: dto.supplier_name || preview.supplier_name,
                our_company_id: dto.payer_party_id,
                our_company_name: dto.payer_party_name,
                payment_term_code: line.payment_terms.payment_term_code,
                prepay_gate: line.payment_terms.prepay_gate,
                payment_term_name: termLabel(line.payment_terms),
                total_amount: line.gross_total,
                open_amount: line.open_total,
                reserved_amount: line.other_reserved_total,
                available_amount: line.open_total,
                bank_accounts: [],
                requested_amount: line.requested_amount,
                paid_amount: line.paid_amount,
                source_paid_amount: line.settled_total,
                source_changed: current?.source_changed,
                payable_entries: current?.payable_entries ?? [],
                closed_amount: line.closed_amount,
                unpaid_amount: subtractFixed(
                    subtractFixed(
                        line.requested_amount,
                        line.paid_amount,
                        moneyOptions,
                    ),
                    line.closed_amount,
                    moneyOptions,
                ),
                current_open_amount: current?.current_open_total,
                current_total_amount: current?.current_gross_total,
                current_settled_amount: current?.current_settled_total,
                current_reserved_amount: current?.current_reserved_total,
                current_invoiceable_total: current?.current_invoiceable_total,
                current_invoiced_total: current?.current_invoiced_total,
                current_open_invoiceable_total:
                    current?.current_open_invoiceable_total,
                current_fulfillment: current?.receiving_progress,
            }
        }),
    }
}
export async function fetchCandidates() {
    return (await apiGet<CandidateDto[]>(`${ROOT}/candidates`)).map(
        mapCandidate,
    )
}
export async function fetchCandidatePage(query: CandidateListQuery) {
    const dto = await apiGet<Page<CandidateDto>>(
        `${ROOT}/candidates/page`,
        query,
    )
    return { ...dto, items: dto.items.map(mapCandidate) }
}
export function fetchCandidateIds(filters: Partial<CandidateFilters>) {
    return apiGet<string[]>(`${ROOT}/candidates/ids`, filters)
}
export async function fetchRequests(query: RequestListQuery) {
    const dto = await apiGet<Page<RequestDto>>(ROOT, query)
    return { ...dto, items: dto.items.map(mapRequest) }
}

function readRequestDto(id: string, workItemId?: string) {
    return apiGet<RequestDto>(
        workItemId
            ? `/admin/work-items/${encodeURIComponent(workItemId)}/purchase-payment-request`
            : `${ROOT}/${encodeURIComponent(id)}`,
    )
}
export async function fetchRequest(id: string, workItemId?: string) {
    return mapRequest(await readRequestDto(id, workItemId))
}
function readSubmissionDto(id: string, submissionVersion: number) {
    return apiGet<RequestDto>(
        `${ROOT}/${encodeURIComponent(id)}/submissions/${submissionVersion}`,
    )
}
export async function fetchSubmission(id: string, submissionVersion: number) {
    return mapRequest(await readSubmissionDto(id, submissionVersion))
}
export async function saveRequest(
    input: RequestDraftInput,
    id?: string,
    version?: number,
) {
    const body = {
        expected_version: version,
        data: {
            supplier_id: input.supplier_id,
            payee_bank_account_id: input.bank_account_id,
            execution_method: input.execution_method ?? {
                type: "bank_transfer",
            },
            lines: input.lines,
            desired_payment_date: input.desired_payment_date,
            reason: input.description,
            attachment_ids: input.attachment_ids,
        },
    }
    const dto = id
        ? await apiPut<RequestDto>(`${ROOT}/${encodeURIComponent(id)}`, body)
        : await apiPost<RequestDto>(ROOT, body)
    return mapRequest(dto)
}
export type BatchSubmitCommand = {
    idempotency_key: string
    requests: RequestDraftInput[]
}
export async function submitRequestBatch(command: BatchSubmitCommand) {
    const rows = await apiPost<RequestDto[]>(`${ROOT}/batch`, {
        idempotency_key: command.idempotency_key,
        requests: command.requests.map((input) => ({
            supplier_id: input.supplier_id,
            payee_bank_account_id: input.bank_account_id,
            execution_method: input.execution_method ?? {
                type: "bank_transfer",
            },
            lines: input.lines,
            desired_payment_date: input.desired_payment_date,
            reason: input.description,
            attachment_ids: input.attachment_ids,
        })),
    })
    return rows.map(mapRequest)
}
export async function commandRequest(
    id: string,
    action: "submit" | "withdraw" | "close",
    command: RequestCommand,
) {
    await apiPost(`${ROOT}/${encodeURIComponent(id)}/${action}`, command)
}
export async function fetchMaterials(
    id: string,
    workItemId?: string,
    submissionVersion?: number,
): Promise<RequestMaterials> {
    const dto =
        submissionVersion != null
            ? await readSubmissionDto(id, submissionVersion)
            : await readRequestDto(id, workItemId)
    return {
        sales: dto.sales_previews ?? [],
        purchases: (dto.purchase_previews ?? []).map((preview) =>
            mapPurchasePreviewEntry(preview, dto.payer_party_name),
        ),
    }
}
export async function commitPayment(
    input: PaymentInput,
    account: PaymentRecipient,
) {
    const form = new FormData()
    form.append(
        "command",
        JSON.stringify({
            payment_request_id: input.requestId,
            expected_request_version: input.expectedVersion,
            work_item_id: input.workItemId,
            expected_task_version: input.expectedTaskVersion,
            expected_payee_bank_account_id: account.bank_account_id,
            expected_payee_bank_account_version: account.version,
            payment: {
                payment_no: `FK-${input.idempotencyKey.slice(-8)}`,
                supplier_id: input.supplierId,
                paid_at: Math.floor(new Date(input.paidAt).getTime() / 1000),
                amount: input.amount,
                bank_reference: input.bankReference || undefined,
                bank_receipt_asset_id: BANK_RECEIPT_PENDING_REFERENCE,
            },
            allocations: input.allocations,
            idempotency_key: input.idempotencyKey,
        }),
    )
    form.append(
        BANK_RECEIPT_PENDING_REFERENCE,
        input.receipt,
        input.receipt.name,
    )
    return apiPostForm<{ id: string; payment_no: string }>(
        `${ROOT}/${encodeURIComponent(input.requestId)}/payments/commit`,
        form,
    )
}
function materialQueryString(workItemId?: string, submissionVersion?: number) {
    return submissionVersion != null
        ? `?submission_version=${submissionVersion}`
        : workItemId
          ? `?work_item_id=${encodeURIComponent(workItemId)}`
          : ""
}
export async function fetchMaterialPreview(
    requestId: string,
    attachment: RequestAttachment,
    workItemId?: string,
    submissionVersion?: number,
) {
    const query = materialQueryString(workItemId, submissionVersion)
    return apiGetBlob(
        `${ROOT}/${encodeURIComponent(requestId)}/materials/${encodeURIComponent(attachment.file_asset_id)}/preview${query}`,
        { timeoutMs: 30_000, cache: "no-store" },
    )
}
export async function downloadAttachment(
    requestId: string,
    attachment: RequestAttachment,
    workItemId?: string,
    submissionVersion?: number,
) {
    const query = materialQueryString(workItemId, submissionVersion)
    const blob = await apiGetBlob(
        `${ROOT}/${encodeURIComponent(requestId)}/materials/${encodeURIComponent(attachment.file_asset_id)}/download${query}`,
        { cache: "no-store" },
    )
    downloadBlob(blob, attachment.file_name)
}
export async function revealPaymentRecipient(
    request: PaymentRequest,
    task: { workItemId: string; taskVersion: string },
) {
    if (
        request.execution_method.type !== "bank_transfer" ||
        !request.payment_recipient
    )
        throw new Error("该申请使用供应商预存款，没有本次银行收款账号")
    const result = await apiPost<RevealedPaymentRecipient>(
        `${ROOT}/${encodeURIComponent(request.id)}/reveal-account`,
        {
            work_item_id: task.workItemId,
            expected_task_version: task.taskVersion,
            expected_bank_account_id:
                request.payment_recipient?.bank_account_id,
            expected_bank_account_version: request.payment_recipient?.version,
        },
    )
    return result
}

export async function revealAccount(
    request: PaymentRequest,
    task: { workItemId: string; taskVersion: string },
) {
    return (await revealPaymentRecipient(request, task)).account_number
}

export type ExecuteRequestDepositCommand = {
    work_item_id: string
    task_version: string
    expected_version: number
    idempotency_key: string
}
export function executeRequestDeposit(
    id: string,
    command: ExecuteRequestDepositCommand,
) {
    return apiPost<unknown[]>(
        `${ROOT}/${encodeURIComponent(id)}/deposit-executions`,
        command,
    )
}
