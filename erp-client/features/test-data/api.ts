import { apiGet, apiPost } from "@/lib/api/client"

export type IsolationItem = {
    kind: string
    number: string
    count: number
    blocker?: string
}

type OrderNumbers = { order_numbers: string[] }

export type IsolationPreview = OrderNumbers & {
    items: IsolationItem[]
    preview_token: string | null
}

export type IsolationBatch = OrderNumbers & {
    id: string
    items: IsolationItem[]
    reason: string
    isolated_by: string
    isolated_at: number
    restored_by: string | null
    restored_at: number | null
}

export type IsolationRequest = OrderNumbers & {
    preview_token: string
    reason: string
}

const PATH = "/admin/test-data"

export function getIsolationHistory(page: number) {
    return apiGet<{ items: IsolationBatch[]; total: number }>(
        `${PATH}/batches?page=${page}`,
    )
}

export function previewIsolation(orderNumbers: string[]) {
    return apiPost<IsolationPreview>(`${PATH}/preview`, {
        order_numbers: orderNumbers,
    })
}

export function isolateTestData(request: IsolationRequest) {
    return apiPost<IsolationBatch>(`${PATH}/batches`, request)
}

export function restoreTestData(id: string) {
    return apiPost<IsolationBatch>(
        `${PATH}/batches/${encodeURIComponent(id)}/restore`,
        {},
    )
}
