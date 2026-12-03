"use client"

import { apiGet, apiPost } from "@/lib/api"
import type { Page } from "@/lib/api/paging"

import type {
    BackgroundJobItemView,
    BackgroundJobListParams,
    BackgroundJobView,
    TaskCenterItemView,
    TaskCenterListParams,
    TaskCenterPageView,
    TaskCenterSource,
} from "@/lib/background-jobs"
export type {
    BackgroundJobItemView,
    BackgroundJobListParams,
    BackgroundJobView,
    BusinessEffectStatus,
    JobStatus,
    TaskCenterFamily,
    TaskCenterItemView,
    TaskCenterListParams,
    TaskCenterPageView,
    TaskCenterSource,
    TaskCenterStatus,
} from "@/lib/background-jobs"

export type BackgroundJobItemStatus =
    | "success"
    | "skipped"
    | "failed"
    | "unprocessed"

export async function fetchBackgroundJobs(
    params: BackgroundJobListParams,
): Promise<Page<BackgroundJobView>> {
    const { status, ...rest } = params
    return apiGet<Page<BackgroundJobView>>("/admin/background-jobs", {
        ...rest,
        status: status === "active" ? undefined : status,
        active_only: status === "active" ? true : rest.active_only,
    })
}

export async function fetchBackgroundJobDetail(
    id: string,
): Promise<BackgroundJobView> {
    return apiGet<BackgroundJobView>(`/admin/background-jobs/${id}`)
}

export async function fetchBackgroundJobItems(
    id: string,
    page = 1,
    status?: BackgroundJobItemStatus,
    pageSize = 100,
): Promise<Page<BackgroundJobItemView>> {
    return apiGet<Page<BackgroundJobItemView>>(
        `/admin/background-jobs/${id}/items`,
        {
            page,
            page_size: pageSize,
            status,
        },
    )
}

export type ProductImportResults = {
    headers: string[]
    rows: {
        source_row_no: number
        cells: string[]
        outcome_unknown: boolean
        result_summary: string | null
    }[]
}

export async function fetchProductImportResults(
    id: string,
    status: BackgroundJobItemStatus,
): Promise<ProductImportResults> {
    return apiGet<ProductImportResults>(
        `/admin/products/import-jobs/${encodeURIComponent(id)}/result-rows`,
        { status },
        { cache: "no-store", timeoutMs: 60_000 },
    )
}

export async function cancelBackgroundJob(input: {
    id: string
    version: number
}): Promise<BackgroundJobView> {
    return apiPost<BackgroundJobView>(
        `/admin/background-jobs/${input.id}/cancel`,
        {
            version: input.version,
        },
    )
}

export type CancelAllBackgroundJobsResult = {
    cancelled_count: number
    skipped_count: number
    failed_count: number
}

/**
 * 停止并取消全部未完成后台任务。
 * @param jobType 任务类型；省略表示全部类型
 */
export async function cancelAllBackgroundJobs(
    jobType?: string,
): Promise<CancelAllBackgroundJobsResult> {
    return apiPost<CancelAllBackgroundJobsResult>(
        "/admin/background-jobs/cancel-all",
        jobType ? { job_type: jobType } : {},
    )
}

export async function fetchTaskCenter(
    params: TaskCenterListParams = {},
): Promise<TaskCenterPageView> {
    return apiGet<TaskCenterPageView>("/account/task-center", {
        page: params.page ?? 1,
        page_size: params.page_size ?? 50,
        active_only: params.active_only ?? false,
        attention_only: params.attention_only ?? false,
        family: params.family,
        counts_only: params.counts_only,
    })
}

export async function fetchTaskCenterItem(
    source: TaskCenterSource,
    id: string,
): Promise<TaskCenterItemView> {
    return apiGet<TaskCenterItemView>(
        `/account/task-center/${encodeURIComponent(source)}/${encodeURIComponent(id)}`,
    )
}

export async function cancelOwnBackgroundJob(input: {
    id: string
    version: number
}): Promise<BackgroundJobView> {
    return apiPost<BackgroundJobView>(
        `/account/background-jobs/${encodeURIComponent(input.id)}/cancel`,
        {
            version: input.version,
        },
    )
}

export async function fetchOwnBackgroundJobItems(
    id: string,
    page = 1,
    status?: BackgroundJobItemStatus,
    pageSize = 20,
): Promise<Page<BackgroundJobItemView>> {
    return apiGet<Page<BackgroundJobItemView>>(
        `/account/background-jobs/${encodeURIComponent(id)}/items`,
        {
            page,
            page_size: pageSize,
            status,
        },
    )
}
