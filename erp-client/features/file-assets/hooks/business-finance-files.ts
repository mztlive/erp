"use client"
import { useMutation, useQuery } from "@tanstack/react-query"
import { toast } from "@/components/ui/toast"
import { getErrorMessage } from "@/lib/api/errors"
import { queryKeyRoots } from "@/lib/query-key-roots"
import { isResourceAuthorizationPending } from "@/lib/resource-authorization"
import {
    fetchCustomerReceiptFiles,
    downloadCustomerReceiptFile,
    fetchInvoiceFiles,
    downloadInvoiceFile,
    fetchInvoiceRequestInvoices,
    fetchInvoiceRequestInvoiceFileBlob,
    downloadInvoiceRequestInvoiceFile,
    fetchSalesInvoiceFiles,
    fetchSalesInvoiceFileBlob,
    fetchPurchasePaymentReceipts,
    downloadSalesInvoiceFile,
    downloadPurchasePaymentReceipt,
    type FinancialFile,
} from "../api/business-finance-files"

export function useSalesInvoiceFiles(salesOrderId: string) {
    const query = useQuery({
        queryKey: [...queryKeyRoots.salesOrders, "invoice-files", salesOrderId],
        queryFn: () => fetchSalesInvoiceFiles(salesOrderId),
        staleTime: 0,
    })
    const download = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: (file: FinancialFile) =>
            downloadSalesInvoiceFile(salesOrderId, file),
        onError: (error) =>
            toast.add({
                type: "error",
                title: "发票下载失败",
                description: getErrorMessage(error, "请重试"),
            }),
    })
    const loadPreview = (file: FinancialFile, signal: AbortSignal) =>
        fetchSalesInvoiceFileBlob(salesOrderId, file, signal)
    return { query, download, loadPreview }
}

export function useInvoiceRequestInvoices(requestId?: string, enabled = true) {
    const query = useQuery({
        queryKey: [
            ...queryKeyRoots.invoiceRequests,
            "issued-invoices",
            requestId,
        ],
        queryFn: () => fetchInvoiceRequestInvoices(requestId!),
        enabled: Boolean(requestId) && enabled,
        refetchInterval: (state) =>
            isResourceAuthorizationPending(state.state.error) ? 2000 : false,
        staleTime: 0,
    })
    const download = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: (file: FinancialFile) => {
            if (!requestId) throw new Error("缺少开票申请引用")
            return downloadInvoiceRequestInvoiceFile(requestId, file)
        },
        onError: (error) =>
            toast.add({
                type: "error",
                title: "发票下载失败",
                description: getErrorMessage(error, "请重试"),
            }),
    })
    const loadPreview = (file: FinancialFile, signal: AbortSignal) => {
        if (!requestId) return Promise.reject(new Error("缺少开票申请引用"))
        return fetchInvoiceRequestInvoiceFileBlob(requestId, file, signal)
    }
    return { query, download, loadPreview }
}
export function usePurchasePaymentReceipts(workItemId: string) {
    const query = useQuery({
        queryKey: [
            ...queryKeyRoots.supplierPayables,
            "payment-receipts",
            workItemId,
        ],
        queryFn: () => fetchPurchasePaymentReceipts(workItemId),
        staleTime: 0,
    })
    const download = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: (file: FinancialFile) =>
            downloadPurchasePaymentReceipt(workItemId, file),
        onError: (error) =>
            toast.add({
                type: "error",
                title: "付款回单下载失败",
                description: getErrorMessage(error, "请重试"),
            }),
    })
    return { query, download }
}

export function useInvoiceFiles(invoiceId: string) {
    const query = useQuery({
        queryKey: [
            ...queryKeyRoots.supplierPayables,
            "invoice-files",
            invoiceId,
        ],
        queryFn: () => fetchInvoiceFiles(invoiceId),
        staleTime: 0,
    })
    const download = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: (file: FinancialFile) =>
            downloadInvoiceFile(invoiceId, file),
        onError: (error) =>
            toast.add({
                type: "error",
                title: "发票下载失败",
                description: getErrorMessage(error, "请重试"),
            }),
    })
    return { query, download }
}

export function useCustomerReceiptFiles(
    receiptId: string | undefined,
    draft: boolean,
) {
    const query = useQuery({
        queryKey: [
            ...queryKeyRoots.customerReceivables,
            "receipt-files",
            receiptId,
            draft,
        ],
        queryFn: () => fetchCustomerReceiptFiles(receiptId!, draft),
        enabled: Boolean(receiptId),
        staleTime: 0,
    })
    const download = useMutation({
        meta: { suppressErrorToast: true },
        mutationFn: (file: FinancialFile) => {
            if (!receiptId) throw new Error("缺少回款单引用")
            return downloadCustomerReceiptFile(receiptId, draft, file)
        },
        onError: (error) =>
            toast.add({
                type: "error",
                title: "回款凭证下载失败",
                description: getErrorMessage(error, "请重试"),
            }),
    })
    return { query, download }
}
