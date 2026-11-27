/** Reverse facts (receipt reversal / refund / red invoice) — append-only. */

import { apiPost, apiPostForm, createApiError } from "@/lib/api"
import { commandSubmitFailure } from "@/lib/formal-command"
import { invoiceFileReference, invoiceFilesError } from "@/lib/invoice-files"

import type {
    ReverseFactInput,
    ReverseFactResult,
} from "@/features/customer-receivables/types"
import { buildCustomerRefundSubmitRequest } from "@/features/customer-receivables/lib/customer-refund-approval"
import { buildReceiptReversalSubmitRequest } from "@/features/customer-receivables/lib/receipt-reversal-approval"
import { projectCustomerRefund, projectReceiptReversal } from "./mappers"
import type {
    BackendCustomerRefund,
    BackendInvoice,
    BackendReceiptReversal,
} from "./dto"

function correctionError(
    error: unknown,
    idempotencyKey: string,
): Extract<ReverseFactResult, { status: "failed" | "unknown" }> {
    return commandSubmitFailure(
        error,
        idempotencyKey,
        "纠错提交失败，请稍后重试。",
    )
}

/** 提交已有客户退款草稿并启动审批。 */
export async function submitCustomerRefund(input: {
    refundId: string
    expectedVersion: number
    idempotencyKey: string
    resubmissionReason?: string
}): Promise<
    | {
          status: "succeeded"
          refund: ReturnType<typeof projectCustomerRefund>
      }
    | Extract<ReverseFactResult, { status: "failed" | "unknown" }>
> {
    try {
        const submitted = await apiPost<BackendCustomerRefund>(
            `/admin/customer-refunds/${encodeURIComponent(input.refundId)}/submit`,
            buildCustomerRefundSubmitRequest({
                expectedVersion: input.expectedVersion,
                resubmissionReason: input.resubmissionReason,
                idempotencyKey: input.idempotencyKey,
            }),
        )
        return {
            status: "succeeded",
            refund: projectCustomerRefund(submitted),
        }
    } catch (error) {
        return correctionError(error, input.idempotencyKey)
    }
}

/** 提交已有回款冲正草稿并启动审批。 */
export async function submitReceiptReversal(input: {
    reversalId: string
    expectedVersion: number
    idempotencyKey: string
    resubmissionReason?: string
}): Promise<
    | {
          status: "succeeded"
          reversal: ReturnType<typeof projectReceiptReversal>
      }
    | Extract<ReverseFactResult, { status: "failed" | "unknown" }>
> {
    try {
        const submitted = await apiPost<BackendReceiptReversal>(
            `/admin/receipt-reversals/${encodeURIComponent(input.reversalId)}/submit`,
            buildReceiptReversalSubmitRequest({
                expectedVersion: input.expectedVersion,
                resubmissionReason: input.resubmissionReason,
                idempotencyKey: input.idempotencyKey,
            }),
        )
        return {
            status: "succeeded",
            reversal: projectReceiptReversal(submitted),
        }
    } catch (error) {
        return correctionError(error, input.idempotencyKey)
    }
}

export async function reverseFact(
    input: ReverseFactInput,
): Promise<ReverseFactResult> {
    const commandInput = { ...input }

    try {
        if (commandInput.kind === "receipt_reverse") {
            const submitted = projectReceiptReversal(
                await apiPost<BackendReceiptReversal>(
                    "/admin/receipt-reversals/commit",
                    {
                        source_fact_id: commandInput.sourceFactId,
                        amount: commandInput.amount,
                        reason: commandInput.reason,
                        idempotency_key: commandInput.idempotencyKey,
                    },
                ),
            )
            const result: ReverseFactResult = {
                status: "succeeded",
                reverseFactId: submitted.reversalId,
                reverseFactNo: submitted.reversalNo,
                operationId: commandInput.idempotencyKey,
                message: "已提交回款冲正审批，审批通过后生效。",
                approval: submitted.approval,
                subjectStatus: submitted.status,
            }
            return result
        }

        if (commandInput.kind === "refund") {
            const submitted = projectCustomerRefund(
                await apiPost<BackendCustomerRefund>(
                    "/admin/customer-refunds/commit",
                    {
                        source_fact_id: commandInput.sourceFactId,
                        amount: commandInput.amount,
                        reason: commandInput.reason,
                        sales_return_case_id:
                            commandInput.salesReturnCaseId?.trim() || undefined,
                        idempotency_key: commandInput.idempotencyKey,
                    },
                ),
            )
            const result: ReverseFactResult = {
                status: "succeeded",
                reverseFactId: submitted.refundId,
                reverseFactNo: submitted.refundNo,
                operationId: commandInput.idempotencyKey,
                message: "已提交客户退款审批，审批通过后生效。",
                approval: submitted.approval,
                subjectStatus: submitted.status,
            }
            return result
        }

        // red_invoice
        const redCommand = {
            invoice_no: commandInput.invoiceNo?.trim() || undefined,
            amount: commandInput.amount || undefined,
            receivable_account_id:
                commandInput.receivableAccountId?.trim() || undefined,
            sales_return_case_id:
                commandInput.salesReturnCaseId?.trim() || undefined,
            reason: commandInput.reason,
            idempotency_key: commandInput.idempotencyKey,
        }
        const files = commandInput.files ?? []
        let red: BackendInvoice
        if (files.length > 0) {
            const fileError = invoiceFilesError(files)
            if (fileError) {
                throw createApiError({
                    kind: "Validation",
                    message: fileError,
                    retryable: false,
                })
            }
            const form = new FormData()
            form.append(
                "command",
                JSON.stringify({
                    ...redCommand,
                    attachment_asset_ids: files.map(invoiceFileReference),
                }),
            )
            for (const file of files) {
                form.append(invoiceFileReference(file), file, file.name)
            }
            red = await apiPostForm<BackendInvoice>(
                `/admin/invoices/${encodeURIComponent(commandInput.sourceFactId)}/red-issue-with-files`,
                form,
                { timeoutMs: 60_000 },
            )
        } else {
            red = await apiPost<BackendInvoice>(
                `/admin/invoices/${encodeURIComponent(commandInput.sourceFactId)}/red-issue`,
                redCommand,
            )
        }
        const result: ReverseFactResult = {
            status: "succeeded",
            reverseFactId: red.id,
            reverseFactNo: red.invoice_no ?? "附件登记",
            operationId: commandInput.idempotencyKey,
            message: "已登记红字发票并冲减对应销售单的已开票金额。",
        }
        return result
    } catch (err) {
        return correctionError(err, commandInput.idempotencyKey)
    }
}
