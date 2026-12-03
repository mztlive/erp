"use client"

import { useEffect } from "react"
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query"
import { backgroundJobKeys, taskCenterKeys } from "@/lib/background-jobs"

import {
    createConnection,
    disableConnection,
    enableConnection,
    fetchConnectionCenter,
    fetchConnectionList,
    runHealthCheck,
    startCatalogSync,
    type ListQueryInput,
} from "@/features/supplier-api-connections/api/connections"

import {
    fetchCatalog,
    catalogRunning,
    type CatalogFilters,
} from "@/features/supplier-api-connections/api/catalog"

import { fetchConnectorTypes } from "@/features/supplier-api-connections/api/list"

export function useConnectorTypesQuery(enabled: boolean) {
    return useQuery({
        queryKey: ["supplier-api-connector-types"],
        queryFn: fetchConnectorTypes,
        enabled,
    })
}

export const supplierConnectionKeys = {
    all: ["supplier-api-connections"] as const,
    list: (input: ListQueryInput) =>
        [...supplierConnectionKeys.all, "list", input] as const,
    center: (connectionId: string) =>
        [...supplierConnectionKeys.all, "center", connectionId] as const,
}

export function useConnectionListQuery(input: ListQueryInput) {
    return useQuery({
        queryKey: supplierConnectionKeys.list(input),
        queryFn: () => fetchConnectionList(input),
    })
}

const HEALTH_UNKNOWN_POLL_WINDOW_MS = 2 * 60 * 1000

export function useConnectionCenterQuery(
    connectionId: string | undefined,
    enabled = true,
) {
    return useQuery({
        queryKey: supplierConnectionKeys.center(connectionId ?? ""),
        queryFn: () => fetchConnectionCenter({ connectionId: connectionId! }),
        enabled: enabled && Boolean(connectionId),
        refetchInterval: (query) => {
            const latest = query.state.data?.healthRecords[0]
            if (!latest || latest.result !== "UNKNOWN") return false
            const checkedAt = Date.parse(latest.at)
            if (!Number.isFinite(checkedAt)) return false
            return Date.now() - checkedAt < HEALTH_UNKNOWN_POLL_WINDOW_MS
                ? 2000
                : false
        },
    })
}

function useInvalidateAll() {
    const queryClient = useQueryClient()
    return async () => {
        await queryClient.invalidateQueries({
            queryKey: supplierConnectionKeys.all,
        })
    }
}

export function useCreateConnectionMutation() {
    const invalidate = useInvalidateAll()
    return useMutation({
        mutationFn: createConnection,
        onSuccess: async (result) => {
            if (result.status === "succeeded") await invalidate()
        },
    })
}

export function useRunHealthCheckMutation() {
    const queryClient = useQueryClient()
    const invalidate = useInvalidateAll()
    return useMutation({
        mutationFn: runHealthCheck,
        onSuccess: async (result) => {
            if (
                result.status === "processing" ||
                result.status === "succeeded" ||
                result.status === "unknown"
            ) {
                await invalidate()
                await Promise.all([
                    queryClient.invalidateQueries({
                        queryKey: taskCenterKeys.all,
                    }),
                    queryClient.invalidateQueries({
                        queryKey: backgroundJobKeys.all,
                    }),
                ])
            }
        },
    })
}

export function useStartCatalogSyncMutation() {
    const queryClient = useQueryClient()
    const invalidate = useInvalidateAll()
    return useMutation({
        mutationFn: startCatalogSync,
        onSuccess: async (result) => {
            if (
                result.status === "processing" ||
                result.status === "succeeded"
            ) {
                await invalidate()
                await Promise.all([
                    queryClient.invalidateQueries({
                        queryKey: taskCenterKeys.all,
                    }),
                    queryClient.invalidateQueries({
                        queryKey: backgroundJobKeys.all,
                    }),
                ])
            }
        },
    })
}

export function useDisableConnectionMutation() {
    const invalidate = useInvalidateAll()
    return useMutation({
        mutationFn: disableConnection,
        onSuccess: async (result) => {
            if (result.status === "succeeded") await invalidate()
        },
    })
}

export function useEnableConnectionMutation() {
    const invalidate = useInvalidateAll()
    return useMutation({
        mutationFn: enableConnection,
        onSuccess: async (result) => {
            if (result.status === "succeeded") await invalidate()
        },
    })
}

export function useCatalogQuery(
    connectionId: string,
    page: number,
    filters: CatalogFilters = {},
) {
    const queryClient = useQueryClient()
    const query = useQuery({
        queryKey: [
            ...supplierConnectionKeys.all,
            "catalog",
            connectionId,
            page,
            filters,
        ],
        queryFn: () => fetchCatalog(connectionId, page, filters),
        enabled: Boolean(connectionId),
        refetchInterval: (query) =>
            catalogRunning(query.state.data?.jobs[0])
                ? 2000
                : query.state.data?.items.some(
                        (item) => item.media_retry_at != null,
                    )
                  ? 10000
                  : false,
    })
    const latest = query.data?.jobs[0]
    const jobId = latest?.job_id
    useEffect(() => {
        if (jobId) {
            void queryClient.invalidateQueries({
                queryKey: supplierConnectionKeys.center(connectionId),
            })
        }
    }, [connectionId, jobId, latest?.status, latest?.stalled, queryClient])
    return query
}
