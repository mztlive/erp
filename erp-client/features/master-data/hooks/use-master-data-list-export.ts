"use client"

import { useMutation } from "@tanstack/react-query"
import {
    runDataTransfer,
    downloadTransfer,
    isCancelledTransferError,
    isDuplicateActiveTransferError,
} from "@/lib/data-transfer"
import { masterTransferQuery } from "../api/transfer-query"
import * as React from "react"

import { useMasterDataExportMutation } from "@/features/master-data/hooks/queries"
import {
    buildMasterDataExportCsv,
    downloadCsv,
} from "@/features/master-data/lib/export-csv"
import type { MasterDataListQuery } from "@/features/master-data/types"

/** 按当前筛选重新拉列表并下载 CSV。 */
export function useMasterDataListExport() {
    const exportMutation = useMasterDataExportMutation()
    const background = useMutation({
        mutationFn: (
            query: NonNullable<ReturnType<typeof masterTransferQuery>>,
        ) => runDataTransfer("master_data", query),
    })

    const handleExport = React.useCallback(
        async (
            query: MasterDataListQuery,
            filterSnapshotLabel: string,
            fileLabel: string,
        ) => {
            const task = masterTransferQuery(query)
            if (task) {
                try {
                    const result = await background.mutateAsync(task)
                    downloadTransfer(result)
                } catch (error) {
                    if (
                        isDuplicateActiveTransferError(error) ||
                        isCancelledTransferError(error)
                    )
                        return
                    throw error
                }
                return
            }
            const refreshed = await exportMutation.mutateAsync(query)
            if (refreshed.rows.length === 0) return
            const csv = buildMasterDataExportCsv(
                refreshed.rows,
                filterSnapshotLabel,
            )
            downloadCsv(csv, `基础资料-${fileLabel}`)
        },
        [exportMutation, background],
    )

    // 导出可能走后台任务或同步刷新，两者任一挂起都按「导出中」处理。
    const exportPending = exportMutation.isPending || background.isPending

    return {
        exportPending,
        handleExport,
    }
}
