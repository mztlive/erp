import { isOutcomeUnknown } from "./shared"
import { invoiceTaxAllocations } from "@/features/supplier-payables/lib/invoice-tax-allocation"
/**
 * W12 供应商往来 · 进项发票相关请求（登记+分配提交、红票）。
 * 正式幂等只由服务端命令收据保证。
 */

import { invoiceFileReference, invoiceFilesError } from "@/lib/invoice-files"
import { apiPost, apiPostForm } from "@/lib/api"
import { getErrorCode } from "@/lib/api/errors"
import type {
    BackendInvoice,
    BackendPurchaseInvoiceAllocation,
} from "@/features/supplier-payables/api/mappers"
import { errorMessage } from "@/features/supplier-payables/api/shared"
import { compareDecimal } from "@/lib/fixed-decimal"
import type {
    FormalSubmitResult,
    PostInvoiceInput,
    ReverseInvoiceInput,
} from "@/features/supplier-payables/types"

export async function submitInvoice(
    input: PostInvoiceInput,
): Promise<FormalSubmitResult> {
    try {
        const targets = input.targets.filter((target) => {
            try {
                return (
                    Boolean(target.amount) &&
                    compareDecimal(target.amount, "0", 2) > 0
                )
            } catch {
                return false
            }
        })
        if (input.existingInvoiceId) {
            // Continue allocate: purchase-invoice-allocations is create+post only;
            // additional allocation on existing invoice is a backend gap if no partial post.
            return {
                status: "failed",
                title: "继续核销不可用",
                description:
                    "当前发票不能继续追加核销。请登记新发票，或联系管理员处理。",
                errorCode: "BACKEND_GAP",
                existingDocumentId: input.existingInvoiceId,
            }
        }

        if (targets.length === 0) {
            return {
                status: "failed",
                title: "缺少分配",
                description: "进项发票登记要求至少一条分配行。",
                errorCode: "ALLOCATION_REQUIRED",
            }
        }

        const files = input.invoiceFiles ?? []
        const fileError = invoiceFilesError(files)
        if (fileError) throw new Error(fileError)
        type RegisteredInvoice = {
            invoice_id: string
            invoice_no: string
            gross_amount: string
            allocations: BackendPurchaseInvoiceAllocation[]
        }
        const command = {
            invoice_code: input.invoiceCode || undefined,
            invoice_no: input.invoiceNo,
            invoice_date: input.invoiceDate,
            gross_amount: input.grossAmount,
            net_amount: input.netAmount,
            tax_amount: input.taxAmount,
            supplier_id: input.supplierId,
            idempotency_key: input.idempotencyKey,
            allocations: invoiceTaxAllocations(targets, input.taxAmount),
            attachment_asset_ids: files.map(invoiceFileReference),
        }
        const form = new FormData()
        form.append("command", JSON.stringify(command))
        for (const file of files)
            form.append(invoiceFileReference(file), file, file.name)
        const registered = files.length
            ? await apiPostForm<RegisteredInvoice>(
                  "/admin/purchase-invoice-allocations/with-files",
                  form,
                  { timeoutMs: 60_000 },
              )
            : await apiPost<RegisteredInvoice>(
                  "/admin/purchase-invoice-allocations",
                  command,
              )

        const result: FormalSubmitResult = {
            status: "succeeded",
            title: "进项发票已登记",
            description: "进项发票与分配已过账。",
            reference: registered.invoice_no,
            operationId: input.idempotencyKey,
            documentNo: registered.invoice_no,
            allocatedTotal: registered.gross_amount,
            unallocatedAmount: "0.00",
        }
        return result
    } catch (err) {
        const unknown = isOutcomeUnknown(err)
        return {
            status: unknown ? "unknown" : "failed",
            title: unknown ? "进项发票登记结果待确认" : "进项发票失败",
            description: errorMessage(err, "进项发票提交失败，请核对后重试。"),
            errorCode: getErrorCode(err) ?? "HTTP_ERROR",
            error: err,
        }
    }
}

export async function reverseInvoice(
    input: ReverseInvoiceInput,
): Promise<FormalSubmitResult> {
    try {
        const red = await apiPost<BackendInvoice>(
            `/admin/invoices/${encodeURIComponent(input.invoiceId)}/red-issue`,
            {
                invoice_no: input.redInvoiceNo,
                amount: input.amount,
                payable_account_id: input.payableAccountId,
                reason: input.reason,
                idempotency_key: input.idempotencyKey,
            },
        )
        const result: FormalSubmitResult = {
            status: "succeeded",
            title: "红票已登记",
            description: "已登记红票并反向分配，原蓝票保留。",
            reference: red.invoice_no,
            operationId: input.idempotencyKey,
            documentNo: red.invoice_no,
        }
        return result
    } catch (err) {
        return {
            status: isOutcomeUnknown(err) ? "unknown" : "failed",
            title: "红票登记失败",
            description: errorMessage(err, "红冲提交失败，请核对后重试。"),
            errorCode: getErrorCode(err) ?? "HTTP_ERROR",
            error: err,
        }
    }
}
