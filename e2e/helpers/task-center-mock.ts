import { createServer, type Server, type ServerResponse } from "node:http"
import type { AddressInfo } from "node:net"

import type { BrowserContext, Route } from "@playwright/test"

export type TaskCenterSource =
    | "background_job"
    | "contract_import"
    | "catalog_adoption_batch"
    | "sales_selection_prepare"

export type TaskFamily =
    | "export"
    | "preview_import"
    | "batch_write"
    | "row_import"
    | "business_task"

export type TaskCenterStatus =
    | "pending"
    | "running"
    | "partially_succeeded"
    | "succeeded"
    | "failed"
    | "cancelled"
    | "review_pending"

export type BusinessEffectStatus =
    | "none_readonly"
    | "not_yet_applied"
    | "partially_applied"
    | "fully_applied"
    | "unknown_needs_reconcile"

export type TaskCenterItemView = {
    id: string
    source: TaskCenterSource
    task_no: string
    task_family: TaskFamily
    domain_job_type: string
    transfer_kind: string | null
    title: string
    file_name: string | null
    status: TaskCenterStatus
    is_active: boolean
    needs_attention: boolean
    stage: string | null
    stage_label: string | null
    business_effect_status: BusinessEffectStatus
    resume_state: string | null
    can_cancel: boolean
    can_recover: boolean
    can_download: boolean
    total_count: number
    processed_count: number
    success_count: number
    skipped_count: number
    failed_count: number
    unknown_count: number
    error_summary: string | null
    target_route: string | null
    result_expires_at: number | null
    started_at: number | null
    finished_at: number | null
    created_at: number
    version: number | null
    detail_meta: Record<string, unknown> | null
}

export type TaskCenterTaskPatch = Omit<
    Partial<TaskCenterItemView>,
    "result_expires_at" | "started_at" | "finished_at" | "created_at"
> & {
    result_expires_at?: number | string | null
    started_at?: number | string | null
    finished_at?: number | string | null
    created_at?: number | string
}

export type TaskCenterListResponse = {
    items: TaskCenterItemView[]
    total: number
    page: number
    page_size: number
    active_count: number
    attention_count: number
}

export type BackgroundJobItemView = {
    id: string
    background_job_id: string
    item_no: number
    object_type: string | null
    object_id: string | null
    worksheet_name: string | null
    source_row_no: number | null
    status: string | null
    result_code: string | null
    result_summary: string | null
    result_object_type: string | null
    result_object_id: string | null
}

export type MockUserProfile = {
    policy_version?: number
    organization_version?: number
    userid: string
    account: string
    name: string
    phone?: string | null
    avatar?: string | null
    subject: string
    role_ids: string[]
    workbenches?: string[]
    permissions: string[]
    account_kind: "admin"
}

export type MockPortalProfile = {
    account_id: string
    account: string
    name: string
    supplier_id: string
    supplier_name?: string
    role: "maintainer" | "read_only"
    account_version?: number
    binding_version?: number
}

export type TransferJob = {
    id: string
    job_no: string
    job_type: string
    domain_job_type: string
    status: string
    error_summary?: string | null
    processed_count: number
    total_count: number
    started_at?: number | null
    finished_at?: number | null
    result_expires_at: number | null
    result_file_asset_id?: string | null
    created_at: number
}

export type TransferFile = {
    file_name: string
    content_type: string
    content_base64: string
    metadata?: Record<string, unknown>
}

