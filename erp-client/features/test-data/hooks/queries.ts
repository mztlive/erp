"use client"

import {
    keepPreviousData,
    useInfiniteQuery,
    useMutation,
    useQuery,
    useQueryClient,
} from "@tanstack/react-query"

import { fetchSalesOrders } from "@/features/sales-orders/api/sales-orders-list"
import {
    getIsolationHistory,
    isolateTestData,
    previewIsolation,
    restoreTestData,
} from "@/features/test-data/api"

const historyKey = ["test-data", "history"] as const

export function useIsolationSalesOrders(search: string) {
    return useInfiniteQuery({
        queryKey: ["test-data", "sales-orders", search],
        initialPageParam: {
            page: 1,
            scopeVersion: undefined as string | undefined,
        },
        queryFn: ({ pageParam }) =>
            fetchSalesOrders(
                {
                    ...pageParam,
                    pageSize: 30,
                    search,
                    sortBy: "submittedAt",
                    sortDir: "desc",
                },
                { includeContractDetails: false },
            ),
        getNextPageParam: ({ page, pageSize, total, scopeVersion }) =>
            page * pageSize < total
                ? { page: page + 1, scopeVersion }
                : undefined,
    })
}

export function useIsolationHistory(page: number, enabled: boolean) {
    return useQuery({
        queryKey: [...historyKey, page],
        queryFn: () => getIsolationHistory(page),
        placeholderData: keepPreviousData,
        enabled,
    })
}

export function usePreviewIsolation() {
    return useMutation({ mutationFn: previewIsolation })
}

export function useIsolationCommands() {
    const client = useQueryClient()

    function refresh() {
        void client.invalidateQueries()
    }

    const isolate = useMutation({
        mutationFn: isolateTestData,
        onSuccess: refresh,
    })
    const restore = useMutation({
        mutationFn: restoreTestData,
        onSuccess: refresh,
    })
    return { isolate, restore }
}
