"use client"

import { useEffect } from "react"
import {
    useInfiniteQuery,
    useMutation,
    useQuery,
    useQueryClient,
} from "@tanstack/react-query"

import { useAccountProfileQuery } from "@/features/auth/queries"
import { useNotificationFeed } from "@/features/notifications/hooks/queries"
import {
    cancelAllBackgroundJobs,
    cancelBackgroundJob,
    cancelOwnBackgroundJob,
    fetchBackgroundJobDetail,
    fetchBackgroundJobItems,
    fetchBackgroundJobs,
    fetchOwnBackgroundJobItems,
    fetchProductImportResults,
    fetchTaskCenter,
    fetchTaskCenterItem,
    type BackgroundJobItemStatus,
    type BackgroundJobListParams,
    type TaskCenterListParams,
    type TaskCenterSource,
} from "@/features/background-jobs/api"
import { isJobActive } from "@/features/background-jobs/labels"
import { downloadProductImportResults } from "@/features/background-jobs/lib/product-import-results"
import { backgroundJobKeys, taskCenterKeys } from "@/lib/background-jobs"
import { readTransferContext, recoverDataTransfer } from "@/lib/data-transfer"
import {
    SSE_REFRESH_CHANNEL,
    sseRefreshTopicRoots,
    type CrossFrameRefreshTopic,
} from "@/lib/query-key-roots"

export { backgroundJobKeys, taskCenterKeys } from "@/lib/background-jobs"

export function useCrossFrameRefreshSync(
    topics: readonly CrossFrameRefreshTopic[] = ["jobs"],
    enabled = true,
) {
    const client = useQueryClient()
    const topicKey = topics.join(",")

    useEffect(() => {
        if (!enabled || typeof BroadcastChannel === "undefined") return
        const activeTopics = topicKey
            ? (topicKey.split(",") as CrossFrameRefreshTopic[])
            : []
        if (activeTopics.length === 0) return

        const channel = new BroadcastChannel(SSE_REFRESH_CHANNEL)
        const onMessage = (event: MessageEvent<unknown>) => {
            const payload = event.data
            if (
                !payload ||
                typeof payload !== "object" ||
                !("topics" in payload) ||
                !Array.isArray(payload.topics)
            ) {
                return
            }
            const incoming = payload.topics
            const keys = new Map<string, readonly unknown[]>()
            for (const topic of activeTopics) {
                if (!incoming.includes(topic)) continue
                const roots = sseRefreshTopicRoots[topic]
                if (!roots) continue
                for (const root of roots) {
                    keys.set(JSON.stringify(root), root)
                }
            }
            for (const queryKey of keys.values()) {
                void client.invalidateQueries({ queryKey })
            }
        }
        channel.addEventListener("message", onMessage)
        return () => {
            channel.removeEventListener("message", onMessage)
            channel.close()
        }
    }, [client, enabled, topicKey])
}

export function useDataTransferContextQuery(
    jobId: string,
    portal = false,
    enabled = true,
) {
    useCrossFrameRefreshSync(
        ["jobs", "inquiries"],
        !portal && enabled && Boolean(jobId),
    )
    return useQuery({
        queryKey: ["data-transfer-context", portal, jobId],
        queryFn: () => readTransferContext(jobId, portal),
        enabled: enabled && Boolean(jobId),
        staleTime: 0,
        gcTime: 0,
        retry: false,
        refetchOnWindowFocus: "always",
        refetchInterval: (query) =>
            query.state.data?.resume_state === "pending" ? 2000 : false,
    })
}

/** 菜单角标兼容查询：保留给 M3 迁移前的顶栏调用。 */
export function useBackgroundJobActiveCountQuery(enabled: boolean) {
    return useQuery({
        queryKey: [...backgroundJobKeys.all, "active-count"],
        queryFn: async () => {
            const page = await fetchBackgroundJobs({
                page: 1,
                page_size: 1,
                active_only: true,
            })
            return page.total
        },
        enabled,
        refetchOnWindowFocus: "always",
    })
}

export function useTaskCenterActiveCountQuery(enabled = true) {
    const profile = useAccountProfileQuery()
    const feed = useNotificationFeed(profile.data)
    const sseDisconnected = feed.isError
    useCrossFrameRefreshSync(["jobs", "selection", "inquiries"], enabled)

    return useQuery({
        queryKey: taskCenterKeys.activeCount(),
        queryFn: () =>
            fetchTaskCenter({
                page: 1,
                page_size: 1,
                active_only: true,
                counts_only: true,
            }),
        enabled,
        select: (data) => ({
            activeCount: data.active_count,
            attentionCount: data.attention_count,
            badgeCount: data.active_count + data.attention_count,
        }),
        refetchOnWindowFocus: "always",
        refetchInterval: sseDisconnected ? 3000 : false,
    })
}

