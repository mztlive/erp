import { QueryClient, QueryObserver } from "@tanstack/react-query"
import { apiGet, apiPost } from "@/lib/api"
import { getToken } from "@/lib/api/session"
import { downloadBlob } from "@/lib/download-blob"
import { toast } from "@/components/ui/toast"
import {
    captureNavDeliveryOrigin,
    dispatchNavDelivery,
    type NavDeliveryPoint,
} from "@/lib/nav-delivery"
import type {
    TaskCenterItemView,
    TaskCenterPageView,
} from "@/lib/background-jobs"

export type TransferKind =
    | "product_pool_excel"
    | "supplier_quote_archive"
    | "sales_orders"
    | "purchase_orders"
    | "contracts"
    | "customers"
    | "inventory_balance"
    | "inventory_movement"
    | "inventory_adjustment"
    | "inventory_reservation"
    | "supplier_orders"
    | "receivables"
    | "supplier_payables"
    | "invoice_requests"
    | "invoice_requests_excel"
    | "workbench_invoice_execution_excel"
    | "workbench_payment_execution_excel"
    | "profit_loss"
    | "customer_quality_current"
    | "customer_quality_history"
    | "master_data"
    | "inquiry_preview"
    | "inquiry_creation_preview"
    | "supplier_quote_preview"
    | "supply_batch"
    | "portal_batch"
export type TransferJob = {
    id: string
    job_no: string
    status: string
    error_summary?: string | null
    processed_count: number
    total_count: number
    finished_at?: number | null
    result_file_asset_id?: string | null
}
export type TransferFile = {
    file_name: string
    content_type: string
    content_base64: string
    metadata?: Record<string, unknown>
}

/** 原任务的受控业务上下文；不包含上传文件或调用方指定的跳转地址。 */
export type DataTransferContext = {
    kind: TransferKind
    context: {
        inquiry_id?: string
        customer_id?: string
        task_id?: string
        expected_version?: number
        task_version?: number
        requirement_version?: number
        feedback_round?: number
        inquiry_no?: string
        file_name?: string
        file_names?: string[]
        mode?: string
        resource?: string
        view?: string
    }
    can_cancel: boolean
    can_recover: boolean
    resume_state:
        | "not_applicable"
        | "pending"
        | "ready"
        | "confirmed"
        | "invalid"
        | "stale"
        | "expired"
        | "unavailable"
    resume_reason: string | null
    preview_expires_at: number | null
}

export function readTransferStatus(id: string, portal = false) {
    return apiGet<TransferJob>(
        `${base(portal)}/${encodeURIComponent(id)}`,
        undefined,
        options(portal),
    )
}

export function readTransferContext(id: string, portal = false) {
    return apiGet<DataTransferContext>(
        `${base(portal)}/${encodeURIComponent(id)}/context`,
        undefined,
        options(portal),
    )
}

/** 仅按原任务查询结果待确认行的回执，不提交新的业务写入。 */
export function recoverDataTransfer(id: string, portal = false) {
    return apiPost<TransferFile>(
        `${base(portal)}/${encodeURIComponent(id)}/recover`,
        {},
        options(portal),
    )
}

export function decodeTransferJson<T>(file: TransferFile): T {
    return JSON.parse(transferText(file)) as T
}
const options = (portal: boolean) =>
    portal ? { session: "supplier-portal" as const } : undefined
const base = (portal: boolean) =>
    portal ? "/supplier-portal/data-transfers" : "/account/data-transfers"

const EXPORT_TRANSFER_KINDS = new Set<TransferKind>([
    "product_pool_excel",
    "supplier_quote_archive",
    "sales_orders",
    "purchase_orders",
    "contracts",
    "customers",
    "inventory_balance",
    "inventory_movement",
    "inventory_adjustment",
    "inventory_reservation",
    "supplier_orders",
    "receivables",
    "supplier_payables",
    "invoice_requests",
    "invoice_requests_excel",
    "workbench_invoice_execution_excel",
    "workbench_payment_execution_excel",
    "profit_loss",
    "customer_quality_current",
    "customer_quality_history",
    "master_data",
])

export function isExportTransferKind(
    kind: TransferKind | string | null | undefined,
): kind is TransferKind {
    return Boolean(kind && EXPORT_TRANSFER_KINDS.has(kind as TransferKind))
}

export class DuplicateActiveTransferError extends Error {
    readonly task?: TaskCenterItemView

