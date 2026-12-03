"use client"

import * as React from "react"

import {
    isCancelledTransferError,
    isDuplicateActiveTransferError,
} from "@/lib/data-transfer"
import { useSupplierOrderExportMutation } from "@/features/supplier-orders/hooks/queries"
import type {
    ExportCommand,
    SupplierOrderListQuery,
} from "@/features/supplier-orders/types"

/**
 * 列表导出流程：
 * - 预览开关与待执行命令（失败可按原快照重试）。
 * - 提交走 useSupplierOrderExportMutation（成功后失效列表缓存）。
 */
export function useSupplierOrdersExport() {
    const [exportPreviewOpen, setExportPreviewOpen] = React.useState(false)
    const [pendingExport, setPendingExport] =
        React.useState<ExportCommand | null>(null)

    const exportMutation = useSupplierOrderExportMutation()

    const runExport = React.useCallback(
        async (command: ExportCommand) => {
            try {
                await exportMutation.mutateAsync(command)
                setPendingExport(null)
                setExportPreviewOpen(false)
            } catch (error) {
                if (
                    isDuplicateActiveTransferError(error) ||
                    isCancelledTransferError(error)
                ) {
                    exportMutation.reset()
                    setPendingExport(null)
                    setExportPreviewOpen(false)
                    return
                }
                throw error
            }
        },
        [exportMutation],
    )

    const openExportPreview = React.useCallback(
        () => setExportPreviewOpen(true),
        [],
    )
    const closeExportPreview = React.useCallback(
        () => setExportPreviewOpen(false),
        [],
    )

    const confirmExport = React.useCallback(
        async (input: {
            total: number
            filterSummary: string
            query: SupplierOrderListQuery
        }) => {
            const requestId = `req-w26-export-${Date.now()}`
            const command: ExportCommand = {
                query: structuredClone(input.query),
                fieldSetId: "w26-list-default-masked",
                requestId,
                rowCount: input.total,
                filterSummary: input.filterSummary,
            }
            setPendingExport(command)
            await runExport(command)
        },
        [runExport],
    )

    const retryExport = React.useCallback(async () => {
        if (!pendingExport) return
        await runExport(pendingExport)
    }, [pendingExport, runExport])

    return {
        exportPreviewOpen,
        pendingExport,
        exportMutation,
        openExportPreview,
        closeExportPreview,
        confirmExport,
        retryExport,
    }
}