export function useTaskCenterQuery(
    params: TaskCenterListParams = {},
    options?: {
        enabled?: boolean
        activeFallback?: boolean
    },
) {
    const profile = useAccountProfileQuery()
    const feed = useNotificationFeed(profile.data)
    const sseDisconnected = feed.isError
    const hasLocalLiveSse = !feed.isError && Boolean(feed.data)
    const activeFallback = options?.activeFallback ?? false
    const enabled = options?.enabled ?? true
    useCrossFrameRefreshSync(["jobs", "selection", "inquiries"], enabled)

    return useQuery({
        queryKey: taskCenterKeys.list(params),
        queryFn: () => fetchTaskCenter(params),
        enabled,
        placeholderData: (previous) => previous,
        refetchOnWindowFocus: "always",
        refetchInterval: (query) => {
            const data = query.state.data
            const hasActive = Boolean(
                data?.items.some((item) => item.is_active) ||
                (data?.active_count ?? 0) > 0,
            )
            if (sseDisconnected && (activeFallback || hasActive)) {
                return 2000
            }
            if (!hasLocalLiveSse && hasActive) {
                return 2500
            }
            if (activeFallback && hasActive) {
                return 4000
            }
            return false
        },
    })
}

export function useTaskCenterInfiniteQuery(
    params: Omit<TaskCenterListParams, "page"> = {},
    options?: {
        enabled?: boolean
        activeFallback?: boolean
    },
) {
    const profile = useAccountProfileQuery()
    const feed = useNotificationFeed(profile.data)
    const sseDisconnected = feed.isError
    const hasLocalLiveSse = !feed.isError && Boolean(feed.data)
    const activeFallback = options?.activeFallback ?? false
    const enabled = options?.enabled ?? true
    const pageSize = params.page_size ?? 50
    useCrossFrameRefreshSync(["jobs", "selection", "inquiries"], enabled)

    return useInfiniteQuery({
        queryKey: [
            ...taskCenterKeys.list({
                ...params,
                page_size: pageSize,
            }),
            "infinite",
        ] as const,
        initialPageParam: 1,
        queryFn: ({ pageParam }) =>
            fetchTaskCenter({
                ...params,
                page: pageParam,
                page_size: pageSize,
            }),
        getNextPageParam: (lastPage) =>
            lastPage.page * lastPage.page_size < lastPage.total
                ? lastPage.page + 1
                : undefined,
        enabled,
        placeholderData: (previous) => previous,
        refetchOnWindowFocus: "always",
        refetchInterval: (query) => {
            const pages = query.state.data?.pages ?? []
            const hasActive = Boolean(
                pages.some((p) => p.items.some((item) => item.is_active)) ||
                (pages[0]?.active_count ?? 0) > 0,
            )
            if (sseDisconnected && (activeFallback || hasActive)) {
                return 2000
            }
            if (!hasLocalLiveSse && hasActive) {
                return 2500
            }
            if (activeFallback && hasActive) {
                return 4000
            }
            return false
        },
    })
}

export function useTaskCenterItemQuery(
    source: TaskCenterSource | null,
    id: string | null,
    enabled = true,
) {
    const profile = useAccountProfileQuery()
    const feed = useNotificationFeed(profile.data)
    const sseDisconnected = feed.isError
    const hasLocalLiveSse = !feed.isError && Boolean(feed.data)
    useCrossFrameRefreshSync(
        ["jobs", "selection", "inquiries"],
        enabled && Boolean(source && id),
    )

    return useQuery({
        queryKey: taskCenterKeys.detail(source ?? "background_job", id ?? ""),
        queryFn: () =>
            fetchTaskCenterItem(source ?? "background_job", id ?? ""),
        enabled: enabled && Boolean(source && id),
        refetchOnWindowFocus: "always",
        refetchInterval: (query) => {
            if (!query.state.data?.is_active) return false
            if (sseDisconnected) return 2000
            return hasLocalLiveSse ? 4000 : 2500
        },
    })
}

export function useBackgroundJobsQuery(params: BackgroundJobListParams) {
    const profile = useAccountProfileQuery()
    const feed = useNotificationFeed(profile.data)
    const hasLocalLiveSse = !feed.isError && Boolean(feed.data)
    useCrossFrameRefreshSync(["jobs"], true)
    return useQuery({
        queryKey: backgroundJobKeys.list(params),
        queryFn: () => fetchBackgroundJobs(params),
        placeholderData: (previous) => previous,
        refetchInterval: (current) => {
            const active = current.state.data?.items.some((job) =>
                isJobActive(job.status, job.finished_at),
            )
            if (!active) return false
            return feed.isError ? 2000 : hasLocalLiveSse ? 5000 : 2500
        },
    })
}