    constructor(task?: TaskCenterItemView) {
        super("同类导出任务正在生成中，请在顶部任务盒子查看进度，无需重复导出")
        this.name = "DuplicateActiveTransferError"
        this.task = task
    }
}

export function isDuplicateActiveTransferError(
    error: unknown,
): error is DuplicateActiveTransferError {
    return error instanceof DuplicateActiveTransferError
}

export class CancelledTransferError extends Error {
    readonly job: TransferJob

    constructor(job: TransferJob) {
        super("文件传输任务已取消")
        this.name = "CancelledTransferError"
        this.job = job
    }
}

export function isCancelledTransferError(
    error: unknown,
): error is CancelledTransferError {
    return error instanceof CancelledTransferError
}

const inFlightExportKinds = new Set<TransferKind>()

/** 检查当前账号是否已有同类型进行中的导出任务，避免重复创建。 */
export async function findActiveDataTransfer(
    kind: TransferKind,
): Promise<TaskCenterItemView | null> {
    if (!isExportTransferKind(kind)) return null
    try {
        const page = await apiGet<TaskCenterPageView>("/account/task-center", {
            page: 1,
            page_size: 50,
            active_only: true,
            family: "export",
        })
        return (
            page.items.find(
                (item) => item.is_active && item.transfer_kind === kind,
            ) ?? null
        )
    } catch {
        return null
    }
}

/** 仅由业务 mutationFn 调用；状态轮询交由 Query 管理，断开等待不取消服务端任务。 */
export async function runDataTransfer(
    kind: TransferKind,
    input: unknown,
    requestId: string | undefined = undefined,
    portal = false,
    origin: NavDeliveryPoint = captureNavDeliveryOrigin(),
    onJobCreated?: (job: TransferJob) => void,
) {
    const trackInFlight = !portal && isExportTransferKind(kind)
    if (trackInFlight) {
        if (inFlightExportKinds.has(kind)) {
            toast.add({
                title: "同类导出任务正在生成中",
                description:
                    "请在顶部任务盒子查看当前导出进度，无需重复提交导出。",
                type: "warning",
            })
            throw new DuplicateActiveTransferError()
        }
        inFlightExportKinds.add(kind)
    }
    try {
        if (trackInFlight) {
            const active = await findActiveDataTransfer(kind)
            if (active) {
                toast.add({
                    title: "同类导出任务正在生成中",
                    description:
                        "请在顶部任务盒子查看当前导出进度，无需重复提交导出。",
                    type: "warning",
                })
                throw new DuplicateActiveTransferError(active)
            }
        }
        const identity = await transferIdentity(kind, input, portal, requestId)
        const job = await apiPost<TransferJob>(
            base(portal),
            { kind, input, request_id: identity.id },
            { ...options(portal), timeoutMs: 120_000 },
        )
        onJobCreated?.(job)
        const delivered = dispatchNavDelivery({
            kind: portal ? "portal-task" : "file-task",
            origin,
            task: { id: job.id, jobNo: job.job_no },
        })
        if (!delivered) {
            toast.add({
                title: "正在生成文件",
                description: `任务编号 ${job.job_no}，您可继续其他操作，稍后在“我的文件任务”查看结果。`,
                type: "info",
            })
        }
        const completed = await waitForTransfer(job, portal)
        identity.clear()
        if (completed.status.toLowerCase() === "cancelled") {
            throw new CancelledTransferError(completed)
        }
        if (!completed.result_file_asset_id)
            throw new Error(
                completed.error_summary ||
                    "文件未能生成，请前往“我的文件任务”查看具体原因",
            )
        const file = await readTransferResult(job.id, portal)
        return { ...file, jobId: job.id }
    } finally {
        if (trackInFlight) {
            inFlightExportKinds.delete(kind)
        }
    }
}
export function waitForTransfer(
    initial: TransferJob,
    portal = false,
): Promise<TransferJob> {
    const client = new QueryClient()
    const observer = new QueryObserver(client, {
        queryKey: ["data-transfer", portal, initial.id],
        queryFn: () =>
            apiGet<TransferJob>(
                `${base(portal)}/${encodeURIComponent(initial.id)}`,
                undefined,
                options(portal),
            ),
        refetchInterval: 2000,
        refetchIntervalInBackground: true,
        retry: 2,
    })
    return new Promise((resolve, reject) => {
        const timer = setTimeout(
            () =>
                finish(
                    new Error(
                        "文件仍在生成中，请稍后到“我的文件任务”中查看结果",
                    ),
                ),
            30 * 60 * 1000,
        )
        let unsubscribe = () => {}
        const finish = (error?: unknown, job?: TransferJob) => {
            clearTimeout(timer)
            unsubscribe()
            client.clear()
            if (error) reject(error)
            else if (job) resolve(job)
        }
        unsubscribe = observer.subscribe((state) => {
            if (state.isError) {
                finish(state.error)
                return
            }
            const job = state.data
            if (!job) return
            const status = job.status.toLowerCase()
            if (
                (job.finished_at && job.result_file_asset_id) ||
                ["succeeded", "completed"].includes(status)
            )
                finish(undefined, job)
            else if (["failed", "cancelled"].includes(status))
                finish(undefined, job)
        })
    })
}
export function readTransferResult(id: string, portal = false) {
    return apiGet<TransferFile>(
        `${base(portal)}/${encodeURIComponent(id)}/result`,
        undefined,
        { ...options(portal), timeoutMs: 170_000 },
    )
}
export function transferBytes(file: TransferFile) {
    return Uint8Array.from(atob(file.content_base64), (char) =>
        char.charCodeAt(0),
    )
}
export function transferText(file: TransferFile) {
    return new TextDecoder("utf-8", { ignoreBOM: true }).decode(
        transferBytes(file),
    )
}
export function downloadTransfer(file: TransferFile) {
    downloadBlob(
        new Blob([transferBytes(file)], { type: file.content_type }),
        file.file_name,
        { revokeDelayMs: 1000 },
    )
}
export async function transferCsv(
    kind: TransferKind,
    input: unknown,
    origin?: NavDeliveryPoint,
) {
    const file = await runDataTransfer(kind, input, undefined, false, origin)
    const content = transferText(file)
    return {
        jobId: file.jobId,
        fileName: file.file_name,
        content,
        rowCount:
            typeof file.metadata?.row_count === "number"
                ? file.metadata.row_count
                : 0,
    }
}
export async function transferJson<T>(
    kind: TransferKind,
    input: unknown,
    requestId?: string,
    portal = false,
    origin?: NavDeliveryPoint,
    onJobCreated?: (job: TransferJob) => void,
): Promise<T> {
    return JSON.parse(
        transferText(
            await runDataTransfer(
                kind,
                input,
                requestId,
                portal,
                origin,
                onJobCreated,
            ),
        ),
    ) as T
}
export async function transferFileInput(file: File) {
    const bytes = new Uint8Array(await file.arrayBuffer())
    let binary = ""
    for (let i = 0; i < bytes.length; i += 8192)
        binary += String.fromCharCode(...bytes.subarray(i, i + 8192))
    return { file_name: file.name, content_base64: btoa(binary) }
}

