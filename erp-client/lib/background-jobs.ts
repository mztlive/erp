/** 后台任务跨业务共用的数据合同与缓存身份。 */
export type JobStatus =
    | "pending"
    | "running"
    | "partially_succeeded"
    | "succeeded"
    | "failed"
    | "cancelled"

export type BackgroundJobView = {
    id: string
    job_no: string
    job_type: string
    domain_job_type: string | null
    domain_job_id: string | null
    selection_snapshot_id: string | null
    requested_by: string
    status: JobStatus
    total_count: number
    processed_count: number
    success_count: number
    skipped_count: number
    failed_count: number
    started_at: number | null
    finished_at: number | null
    last_progress_at: number | null
    result_expires_at: number | null
    result_file_asset_id: string | null
    error_summary: string | null
    version: number
    created_at: number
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

export type BackgroundJobListParams = {
    page: number
    page_size: number
    job_no?: string
    status?: JobStatus | "active"
    active_only?: boolean
    /** 业务类型（`PRODUCT_IMPORT`/`SALES_ORDER_EXPORT` 等）。 */
    domain_job_type?: string
    /** 任务类型（`import`/`export`…）；省略表示全部类型。 */
    job_type?: string
    requested_by?: string
}

export const backgroundJobKeys = {
    all: ["background-jobs"] as const,
    list: (params: BackgroundJobListParams) =>
        [...backgroundJobKeys.all, "list", params] as const,
    detail: (id: string) => [...backgroundJobKeys.all, "detail", id] as const,
    items: (id: string, page = 1) =>
        [...backgroundJobKeys.all, "items", id, page] as const,
}

export type TaskCenterSource =
    | "background_job"
    | "contract_import"
    | "catalog_adoption_batch"
    | "sales_selection_prepare"

export type TaskCenterFamily =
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
    task_family: TaskCenterFamily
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

export type TaskCenterPageView = {
    items: TaskCenterItemView[]
    total: number
    page: number
    page_size: number
    active_count: number
    attention_count: number
}

export type TaskCenterListParams = {
    page?: number
    page_size?: number
    active_only?: boolean
    attention_only?: boolean
    family?: TaskCenterFamily
    counts_only?: boolean
}

export const taskCenterKeys = {
    all: ["task-center"] as const,
    list: (params: TaskCenterListParams = {}) =>
        [...taskCenterKeys.all, "list", params] as const,
    activeCount: () => [...taskCenterKeys.all, "active-count"] as const,
    detail: (source: TaskCenterSource, id: string) =>
        [...taskCenterKeys.all, "detail", source, id] as const,
    ownItems: (id: string, page = 1, status?: string, pageSize = 20) =>
        [
            ...taskCenterKeys.all,
            "own-items",
            id,
            page,
            status,
            pageSize,
        ] as const,
}