export function useBackgroundJobDetailQuery(id: string | null) {
    const profile = useAccountProfileQuery()
    const feed = useNotificationFeed(profile.data)
    const hasLocalLiveSse = !feed.isError && Boolean(feed.data)
    useCrossFrameRefreshSync(["jobs"], Boolean(id))
    return useQuery({
        queryKey: backgroundJobKeys.detail(id ?? ""),
        queryFn: () => fetchBackgroundJobDetail(id ?? ""),
        enabled: Boolean(id),
        refetchInterval: (current) => {
            const status = current.state.data?.status
            if (
                !status ||
                !isJobActive(status, current.state.data?.finished_at)
            )
                return false
            return feed.isError ? 2000 : hasLocalLiveSse ? 4000 : 2500
        },
    })
}

export function useBackgroundJobItemsQuery(
    id: string | null,
    page = 1,
    active = false,
    {
        status,
        pageSize = 100,
    }: {
        status?: BackgroundJobItemStatus
        pageSize?: number
    } = {},
) {
    return useQuery({
        queryKey: [
            ...backgroundJobKeys.items(id ?? "", page),
            active,
            status,
            pageSize,
        ],
        queryFn: () =>
            fetchBackgroundJobItems(id ?? "", page, status, pageSize),
        placeholderData: (previous, query) =>
            query?.queryKey[2] === id &&
            query.queryKey[5] === status &&
            query.queryKey[6] === pageSize
                ? previous
                : undefined,
        refetchInterval: active ? 2000 : false,
        enabled: Boolean(id),
    })
}

export function useOwnBackgroundJobItemsQuery(
    id: string | null,
    page = 1,
    active = false,
    {
        status,
        pageSize = 20,
    }: {
        status?: BackgroundJobItemStatus
        pageSize?: number
    } = {},
) {
    return useQuery({
        queryKey: taskCenterKeys.ownItems(id ?? "", page, status, pageSize),
        queryFn: () =>
            fetchOwnBackgroundJobItems(id ?? "", page, status, pageSize),
        placeholderData: (previous, query) =>
            query?.queryKey[2] === id &&
            query.queryKey[4] === status &&
            query.queryKey[5] === pageSize
                ? previous
                : undefined,
        refetchInterval: active ? 2500 : false,
        enabled: Boolean(id),
    })
}

/** 仅在用户下载时读取源行，并在生成工作簿后释放。 */
export function useProductImportResultsDownload(id: string, jobNo: string) {
    return useMutation({
        mutationFn: async (status: BackgroundJobItemStatus) => {
            const results = await fetchProductImportResults(id, status)
            await downloadProductImportResults(results, status, jobNo)
        },
        retry: false,
        gcTime: 0,
        meta: { suppressErrorToast: true },
    })
}

export function useCancelBackgroundJobMutation() {
    const client = useQueryClient()
    return useMutation({
        mutationFn: cancelBackgroundJob,
        retry: false,
        onSuccess: async () => {
            await Promise.all([
                client.invalidateQueries({ queryKey: backgroundJobKeys.all }),
                client.invalidateQueries({ queryKey: taskCenterKeys.all }),
                client.invalidateQueries({
                    queryKey: ["account", "data-transfers"],
                }),
            ])
        },
    })
}

export function useCancelOwnBackgroundJobMutation() {
    const client = useQueryClient()
    return useMutation({
        mutationFn: cancelOwnBackgroundJob,
        retry: false,
        meta: { suppressErrorToast: true },
        onSuccess: async () => {
            await Promise.all([
                client.invalidateQueries({ queryKey: taskCenterKeys.all }),
                client.invalidateQueries({ queryKey: backgroundJobKeys.all }),
                client.invalidateQueries({
                    queryKey: ["account", "data-transfers"],
                }),
            ])
        },
    })
}

export function useCancelAllBackgroundJobsMutation() {
    const client = useQueryClient()
    return useMutation({
        mutationFn: (jobType?: string) => cancelAllBackgroundJobs(jobType),
        retry: false,
        onSuccess: async () => {
            await Promise.all([
                client.invalidateQueries({ queryKey: backgroundJobKeys.all }),
                client.invalidateQueries({ queryKey: taskCenterKeys.all }),
                client.invalidateQueries({
                    queryKey: ["account", "data-transfers"],
                }),
            ])
        },
    })
}

export function useRecoverDataTransferMutation(portal = false) {
    const client = useQueryClient()
    return useMutation({
        mutationFn: (jobId: string) => recoverDataTransfer(jobId, portal),
        retry: false,
        meta: { suppressErrorToast: true },
        onSuccess: async (_data, jobId) => {
            await Promise.all([
                client.invalidateQueries({ queryKey: taskCenterKeys.all }),
                client.invalidateQueries({ queryKey: backgroundJobKeys.all }),
                client.invalidateQueries({
                    queryKey: ["data-transfer-context", portal, jobId],
                }),
                client.invalidateQueries({
                    queryKey: [
                        portal ? "supplier-portal" : "account",
                        "data-transfers",
                    ],
                }),
                client.invalidateQueries({ queryKey: ["supplier-offerings"] }),
                client.invalidateQueries({ queryKey: ["supplier-portal"] }),
            ])
        },
    })
}
