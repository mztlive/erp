/** 财务文件按发票、销售单或正式履约任务访问，不授予通用资产下载资格。 */
import { apiGet, apiGetBlob } from "@/lib/api"
import { downloadBlob } from "@/lib/download-blob"

export type FinancialFile = {
    document_id: string
    document_no: string
    file_asset_id: string
    file_name: string
    content_type: string
    byte_size: number
}
export type InvoiceRequestIssuedInvoice = {
    invoice_id: string
    invoice_code?: string | null
    invoice_no?: string | null
    invoice_kind: "blue" | "red"
    invoice_kind_label: string
    status: "draft" | "registered" | "red_invoiced"
    status_label: string
    invoice_date?: string | null
    gross_amount: string
    net_amount?: string | null
    tax_amount?: string | null
    original_invoice_id?: string | null
    created_at: number
    files: FinancialFile[]
}

export function fetchSalesInvoiceFiles(salesOrderId: string) {
    return apiGet<FinancialFile[]>(
        `/admin/sales-orders/${encodeURIComponent(salesOrderId)}/invoice-files`,
    )
}
export function fetchPurchasePaymentReceipts(workItemId: string) {
    return apiGet<FinancialFile[]>(
        `/admin/work-items/${encodeURIComponent(workItemId)}/payment-receipts`,
    )
}

/** 拉取受控响应 Blob，供下载或统一预览灯箱使用。 */
function fetchFileBlob(path: string, signal?: AbortSignal): Promise<Blob> {
    return apiGetBlob(path, {
        timeoutMs: 30_000,
        cache: "no-store",
        signal,
    })
}

/** 拉取受控响应后触发带用户文件名的浏览器下载。 */
async function download(path: string, fileName: string): Promise<void> {
    const blob = await fetchFileBlob(path)
    downloadBlob(blob, fileName)
}
export function fetchSalesInvoiceFileBlob(
    salesOrderId: string,
    file: FinancialFile,
    signal?: AbortSignal,
) {
    return fetchFileBlob(
        `/admin/sales-orders/${encodeURIComponent(salesOrderId)}/invoice-files/${encodeURIComponent(file.document_id)}/${encodeURIComponent(file.file_asset_id)}/download`,
        signal,
    )
}
export function downloadSalesInvoiceFile(
    salesOrderId: string,
    file: FinancialFile,
) {
    return download(
        `/admin/sales-orders/${encodeURIComponent(salesOrderId)}/invoice-files/${encodeURIComponent(file.document_id)}/${encodeURIComponent(file.file_asset_id)}/download`,
        file.file_name,
    )
}
export function fetchInvoiceRequestInvoices(requestId: string) {
    return apiGet<InvoiceRequestIssuedInvoice[]>(
        `/admin/sales-invoice-requests/${encodeURIComponent(requestId)}/invoices`,
    )
}
export function fetchInvoiceRequestInvoiceFileBlob(
    requestId: string,
    file: FinancialFile,
    signal?: AbortSignal,
) {
    return fetchFileBlob(
        `/admin/sales-invoice-requests/${encodeURIComponent(requestId)}/invoices/${encodeURIComponent(file.document_id)}/${encodeURIComponent(file.file_asset_id)}/download`,
        signal,
    )
}
export async function downloadInvoiceRequestInvoiceFile(
    requestId: string,
    file: FinancialFile,
): Promise<void> {
    const blob = await fetchInvoiceRequestInvoiceFileBlob(requestId, file)
    downloadBlob(blob, file.file_name)
}
export function downloadPurchasePaymentReceipt(
    workItemId: string,
    file: FinancialFile,
) {
    return download(
        `/admin/work-items/${encodeURIComponent(workItemId)}/payment-receipts/${encodeURIComponent(file.document_id)}/download`,
        file.file_name,
    )
}

export function fetchInvoiceFiles(invoiceId: string) {
    return apiGet<FinancialFile[]>(
        `/admin/invoices/${encodeURIComponent(invoiceId)}/files`,
    )
}
export function downloadInvoiceFile(invoiceId: string, file: FinancialFile) {
    return download(
        `/admin/invoices/${encodeURIComponent(invoiceId)}/files/${encodeURIComponent(file.file_asset_id)}/download`,
        file.file_name,
    )
}

export function fetchCustomerReceiptFiles(receiptId: string, draft: boolean) {
    return apiGet<FinancialFile[]>(
        `/admin/customer-receipts/${encodeURIComponent(receiptId)}/${draft ? "draft-files" : "files"}`,
    )
}
export function downloadCustomerReceiptFile(
    receiptId: string,
    draft: boolean,
    file: FinancialFile,
) {
    return download(
        `/admin/customer-receipts/${encodeURIComponent(receiptId)}/${draft ? "draft-files" : "files"}/${encodeURIComponent(file.file_asset_id)}/download`,
        file.file_name,
    )
}
