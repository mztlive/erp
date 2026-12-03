"use client"

import { useCallback } from "react"
import { useQueryClient } from "@tanstack/react-query"

import { fetchFileAssetPreviewBlob } from "@/features/file-assets/api/file-assets"

/** 调用方按权限展示入口，每次打开时重新读取文件。 */
export function useFileAssetPreview() {
    const queryClient = useQueryClient()
    return useCallback(
        (id: string, signal: AbortSignal) =>
            queryClient.fetchQuery({
                queryKey: ["file-assets", "preview", id],
                queryFn: ({ signal: querySignal }) =>
                    fetchFileAssetPreviewBlob(
                        id,
                        AbortSignal.any([signal, querySignal]),
                    ),
                staleTime: 0,
                gcTime: 0,
                retry: false,
            }),
        [queryClient],
    )
}