async function transferIdentityKey(
    kind: TransferKind,
    input: unknown,
    portal: boolean,
) {
    const digest = await crypto.subtle.digest(
        "SHA-256",
        new TextEncoder().encode(
            JSON.stringify([
                getToken(portal ? "supplier-portal" : "admin"),
                kind,
                input,
            ]),
        ),
    )
    return `transfer-request:${Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("")}`
}

export async function hasTransferIdentity(
    kind: TransferKind,
    input: unknown,
    portal = false,
): Promise<boolean> {
    try {
        const key = await transferIdentityKey(kind, input, portal)
        return Boolean(sessionStorage.getItem(key))
    } catch {
        return false
    }
}

/** 仅保存请求身份摘要，创建响应丢失时沿用原操作号；不保存令牌、文件或业务数据。 */
async function transferIdentity(
    kind: TransferKind,
    input: unknown,
    portal: boolean,
    explicit?: string,
) {
    if (explicit) return { id: explicit, clear: () => {} }
    const key = await transferIdentityKey(kind, input, portal)
    let id = crypto.randomUUID() as string
    try {
        id = sessionStorage.getItem(key) ?? id
        sessionStorage.setItem(key, id)
    } catch {
        /* 浏览器禁用存储时仍可提交，并通过我的文件任务恢复。 */
    }
    return {
        id,
        clear: () => {
            try {
                sessionStorage.removeItem(key)
            } catch {
                /* 无持久状态可清理。 */
            }
        },
    }
}
