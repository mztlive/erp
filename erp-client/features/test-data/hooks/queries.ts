"use client"

import {
    keepPreviousData,
    useMutation,
    useQuery,
    useQueryClient,
} from "@tanstack/react-query"

import {
    getIsolationHistory,
    isolateTestData,
    previewIsolation,
    restoreTestData,
} from "@/features/test-data/api"

const historyKey = ["test-data", "history"] as const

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