export type DataTransferContext = {
    kind: string
    context: Record<string, unknown>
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

export type LoggedRequest = {
    method: string
    pathname: string
    search: string
    url: string
    body: unknown
    timestamp: number
}

export type CustomRouteContext = {
    url: URL
    method: string
    body: unknown
    fulfillJson: (data: unknown, status?: number) => Promise<void>
    fulfillError: (
        status: number,
        errorMessage: string,
        code?: string,
    ) => Promise<void>
}

export type CustomRouteHandler = (
    route: Route,
    ctx: CustomRouteContext,
) => Promise<void> | void

export type TaskCenterMockOptions = {
    apiBase?: string
    session?: "admin" | "supplier-portal" | "none"
    seedToken?: boolean
    token?: string
    portalToken?: string
    profile?: Partial<MockUserProfile>
    portalProfile?: Partial<MockPortalProfile>
    initialTasks?: Array<TaskCenterTaskPatch & { id: string }>
}

const CORS_HEADERS: Record<string, string> = {
    "access-control-allow-origin": "*",
    "access-control-allow-headers": "*",
    "access-control-allow-methods": "GET,POST,PUT,PATCH,DELETE,OPTIONS",
}

const ACTIVE_STATUSES = new Set<TaskCenterStatus>(["pending", "running"])

function isTaskActiveStatus(status: TaskCenterStatus): boolean {
    return ACTIVE_STATUSES.has(status)
}

function inferNeedsAttention(
    status: TaskCenterStatus,
    effect: BusinessEffectStatus,
    failedCount: number,
    unknownCount: number,
): boolean {
    if (isTaskActiveStatus(status)) return false
    if (
        status === "failed" ||
        status === "review_pending" ||
        status === "partially_succeeded"
    ) {
        return true
    }
    if (
        effect === "unknown_needs_reconcile" ||
        effect === "not_yet_applied" ||
        (effect === "partially_applied" && (failedCount > 0 || unknownCount > 0))
    ) {
        return true
    }
    return failedCount > 0 || unknownCount > 0
}

function hasPermission(
    permissions: readonly string[],
    required: string,
): boolean {
    if (permissions.includes("*:*") || permissions.includes(required)) return true
    const [res] = required.split(":")
    return Boolean(res && permissions.includes(`${res}:*`))
}

function defaultUnixSecondsNow(): number {
    return Math.floor(Date.now() / 1000)
}

function normalizeOptionalTimestamp(
    value: number | string | null | undefined,
    fallback: number | null,
): number | null {
    if (value === undefined) return fallback
    if (value === null) return null
    if (typeof value === "number") {
        return Number.isFinite(value) ? Math.trunc(value) : fallback
    }
    const parsed = Date.parse(value)
    return Number.isFinite(parsed) ? Math.floor(parsed / 1000) : fallback
}

function normalizeRequiredTimestamp(
    value: number | string | undefined,
    fallback: number,
): number {
    return normalizeOptionalTimestamp(value, fallback) ?? fallback
}

function resolveBackgroundJobType(
    task: Pick<TaskCenterItemView, "task_family" | "domain_job_type">,
): string {
    if (task.domain_job_type === "LEGACY_IMPORT") return "import"
    if (task.domain_job_type === "SUPPLIER_HEALTH_CHECK") {
        return "reconciliation"
    }
    switch (task.task_family) {
        case "export":
            return "export"
        case "preview_import":
        case "row_import":
            return "import"
        case "batch_write":
            return "batch"
        case "business_task":
            return "sync"
    }
}

function parsePositiveInt(raw: string | null, fallback: number): number {
    if (raw === null || raw.trim() === "") return fallback
    const parsed = Number(raw)
    if (!Number.isFinite(parsed)) return fallback
    const truncated = Math.trunc(parsed)
    return truncated >= 1 ? truncated : fallback
}

let seqCounter = 0
function nextSeq(prefix: string): string {
    seqCounter += 1
    return `${prefix}-${seqCounter}`
}

export function makeExportTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("exp")
    const status = overrides.status ?? "running"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect = overrides.business_effect_status ?? "none_readonly"
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "background_job",
        task_no: `EXP-${id}`,
        task_family: "export",
        domain_job_type: "DATA_TRANSFER",
        transfer_kind: "product_pool_excel",
        title: "商品池导出",
        file_name: "商品池导出.xlsx",
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "generating" : "completed",
        stage_label: isActive ? "正在生成导出文件" : "导出文件已就绪",
        business_effect_status: effect,
        resume_state: "not_applicable",
        can_cancel: overrides.can_cancel ?? isActive,
        can_recover: false,
        can_download: overrides.can_download ?? status === "succeeded",
        total_count: 1,
        processed_count: isActive ? 0 : 1,
        success_count: status === "succeeded" ? 1 : 0,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: "/account/data-transfers",
        version: 1,
        detail_meta: null,
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(
            rawExpires,
            status === "succeeded" ? now + 24 * 60 * 60 : null,
        ),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makePreviewImportTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("prev")
    const status = overrides.status ?? "succeeded"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect = overrides.business_effect_status ?? "not_yet_applied"
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "background_job",
        task_no: `PRV-${id}`,
        task_family: "preview_import",
        domain_job_type: "DATA_TRANSFER",
        transfer_kind: "inquiry_preview",
        title: "询价明细预览解析",
        file_name: "询价明细.xlsx",
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "parsing" : "ready_for_confirm",
        stage_label: isActive ? "正在解析上传文件" : "预览已就绪，待核对确认",
        business_effect_status: effect,
        resume_state: isActive ? "pending" : "ready",
        can_cancel: overrides.can_cancel ?? isActive,
        can_recover: false,
        can_download: false,
        total_count: 25,
        processed_count: isActive ? 10 : 25,
        success_count: isActive ? 0 : 25,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: "/sales/inquiries/inq-1",
        version: 1,
        detail_meta: { inquiry_id: "inq-1", inquiry_no: "XJ-2026-001" },
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(
            rawExpires,
            now + 2 * 60 * 60,
        ),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makeBatchWriteTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("batch")
    const status = overrides.status ?? "partially_succeeded"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const failedCount = overrides.failed_count ?? 1
    const unknownCount = overrides.unknown_count ?? 2
    const effect =
        overrides.business_effect_status ??
        (unknownCount > 0 ? "unknown_needs_reconcile" : "partially_applied")
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "background_job",
        task_no: `BAT-${id}`,
        task_family: "batch_write",
        domain_job_type: "DATA_TRANSFER",
        transfer_kind: "supply_batch",
        title: "供货报价批量更新",
        file_name: null,
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "applying" : "needs_reconcile",
        stage_label: isActive ? "正在批量写入" : "部分完成，存在待核对结果",
        business_effect_status: effect,
        resume_state: unknownCount > 0 ? "ready" : "not_applicable",
        can_cancel: overrides.can_cancel ?? isActive,
        can_recover: overrides.can_recover ?? unknownCount > 0,
        can_download: false,
        total_count: 10,
        processed_count: isActive ? 4 : 10,
        success_count: isActive ? 3 : 7,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary:
            unknownCount > 0
                ? "存在 2 行超时未确认结果，请先核对再决定下一步。"
                : null,
        target_route: "/procurement/supplier-offerings",
        version: 1,
        detail_meta: null,
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(rawExpires, null),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makeRowImportTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("imp")
    const status = overrides.status ?? "running"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect =
        overrides.business_effect_status ??
        (isActive ? "partially_applied" : "fully_applied")
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "background_job",
        task_no: `IMP-${id}`,
        task_family: "row_import",
        domain_job_type: "PRODUCT_IMPORT",
        transfer_kind: null,
        title: "商品档案批量导入",
        file_name: "商品导入模板.xlsx",
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "importing_rows" : "completed",
        stage_label: isActive ? "逐行写入中（已处理行即时生效）" : "导入完成",
        business_effect_status: effect,
        resume_state: "not_applicable",
        can_cancel: overrides.can_cancel ?? isActive,
        can_recover: false,
        can_download: overrides.can_download ?? failedCount > 0,
        total_count: 100,
        processed_count: isActive ? 42 : 100,
        success_count: isActive ? 40 : 100,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: "/master-data/products",
        version: 1,
        detail_meta: null,
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(rawExpires, null),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makeBusinessTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("biz")
    const status = overrides.status ?? "running"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect = overrides.business_effect_status ?? "none_readonly"
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "background_job",
        task_no: `BIZ-${id}`,
        task_family: "business_task",
        domain_job_type: "SUPPLIER_HEALTH_CHECK",
        transfer_kind: null,
        title: "供应商连接器健康检查",
        file_name: null,
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "checking" : "completed",
        stage_label: isActive ? "正在探测外部连接器" : "健康检查已完成",
        business_effect_status: effect,
        resume_state: "not_applicable",
        can_cancel: overrides.can_cancel ?? isActive,
        can_recover: false,
        can_download: false,
        total_count: 1,
        processed_count: isActive ? 0 : 1,
        success_count: status === "succeeded" ? 1 : 0,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: "/supplier-api/connections",
        version: 1,
        detail_meta: { connection_id: "conn-1" },
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(rawExpires, null),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makeContractImportTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("ctr")
    const status = overrides.status ?? "review_pending"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect = overrides.business_effect_status ?? "not_yet_applied"
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "contract_import",
        task_no: `CTR-${id}`,
        task_family: "preview_import",
        domain_job_type: "CONTRACT_IMPORT",
        transfer_kind: null,
        title: "合同 PDF 智能识别",
        file_name: "销售合同.pdf",
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "ocr_extracting" : "review_pending",
        stage_label: isActive ? "正在识别合同条款" : "识别完成，待人工核对确认",
        business_effect_status: effect,
        resume_state: status === "review_pending" ? "ready" : "pending",
        can_cancel: false,
        can_recover: false,
        can_download: false,
        total_count: 1,
        processed_count: isActive ? 0 : 1,
        success_count: status === "succeeded" ? 1 : 0,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: `/sales/contracts/import/${id}`,
        version: 1,
        detail_meta: null,
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(rawExpires, null),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makeAdoptionBatchTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("adp")
    const status = overrides.status ?? "running"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect =
        overrides.business_effect_status ??
        (isActive ? "partially_applied" : "fully_applied")
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "catalog_adoption_batch",
        task_no: `ADP-${id}`,
        task_family: "batch_write",
        domain_job_type: "CATALOG_ADOPTION_BATCH",
        transfer_kind: null,
        title: "目录采纳批量处理",
        file_name: null,
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "saving" : "finalized",
        stage_label: isActive ? "正在保存采纳批次" : "采纳批次处理完成",
        business_effect_status: effect,
        resume_state: "not_applicable",
        can_cancel: false,
        can_recover: false,
        can_download: false,
        total_count: 20,
        processed_count: isActive ? 8 : 20,
        success_count: isActive ? 8 : 20,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: "/supplier-api/connections/conn-1",
        version: 1,
        detail_meta: { connection_id: "conn-1" },
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(rawExpires, null),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export function makeSelectionPrepareTask(
    overrides: TaskCenterTaskPatch = {},
): TaskCenterItemView {
    const id = overrides.id ?? nextSeq("sel")
    const status = overrides.status ?? "running"
    const isActive = overrides.is_active ?? isTaskActiveStatus(status)
    const effect =
        overrides.business_effect_status ??
        (status === "succeeded" ? "fully_applied" : "not_yet_applied")
    const failedCount = overrides.failed_count ?? 0
    const unknownCount = overrides.unknown_count ?? 0
    const now = defaultUnixSecondsNow()
    const {
        result_expires_at: rawExpires,
        started_at: rawStarted,
        finished_at: rawFinished,
        created_at: rawCreated,
        ...rest
    } = overrides
    return {
        id,
        source: "sales_selection_prepare",
        task_no: `SEL-${id}`,
        task_family: "business_task",
        domain_job_type: "SALES_SELECTION_PREPARE",
        transfer_kind: null,
        title: "选品册生成准备",
        file_name: null,
        status,
        is_active: isActive,
        needs_attention:
            overrides.needs_attention ??
            inferNeedsAttention(status, effect, failedCount, unknownCount),
        stage: isActive ? "SNAPSHOT" : "WRITE",
        stage_label: isActive ? "正在生成选品快照" : "选品册已生成",
        business_effect_status: effect,
        resume_state: "not_applicable",
        can_cancel: false,
        can_recover: false,
        can_download: false,
        total_count: 50,
        processed_count: isActive ? 20 : 50,
        success_count: isActive ? 20 : 50,
        skipped_count: 0,
        failed_count: failedCount,
        unknown_count: unknownCount,
        error_summary: null,
        target_route: `/sales/selection/${id}`,
        version: 1,
        detail_meta: { book_id: id },
        ...rest,
        result_expires_at: normalizeOptionalTimestamp(rawExpires, null),
        started_at: normalizeOptionalTimestamp(rawStarted, now),
        finished_at: normalizeOptionalTimestamp(
            rawFinished,
            isActive ? null : now,
        ),
        created_at: normalizeRequiredTimestamp(rawCreated, now),
    }
}

export type TaskCenterMock = {
    apiOrigin: string
    sseUrl: string
    requests: LoggedRequest[]
    preflights: string[]
    getProfile: () => MockUserProfile
    setProfile: (patch: Partial<MockUserProfile>) => void
    getPortalProfile: () => MockPortalProfile
    setPortalProfile: (patch: Partial<MockPortalProfile>) => void
    upsertTask: (
        item: TaskCenterTaskPatch & { id: string },
        options?: { ownerId?: string },
    ) => TaskCenterItemView
    transitionTask: (
        id: string,
        patch: TaskCenterTaskPatch,
        options?: { pushSse?: boolean; topics?: string[] },
    ) => TaskCenterItemView
    getTask: (id: string) => TaskCenterItemView | undefined
    listTasks: () => TaskCenterItemView[]
    setJobItems: (jobId: string, items: BackgroundJobItemView[]) => void
    setTransferResult: (transferId: string, file: TransferFile) => void
    setTransferContext: (transferId: string, ctx: DataTransferContext) => void
    setTransferRecover: (
        transferId: string,
        fileOrError:
            | TransferFile
            | { errorStatus: number; errorMessage: string; code?: string },
    ) => void
    pushSseRefresh: (topics?: string[]) => void
    pushSseSnapshot: (snapshot?: {
        unread_count?: number
        todo_count?: number
        topics?: string[]
    }) => void
    closeSseConnections: () => void
    setSseErrorMode: (enabled: boolean) => void
    sseConnectionCount: () => number
    on: (
        method: string,
        pathRegex: RegExp,
        handler: CustomRouteHandler,
    ) => Promise<void>
    fulfillJson: (route: Route, data: unknown, status?: number) => Promise<void>
    fulfillError: (
        route: Route,
        status: number,
        errorMessage: string,
        code?: string,
        extra?: Record<string, unknown>,
    ) => Promise<void>
    dispose: () => Promise<void>
}

export async function createTaskCenterMock(
    context: BrowserContext,
    options: TaskCenterMockOptions = {},
): Promise<TaskCenterMock> {
    const apiOrigin = new URL(
        options.apiBase ??
            process.env.ERP_E2E_SOURCE_API_BASE ??
            "http://127.0.0.1:10001",
    ).origin
    const sessionMode = options.session ?? "admin"
    const adminToken = options.token ?? "mock-admin-jwt"
    const portalToken = options.portalToken ?? "mock-portal-jwt"

    let profile: MockUserProfile = {
        policy_version: 1,
        organization_version: 1,
        userid: "user-admin",
        account: "admin",
        name: "系统管理员",
        subject: "user:admin:user-admin",
        role_ids: ["role-sysadmin"],
        permissions: ["*:*"],
        account_kind: "admin",
        ...options.profile,
    }

    let portalProfile: MockPortalProfile = {
        account_id: "portal-user-1",
        account: "supplier1",
        name: "供应商账号",
        supplier_id: "sup-1",
        supplier_name: "测试供应商有限公司",
        role: "maintainer",
        account_version: 1,
        binding_version: 1,
        ...options.portalProfile,
    }

    const requests: LoggedRequest[] = []
    const preflights: string[] = []
    const tasks = new Map<string, TaskCenterItemView>()
    const taskOwners = new Map<string, string>()
    const jobItems = new Map<string, BackgroundJobItemView[]>()
    const transferResults = new Map<string, TransferFile>()
    const transferContexts = new Map<string, DataTransferContext>()
    const transferRecovers = new Map<
        string,
        | TransferFile
        | { errorStatus: number; errorMessage: string; code?: string }
    >()

    // Ephemeral local SSE hub
    const sseClients = new Set<ServerResponse>()
    let sseErrorMode = false
    const sseServer: Server = createServer((req, res) => {
        res.setHeader("access-control-allow-origin", "*")
        res.setHeader("access-control-allow-headers", "*")
        res.setHeader("access-control-allow-methods", "GET,OPTIONS")
        if (req.method === "OPTIONS") {
            res.writeHead(204)
            res.end()
            return
        }
        if (sseErrorMode) {
            res.writeHead(503, { "content-type": "application/json" })
            res.end(
                JSON.stringify({
                    status: 503,
                    errorMessage: "实时消息暂不可用，请稍后重试",
                    data: null,
                    success: false,
                }),
            )
            return
        }
        res.writeHead(200, {
            "content-type": "text/event-stream; charset=utf-8",
            "cache-control": "no-cache, no-transform",
            connection: "keep-alive",
        })
        sseClients.add(res)
        req.on("close", () => {
            sseClients.delete(res)
        })
        res.on("close", () => {
            sseClients.delete(res)
        })
        res.on("error", () => {
            sseClients.delete(res)
        })
        const initialSnapshot = {
            unread_count: 0,
            todo_count: 0,
            topics: [] as string[],
        }
        res.write(`event: snapshot\ndata: ${JSON.stringify(initialSnapshot)}\n\n`)
    })

    await new Promise<void>((resolve) =>
        sseServer.listen(0, "127.0.0.1", resolve),
    )
    const ssePort = (sseServer.address() as AddressInfo).port
    const sseUrl = `http://127.0.0.1:${ssePort}/account/notifications/events`

    function writeSseFrame(event: string, payload: unknown): void {
        const frame = `event: ${event}\ndata: ${JSON.stringify(payload)}\n\n`
        for (const client of sseClients) {
            if (!client.writableEnded) {
                client.write(frame)
            }
        }
    }

    function pushSseRefresh(topics: string[] = ["jobs"]): void {
        writeSseFrame("refresh", { topics })
    }

    function pushSseSnapshot(
        snapshot: {
            unread_count?: number
            todo_count?: number
            topics?: string[]
        } = {},
    ): void {
        writeSseFrame("snapshot", {
            unread_count: snapshot.unread_count ?? 0,
            todo_count: snapshot.todo_count ?? 0,
            topics: snapshot.topics ?? [],
        })
    }

    function closeSseConnections(): void {
        for (const client of sseClients) {
            client.end()
            client.destroy()
        }
        sseClients.clear()
    }

    function setSseErrorMode(enabled: boolean): void {
        sseErrorMode = enabled
    }

    async function handleOptions(route: Route): Promise<boolean> {
        if (route.request().method().toUpperCase() !== "OPTIONS") return false
        preflights.push(new URL(route.request().url()).pathname)
        await route.fulfill({ status: 204, headers: CORS_HEADERS })
        return true
    }

    // Helper functions for Playwright route fulfillment
    async function fulfillJson(
        route: Route,
        data: unknown,
        status = 200,
    ): Promise<void> {
        if (await handleOptions(route)) return
        await route.fulfill({
            status,
            contentType: "application/json; charset=utf-8",
            headers: CORS_HEADERS,
            body: JSON.stringify({
                status,
                errorMessage: "",
                data,
                success: true,
            }),
        })
    }

    async function fulfillError(
        route: Route,
        status: number,
        errorMessage: string,
        code?: string,
        extra: Record<string, unknown> = {},
    ): Promise<void> {
        if (await handleOptions(route)) return
        await route.fulfill({
            status,
            contentType: "application/json; charset=utf-8",
            headers: CORS_HEADERS,
            body: JSON.stringify({
                status,
                errorMessage,
                code,
                data: null,
                success: false,
                ...extra,
            }),
        })
    }

    function parseBody(route: Route): unknown {
        const req = route.request()
        const raw = req.postData()
        if (!raw) return undefined
        const contentType = req.headers()["content-type"] ?? ""
        if (contentType.includes("multipart/form-data")) {
            const boundaryMatch = contentType.match(
                /boundary=(?:"([^"]+)"|([^;\s]+))/i,
            )
            const boundary = boundaryMatch?.[1] ?? boundaryMatch?.[2]
            if (boundary) {
                const fields: Record<string, string> = {}
                const parts = raw.split(`--${boundary}`)
                for (const part of parts) {
                    if (!part || part === "--" || part === "--\r\n") continue
                    const headerEnd = part.indexOf("\r\n\r\n")
                    const sepLen = headerEnd >= 0 ? 4 : 2
                    const splitAt =
                        headerEnd >= 0 ? headerEnd : part.indexOf("\n\n")
                    if (splitAt < 0) continue
                    const headerBlock = part.slice(0, splitAt)
                    const nameMatch = headerBlock.match(/\bname="([^"]+)"/i)
                    if (!nameMatch) continue
                    const fileMatch = headerBlock.match(/\bfilename="([^"]*)"/i)
                    const value = part
                        .slice(splitAt + sepLen)
                        .replace(/(?:\r?\n)+$/, "")
                    fields[nameMatch[1]!] = fileMatch ? fileMatch[1]! : value
                }
                return fields
            }
        }
        if (contentType.includes("application/x-www-form-urlencoded")) {
            return Object.fromEntries(new URLSearchParams(raw))
        }
        try {
            return JSON.parse(raw) as unknown
        } catch {
            return raw
        }
    }

    function recordRequest(route: Route): {
        url: URL
        method: string
        body: unknown
    } {
        const req = route.request()
        const url = new URL(req.url())
        const method = req.method().toUpperCase()
        const body = method === "OPTIONS" ? undefined : parseBody(route)
        if (method !== "OPTIONS") {
            requests.push({
                method,
                pathname: url.pathname,
                search: url.search,
                url: req.url(),
                body,
                timestamp: Date.now(),
            })
        }
        return { url, method, body }
    }

    function upsertTask(
        item: TaskCenterTaskPatch & { id: string },
        opts?: { ownerId?: string },
    ): TaskCenterItemView {
        const existing = tasks.get(item.id)
        const base =
            existing ??
            (item.task_family === "preview_import"
                ? item.source === "contract_import"
                    ? makeContractImportTask({ id: item.id })
                    : makePreviewImportTask({ id: item.id })
                : item.task_family === "batch_write"
                  ? item.source === "catalog_adoption_batch"
                      ? makeAdoptionBatchTask({ id: item.id })
                      : makeBatchWriteTask({ id: item.id })
                  : item.task_family === "row_import"
                    ? makeRowImportTask({ id: item.id })
                    : item.task_family === "business_task"
                      ? item.source === "sales_selection_prepare"
                          ? makeSelectionPrepareTask({ id: item.id })
                          : makeBusinessTask({ id: item.id })
                      : makeExportTask({ id: item.id }))

        const {
            result_expires_at: rawExpires,
            started_at: rawStarted,
            finished_at: rawFinished,
            created_at: rawCreated,
            ...restItem
        } = item
        const merged: TaskCenterItemView = {
            ...base,
            ...restItem,
            result_expires_at: normalizeOptionalTimestamp(
                rawExpires,
                base.result_expires_at,
            ),
            started_at: normalizeOptionalTimestamp(rawStarted, base.started_at),
            finished_at: normalizeOptionalTimestamp(
                rawFinished,
                base.finished_at,
            ),
            created_at: normalizeRequiredTimestamp(rawCreated, base.created_at),
        }
        if (item.status !== undefined && item.is_active === undefined) {
            merged.is_active = isTaskActiveStatus(merged.status)
        }
        if (
            item.needs_attention === undefined &&
            (item.status !== undefined ||
                item.business_effect_status !== undefined ||
                item.failed_count !== undefined ||
                item.unknown_count !== undefined)
        ) {
            merged.needs_attention = inferNeedsAttention(
                merged.status,
                merged.business_effect_status,
                merged.failed_count,
                merged.unknown_count,
            )
        }
        tasks.set(merged.id, merged)
        if (opts?.ownerId !== undefined) {
            taskOwners.set(merged.id, opts.ownerId)
        } else if (!taskOwners.has(merged.id)) {
            taskOwners.set(merged.id, profile.userid)
        }
        return merged
    }

    function transitionTask(
        id: string,
        patch: TaskCenterTaskPatch,
        opts?: { pushSse?: boolean; topics?: string[] },
    ): TaskCenterItemView {
        const current = tasks.get(id)
        if (!current) {
            throw new Error(`Cannot transition unknown task id=${id}`)
        }
        const nextStatus = patch.status ?? current.status
        const isActive = patch.is_active ?? isTaskActiveStatus(nextStatus)
        const effect =
            patch.business_effect_status ?? current.business_effect_status
        const failedCount = patch.failed_count ?? current.failed_count
        const unknownCount = patch.unknown_count ?? current.unknown_count
        const {
            result_expires_at: rawExpires,
            started_at: rawStarted,
            finished_at: rawFinished,
            created_at: rawCreated,
            ...restPatch
        } = patch
        const updated: TaskCenterItemView = {
            ...current,
            ...restPatch,
            is_active: isActive,
            needs_attention:
                patch.needs_attention ??
                inferNeedsAttention(nextStatus, effect, failedCount, unknownCount),
            can_cancel:
                patch.can_cancel ?? (isActive ? current.can_cancel : false),
            result_expires_at: normalizeOptionalTimestamp(
                rawExpires,
                current.result_expires_at,
            ),
            started_at: normalizeOptionalTimestamp(
                rawStarted,
                current.started_at,
            ),
            finished_at:
                rawFinished !== undefined
                    ? normalizeOptionalTimestamp(rawFinished, current.finished_at)
                    : !isActive && !current.finished_at
                      ? defaultUnixSecondsNow()
                      : current.finished_at,
            created_at: normalizeRequiredTimestamp(
                rawCreated,
                current.created_at,
            ),
        }
        tasks.set(id, updated)
        if (opts?.pushSse !== false) {
            pushSseRefresh(opts?.topics ?? ["jobs"])
        }
        return updated
    }

    if (options.initialTasks) {
        for (const t of options.initialTasks) {
            upsertTask(t)
        }
    }

    if (options.seedToken !== false && sessionMode !== "none") {
        const key =
            sessionMode === "supplier-portal"
                ? "erp.supplier-portal.token"
                : "erp.token"
        const val = sessionMode === "supplier-portal" ? portalToken : adminToken
        await context.addInitScript(
            ({ storageKey, storageValue }) => {
                try {
                    window.localStorage.setItem(storageKey, storageValue)
                } catch {
                    /* ignore non-storage contexts */
                }
            },
            { storageKey: key, storageValue: val },
        )
    }

    function inferResultFileAssetId(task: TaskCenterItemView): string | null {
        if (
            task.finished_at !== null &&
            task.status !== "failed" &&
            task.status !== "cancelled" &&
            (task.can_download ||
                task.task_family === "preview_import" ||
                task.task_family === "batch_write")
        ) {
            return `asset-${task.id}`
        }
        return null
    }

    function toBackgroundJobView(task: TaskCenterItemView) {
        return {
            id: task.id,
            job_no: task.task_no,
            job_type: resolveBackgroundJobType(task),
            domain_job_type: task.domain_job_type,
            domain_job_id: null,
            selection_snapshot_id: null,
            requested_by: taskOwners.get(task.id) ?? profile.userid,
            status:
                task.status === "review_pending" ? "succeeded" : task.status,
            total_count: task.total_count,
            processed_count: task.processed_count,
            success_count: task.success_count,
            skipped_count: task.skipped_count,
            failed_count: task.failed_count,
            started_at: task.started_at,
            finished_at: task.finished_at,
            last_progress_at: defaultUnixSecondsNow(),
            result_expires_at: task.result_expires_at,
            result_file_asset_id: inferResultFileAssetId(task),
            error_summary: task.error_summary,
            version: task.version ?? 1,
            created_at: task.created_at,
        }
    }

    function toTransferJob(task: TaskCenterItemView): TransferJob {
        return {
            id: task.id,
            job_no: task.task_no,
            job_type: resolveBackgroundJobType(task),
            domain_job_type: task.domain_job_type,
            status:
                task.status === "review_pending" ? "succeeded" : task.status,
            error_summary: task.error_summary,
            processed_count: task.processed_count,
            total_count: task.total_count,
            started_at: task.started_at,
            finished_at: task.finished_at,
            result_expires_at: task.result_expires_at,
            result_file_asset_id: inferResultFileAssetId(task),
            created_at: task.created_at,
        }
    }

    function apiRouteRegex(prefix: string): RegExp {
        const escaped = `${apiOrigin}${prefix}`.replace(
            /[.*+?^${}()|[\]\\]/g,
            "\\$&",
        )
        return new RegExp(`^${escaped}(?:[/?]|$)`)
    }

    // 1. Register catch-all abort FIRST (LIFO lowest priority) to prevent unmocked network leakage
    await context.route(`${apiOrigin}/**`, (route) => route.abort())

    // 2. Auth & startup endpoints (registered BEFORE specific sub-paths like /events so LIFO favors specific routes)
    await context.route(apiRouteRegex("/login"), async (route) => {
        if (await handleOptions(route)) return
        recordRequest(route)
        await fulfillJson(route, { token: adminToken })
    })

    await context.route(apiRouteRegex("/account/profile"), async (route) => {
        if (await handleOptions(route)) return
        recordRequest(route)
        await fulfillJson(route, profile)
    })

    await context.route(
        apiRouteRegex("/supplier-portal/login"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, {
                token: portalToken,
                profile: portalProfile,
            })
        },
    )

    await context.route(
        apiRouteRegex("/supplier-portal/session"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, portalProfile)
        },
    )

    // WorkspaceHostBridgeProvider startup defaults
    await context.route(
        apiRouteRegex("/admin/work-items"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, {
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
                scope_version: "mock-v1",
            })
        },
    )

    await context.route(
        apiRouteRegex("/admin/work-items/stats"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, {
                assigned: 0,
                total: 0,
                due_today: 0,
                overdue: 0,
                exception: 0,
                blocked: 0,
                started: 0,
                inbox: 0,
                family_counts: {
                    approval: 0,
                    procurement: 0,
                    fulfillment: 0,
                    finance: 0,
                    exception: 0,
                },
                work_item_type_counts: {},
                work_item_type_timing: {},
                approval_document_type_counts: {},
                item_type_counts: {},
                as_of: defaultUnixSecondsNow(),
            })
        },
    )

    await context.route(
        apiRouteRegex("/account/approval-copies"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, {
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
                unread_count: 0,
                document_type_counts: {},
            })
        },
    )

    // Register /admin/approval-instances BEFORE /started-unread-count so LIFO favors the specific sub-path
    await context.route(
        apiRouteRegex("/admin/approval-instances"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, {
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
                next_cursor: null,
                document_type_counts: {},
            })
        },
    )

    await context.route(
        apiRouteRegex("/admin/approval-instances/started-unread-count"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, { count: 0, unread_count: 0 })
        },
    )

    await context.route(
        new RegExp(
            `^${apiOrigin.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}/account/notifications(?:/[^/]+/read|/read-all)?(?:\\?|$)`,
        ),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, { items: [], has_more: false })
        },
    )

    // Register SSE hub forwarding AFTER /account/notifications so LIFO always picks /events first
    await context.route(
        apiRouteRegex("/account/notifications/events"),
        async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await route.continue({ url: sseUrl })
        },
    )

    for (const prefix of [
        "/admin/sales-selection-books",
        "/admin/sales-inquiries",
        "/admin/procurement-inquiries",
    ]) {
        await context.route(apiRouteRegex(prefix), async (route) => {
            if (await handleOptions(route)) return
            recordRequest(route)
            await fulfillJson(route, {
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
            })
        })
    }

    // WorkspaceSearchPanel filter-option defaults (GET exact list paths only so sub-paths and POSTs stay unstubbed)
    const escapedOrigin = apiOrigin.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")
    await context.route(
        new RegExp(`^${escapedOrigin}/admin/(?:sales-orders|purchase-orders)/?(?:\\?|$)`),
        async (route) => {
            if (await handleOptions(route)) return
            if (route.request().method() !== "GET") {
                await route.abort()
                return
            }
            recordRequest(route)
            await fulfillJson(route, {
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
                scope_version: "mock-v1",
                policy_version: 1,
                organization_version: 1,
                scope_summary: "Mock orders",
                as_of: new Date().toISOString(),
                empty_reason: null,
            })
        },
    )

    await context.route(
        new RegExp(`^${escapedOrigin}/admin/business-people(?:/selected)?/?(?:\\?|$)`),
        async (route) => {
            if (await handleOptions(route)) return
            if (route.request().method() !== "GET") {
                await route.abort()
                return
            }
            recordRequest(route)
            await fulfillJson(route, {
                items: [],
                total: 0,
                page: 1,
                page_size: 20,
                scope_version: "mock-people-v1",
                policy_version: 1,
                organization_version: 1,
                as_of: new Date().toISOString(),
                empty_reason: null,
            })
        },
    )

    // Built-in region index default (GET exact path only; LIFO allows per-test mock.on overrides)
    await context.route(
        new RegExp(`^${escapedOrigin}/account/regions/?(?:\\?|$)`),
        async (route) => {
            if (await handleOptions(route)) return
            if (route.request().method() !== "GET") {
                await route.abort()
                return
            }
            recordRequest(route)
            await fulfillJson(route, [])
        },
    )

    // 4. Unified Task Center routes
    await context.route(
        apiRouteRegex("/account/task-center"),
        async (route) => {
        if (await handleOptions(route)) return
        const { url } = recordRequest(route)
        const parts = url.pathname.split("/").filter(Boolean)
        // GET /account/task-center/:source/:id
        if (parts.length === 4 && parts[0] === "account" && parts[1] === "task-center") {
            const source = decodeURIComponent(parts[2]!)
            const id = decodeURIComponent(parts[3]!)
            const task = tasks.get(id)
            if (
                !task ||
                task.source !== source ||
                taskOwners.get(id) !== profile.userid
            ) {
                await fulfillError(route, 404, "未找到该后台任务", "NOT_FOUND")
                return
            }
            await fulfillJson(route, task)
            return
        }

        // GET /account/task-center
        const owned = [...tasks.values()]
            .filter((t) => taskOwners.get(t.id) === profile.userid)
            .sort((a, b) => b.created_at - a.created_at)
        const activeCount = owned.filter((t) => t.is_active).length
        const attentionCount = owned.filter(
            (t) => !t.is_active && t.needs_attention,
        ).length

        const activeOnly = url.searchParams.get("active_only") === "true"
        const attentionOnly = url.searchParams.get("attention_only") === "true"
        const familyParam = url.searchParams.get("family")
        const families = familyParam
            ? new Set(
                  familyParam
                      .split(",")
                      .map((f) => f.trim())
                      .filter(Boolean),
              )
            : null

        let filtered = owned
        if (activeOnly) {
            filtered = filtered.filter((t) => t.is_active)
        }
        if (attentionOnly) {
            filtered = filtered.filter((t) => !t.is_active && t.needs_attention)
        }
        if (families && families.size > 0) {
            filtered = filtered.filter((t) => families.has(t.task_family))
        }

        const page = parsePositiveInt(url.searchParams.get("page"), 1)
        const pageSize = parsePositiveInt(
            url.searchParams.get("page_size"),
            20,
        )
        const start = (page - 1) * pageSize
        const items = filtered.slice(start, start + pageSize)

        const payload: TaskCenterListResponse = {
            items,
            total: filtered.length,
            page,
            page_size: pageSize,
            active_count: activeCount,
            attention_count: attentionCount,
        }
        await fulfillJson(route, payload)
    })

    // 5. Account background jobs (owner-scoped cancel & items)
    await context.route(
        apiRouteRegex("/account/background-jobs"),
        async (route) => {
            if (await handleOptions(route)) return
            const { url, method } = recordRequest(route)
            const parts = url.pathname.split("/").filter(Boolean)
            // ["account", "background-jobs", id, action]
            const id = parts[2] ? decodeURIComponent(parts[2]) : ""
            const action = parts[3]
            const task = tasks.get(id)

            if (!task || task.source !== "background_job") {
                await fulfillError(route, 404, "后台任务不存在", "NOT_FOUND")
                return
            }
            if (taskOwners.get(id) !== profile.userid) {
                await fulfillError(
                    route,
                    403,
                    "无权操作他人的后台任务",
                    "FORBIDDEN",
                )
                return
            }

            if (method === "POST" && action === "cancel") {
                if (!task.can_cancel || !task.is_active) {
                    await fulfillError(
                        route,
                        422,
                        "当前任务状态不允许取消",
                        "JOB_NOT_CANCELLABLE",
                    )
                    return
                }
                const nextEffect: BusinessEffectStatus =
                    task.task_family === "row_import" &&
                    task.processed_count > 0
                        ? "partially_applied"
                        : task.business_effect_status
                const updated = transitionTask(
                    id,
                    {
                        status: "cancelled",
                        is_active: false,
                        can_cancel: false,
                        stage: "cancelled",
                        stage_label:
                            nextEffect === "partially_applied"
                                ? "已取消（已提交行仍保持生效）"
                                : "已取消",
                        business_effect_status: nextEffect,
                    },
                    { pushSse: false },
                )
                await fulfillJson(route, toBackgroundJobView(updated))
                return
            }

            if (method === "GET" && action === "items") {
                const allItems = jobItems.get(id) ?? []
                const statusFilter = url.searchParams.get("status")
                const filtered = statusFilter
                    ? allItems.filter((item) => item.status === statusFilter)
                    : allItems
                const page = parsePositiveInt(url.searchParams.get("page"), 1)
                const pageSize = parsePositiveInt(
                    url.searchParams.get("page_size"),
                    20,
                )
                const start = (page - 1) * pageSize
                await fulfillJson(route, {
                    items: filtered.slice(start, start + pageSize),
                    total: filtered.length,
                    page,
                    page_size: pageSize,
                })
                return
            }

            await fulfillJson(route, toBackgroundJobView(task))
        },
    )

    // 6. Admin background jobs (permission-gated by background_job:list)
    await context.route(
        apiRouteRegex("/admin/background-jobs"),
        async (route) => {
            if (await handleOptions(route)) return
            const { url } = recordRequest(route)
            if (!hasPermission(profile.permissions, "background_job:list")) {
                await fulfillError(
                    route,
                    403,
                    "缺少 background_job:list 权限",
                    "FORBIDDEN",
                    { requiredPermission: "background_job:list" },
                )
                return
            }
            const parts = url.pathname.split("/").filter(Boolean)
            // ["admin", "background-jobs", id?, action?]
            if (parts.length >= 3) {
                const id = decodeURIComponent(parts[2]!)
                const action = parts[3]
                const task = tasks.get(id)
                if (!task || task.source !== "background_job") {
                    await fulfillError(route, 404, "后台任务不存在", "NOT_FOUND")
                    return
                }
                if (action === "items") {
                    const allItems = jobItems.get(id) ?? []
                    const statusFilter = url.searchParams.get("status")
                    const filtered = statusFilter
                        ? allItems.filter(
                              (item) => item.status === statusFilter,
                          )
                        : allItems
                    const page = parsePositiveInt(
                        url.searchParams.get("page"),
                        1,
                    )
                    const pageSize = parsePositiveInt(
                        url.searchParams.get("page_size"),
                        20,
                    )
                    const start = (page - 1) * pageSize
                    await fulfillJson(route, {
                        items: filtered.slice(start, start + pageSize),
                        total: filtered.length,
                        page,
                        page_size: pageSize,
                    })
                    return
                }
                await fulfillJson(route, toBackgroundJobView(task))
                return
            }

            const tierA = [...tasks.values()].filter(
                (t) => t.source === "background_job",
            )
            const activeOnly = url.searchParams.get("active_only") === "true"
            const statusParam = url.searchParams.get("status")
            const jobNoParam = url.searchParams.get("job_no")
            const domainJobType = url.searchParams.get("domain_job_type")
            const jobType = url.searchParams.get("job_type")

            let filtered = tierA
            if (activeOnly || statusParam === "active") {
                filtered = filtered.filter((t) => t.is_active)
            } else if (statusParam) {
                filtered = filtered.filter((t) => t.status === statusParam)
            }
            if (jobNoParam) {
                filtered = filtered.filter((t) =>
                    t.task_no.includes(jobNoParam),
                )
            }
            if (domainJobType) {
                filtered = filtered.filter(
                    (t) => t.domain_job_type === domainJobType,
                )
            }
            if (jobType) {
                filtered = filtered.filter(
                    (t) => resolveBackgroundJobType(t) === jobType,
                )
            }

            const page = parsePositiveInt(url.searchParams.get("page"), 1)
            const pageSize = parsePositiveInt(
                url.searchParams.get("page_size"),
                20,
            )
            const start = (page - 1) * pageSize
            await fulfillJson(route, {
                items: filtered
                    .slice(start, start + pageSize)
                    .map(toBackgroundJobView),
                total: filtered.length,
                page,
                page_size: pageSize,
            })
        },
    )

    // 7. Data transfers (backoffice + supplier portal)
    async function handleDataTransfers(route: Route, portal: boolean) {
        if (await handleOptions(route)) return
        const { url, method, body } = recordRequest(route)
        const parts = url.pathname.split("/").filter(Boolean)
        // ["account"|"supplier-portal", "data-transfers", id?, action?]
        const id = parts[2] ? decodeURIComponent(parts[2]) : undefined
        const action = parts[3]

        if (!id && method === "GET") {
            const transfers = [...tasks.values()]
                .filter((t) => t.domain_job_type === "DATA_TRANSFER")
                .map(toTransferJob)
            const page = parsePositiveInt(url.searchParams.get("page"), 1)
            const pageSize = parsePositiveInt(
                url.searchParams.get("page_size"),
                20,
            )
            const start = (page - 1) * pageSize
            await fulfillJson(route, {
                items: transfers.slice(start, start + pageSize),
                total: transfers.length,
                page,
                page_size: pageSize,
            })
            return
        }

        if (!id && method === "POST") {
            const payload =
                body && typeof body === "object"
                    ? (body as { kind?: string; request_id?: string })
                    : {}
            const transferKind =
                payload.kind ?? (portal ? "portal_batch" : "product_pool_excel")
            const newId = payload.request_id ?? nextSeq("dt")
            const isPreview = transferKind.endsWith("_preview")
            const isBatch =
                transferKind === "supply_batch" ||
                transferKind === "portal_batch"
            const created = upsertTask(
                isPreview
                    ? makePreviewImportTask({
                          id: newId,
                          transfer_kind: transferKind,
                          status: "succeeded",
                      })
                    : isBatch
                      ? makeBatchWriteTask({
                            id: newId,
                            transfer_kind: transferKind,
                            status: "succeeded",
                            failed_count: 0,
                            unknown_count: 0,
                            business_effect_status: "fully_applied",
                            needs_attention: false,
                            can_recover: false,
                        })
                      : makeExportTask({
                            id: newId,
                            transfer_kind: transferKind,
                            status: "succeeded",
                        }),
            )
            await fulfillJson(route, toTransferJob(created))
            return
        }

        if (!id) {
            await fulfillError(route, 405, "Method Not Allowed")
            return
        }

        const task = tasks.get(id)
        if (!task) {
            await fulfillError(route, 404, "文件传输任务不存在", "NOT_FOUND")
            return
        }

        if (method === "GET" && action === "context") {
            const custom = transferContexts.get(id)
            if (custom) {
                await fulfillJson(route, custom)
                return
            }
            const defaultCtx: DataTransferContext = {
                kind: task.transfer_kind ?? "product_pool_excel",
                context: (task.detail_meta as Record<string, unknown>) ?? {},
                can_cancel: task.can_cancel,
                can_recover: task.can_recover,
                resume_state:
                    (task.resume_state as DataTransferContext["resume_state"]) ??
                    "not_applicable",
                resume_reason: task.error_summary,
                preview_expires_at: task.result_expires_at,
            }
            await fulfillJson(route, defaultCtx)
            return
        }

        if (method === "GET" && action === "result") {
            const custom = transferResults.get(id)
            if (custom) {
                await fulfillJson(route, custom)
                return
            }
            if (task.status === "failed" || task.status === "cancelled") {
                await fulfillError(
                    route,
                    404,
                    task.error_summary || "任务未生成可用结果文件",
                    "RESULT_UNAVAILABLE",
                )
                return
            }
            const defaultCsv = "编号,名称\n1,示例数据\n"
            const defaultFile: TransferFile = {
                file_name: task.file_name ?? `${task.task_no}.csv`,
                content_type: "text/csv; charset=utf-8",
                content_base64: Buffer.from(defaultCsv, "utf8").toString(
                    "base64",
                ),
                metadata: { row_count: 1 },
            }
            await fulfillJson(route, defaultFile)
            return
        }

        if (method === "POST" && action === "recover") {
            const custom = transferRecovers.get(id)
            if (custom) {
                if ("errorStatus" in custom) {
                    await fulfillError(
                        route,
                        custom.errorStatus,
                        custom.errorMessage,
                        custom.code,
                    )
                    return
                }
                await fulfillJson(route, custom)
                return
            }
            if (!task.can_recover) {
                await fulfillError(
                    route,
                    409,
                    "当前任务无需恢复或不支持恢复核对",
                    "RECOVER_NOT_ALLOWED",
                )
                return
            }
            const receipt = {
                task_id: task.id,
                recovered: true,
                unknown_count: task.unknown_count,
                rows: [],
            }
            await fulfillJson(route, {
                file_name: `${task.task_no}-recover.json`,
                content_type: "application/json; charset=utf-8",
                content_base64: Buffer.from(
                    JSON.stringify(receipt),
                    "utf8",
                ).toString("base64"),
            } satisfies TransferFile)
            return
        }

        await fulfillJson(route, toTransferJob(task))
    }

    await context.route(apiRouteRegex("/account/data-transfers"), (route) =>
        handleDataTransfers(route, false),
    )
    await context.route(
        apiRouteRegex("/supplier-portal/data-transfers"),
        (route) => handleDataTransfers(route, true),
    )

    async function on(
        method: string,
        pathRegex: RegExp,
        handler: CustomRouteHandler,
    ): Promise<void> {
        const expectedMethod = method.toUpperCase()
        await context.route(`${apiOrigin}/**`, async (route) => {
            const req = route.request()
            const reqUrl = new URL(req.url())
            const reqMethod = req.method().toUpperCase()
            if (!pathRegex.test(reqUrl.pathname)) {
                await route.fallback()
                return
            }
            if (await handleOptions(route)) {
                return
            }
            if (expectedMethod !== "*" && reqMethod !== expectedMethod) {
                await route.fallback()
                return
            }
            const info = recordRequest(route)
            await handler(route, {
                ...info,
                fulfillJson: (data, status) => fulfillJson(route, data, status),
                fulfillError: (status, msg, code) =>
                    fulfillError(route, status, msg, code),
            })
        })
    }

    let disposePromise: Promise<void> | null = null
    async function dispose(): Promise<void> {
        if (disposePromise) return disposePromise
        disposePromise = (async () => {
            closeSseConnections()
            if (!sseServer.listening) return
            sseServer.closeAllConnections()
            await new Promise<void>((resolve, reject) =>
                sseServer.close((error) => {
                    if (
                        error &&
                        (error as NodeJS.ErrnoException).code !==
                            "ERR_SERVER_NOT_RUNNING"
                    ) {
                        reject(error)
                    } else {
                        resolve()
                    }
                }),
            )
        })()
        return disposePromise
    }

    return {
        apiOrigin,
        sseUrl,
        requests,
        preflights,
        getProfile: () => profile,
        setProfile: (patch) => {
            profile = { ...profile, ...patch }
        },
        getPortalProfile: () => portalProfile,
        setPortalProfile: (patch) => {
            portalProfile = { ...portalProfile, ...patch }
        },
        upsertTask,
        transitionTask,
        getTask: (id) => tasks.get(id),
        listTasks: () => [...tasks.values()],
        setJobItems: (jobId, items) => {
            jobItems.set(jobId, items)
        },
        setTransferResult: (transferId, file) => {
            transferResults.set(transferId, file)
        },
        setTransferContext: (transferId, ctx) => {
            transferContexts.set(transferId, ctx)
        },
        setTransferRecover: (transferId, fileOrError) => {
            transferRecovers.set(transferId, fileOrError)
        },
        pushSseRefresh,
        pushSseSnapshot,
        closeSseConnections,
        setSseErrorMode,
        sseConnectionCount: () => sseClients.size,
        on,
        fulfillJson,
        fulfillError,
        dispose,
    }
}
