import {
    CancelledTransferError,
    decodeTransferJson,
    hasTransferIdentity,
    readTransferContext,
    readTransferResult,
    readTransferStatus,
    recoverDataTransfer,
    transferJson,
    waitForTransfer,
    type TransferJob,
} from "@/lib/data-transfer"
import { apiPost } from "@/lib/api"
import { isApiError } from "@/lib/api/errors"
import type { BatchInput, BatchMode, BatchResult } from "../lib/batch-supply"

export class MissingTransferRecoveryError extends Error {
    constructor(
        message = "未查到原后台批量任务记录，未执行新的写入；原填写内容已保留，请核对后重新提交。",
    ) {
        super(message)
        this.name = "MissingTransferRecoveryError"
    }
}

export function isMissingTransferRecoveryError(
    error: unknown,
): error is MissingTransferRecoveryError {
    return error instanceof MissingTransferRecoveryError
}

export function submitSupplyBatch(
    mode: BatchMode,
    rows: { row_id: string; input: BatchInput }[],
    validateOnly: boolean,
    onJobCreated?: (job: TransferJob) => void,
) {
    if (!validateOnly)
        return transferJson<BatchResult>(
            "supply_batch",
            {
                mode,
                rows,
                validate_only: false,
            },
            undefined,
            false,
            undefined,
            onJobCreated,
        )
    return apiPost<BatchResult>(`/admin/supplier-offerings/batch/${mode}`, {
        rows,
        validate_only: validateOnly,
    })
}

async function readOrRecoverBatchResult(
    job: TransferJob,
): Promise<BatchResult> {
    const context = await readTransferContext(job.id).catch(() => null)
    if (context?.can_recover) {
        const recovered = await recoverDataTransfer(job.id)
        return decodeTransferJson<BatchResult>(recovered)
    }
    if (job.result_file_asset_id) {
        const file = await readTransferResult(job.id)
        const decoded = decodeTransferJson<BatchResult>(file)
        if (
            decoded.rows.some((row) => row.status === "UNKNOWN") &&
            context?.can_recover !== false
        ) {
            try {
                return decodeTransferJson<BatchResult>(
                    await recoverDataTransfer(job.id),
                )
            } catch {
                return decoded
            }
        }
        return decoded
    }
    throw new Error(
        job.error_summary ||
            context?.resume_reason ||
            "原批量任务未能确认结果，请前往文件任务核对",
    )
}

export async function recoverSupplyBatch(
    mode: BatchMode,
    rows: { row_id: string; input: BatchInput }[],
    transferId?: string | null,
    onJobCreated?: (job: TransferJob) => void,
): Promise<BatchResult> {
    if (transferId) {
        let job: TransferJob | null = null
        try {
            job = await readTransferStatus(transferId)
        } catch (error) {
            if (!isApiError(error) || error.status !== 404) throw error
        }
        if (job) {
            const initialStatus = job.status.toLowerCase()
            if (initialStatus === "cancelled") {
                throw new CancelledTransferError(job)
            }
            if (initialStatus === "pending" || initialStatus === "running") {
                job = await waitForTransfer(job, false)
            }
            if (job.status.toLowerCase() === "cancelled") {
                throw new CancelledTransferError(job)
            }
            return readOrRecoverBatchResult(job)
        }
    }

    const hasPendingIdentity = await hasTransferIdentity(
        "supply_batch",
        {
            mode,
            rows,
            validate_only: false,
        },
        false,
    )
    if (hasPendingIdentity) {
        return submitSupplyBatch(mode, rows, false, onJobCreated)
    }

    const check = await submitSupplyBatch(mode, rows, true)
    if (check.rows.some((row) => row.status === "SUCCEEDED")) {
        return check
    }
    throw new MissingTransferRecoveryError()
}
