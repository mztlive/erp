"use client"
import { useMutation } from "@tanstack/react-query"
import { toast } from "@/components/ui/toast"
import {
    runDataTransfer,
    downloadTransfer,
    isCancelledTransferError,
    isDuplicateActiveTransferError,
} from "@/lib/data-transfer"
import { getErrorMessage } from "@/lib/api/errors"
import { sellableListParams } from "../api/lists/sellable"
import type { MasterDataListQuery } from "../types"

export type SellableExcelExportMode = "external" | "internal"

export function useSellableExcelExport() {
    const mutation = useMutation({
        mutationFn: async (input: {
            mode: SellableExcelExportMode
            query: MasterDataListQuery
            selectedIds?: ReadonlySet<string>
        }) => {
            if (input.selectedIds?.size === 0) return false
            const file = await runDataTransfer("product_pool_excel", {
                mode: input.mode,
                query: {
                    ...sellableListParams(input.query),
                    max_supplier_count:
                        input.query.sellableSupplyPreset === "single-supplier"
                            ? 1
                            : undefined,
                },
                selected_ids: input.selectedIds
                    ? [...input.selectedIds]
                    : undefined,
            })
            downloadTransfer(file)
            return true
        },
    })
    return {
        pending: mutation.isPending,
        handleExcelExport: async (
            input: Parameters<typeof mutation.mutateAsync>[0],
        ) => {
            try {
                return await mutation.mutateAsync(input)
            } catch (error) {
                if (
                    isDuplicateActiveTransferError(error) ||
                    isCancelledTransferError(error)
                )
                    return false
                toast.add({
                    title: "导出失败",
                    description: getErrorMessage(error, "请查看原任务后重试"),
                    type: "error",
                })
                return false
            }
        },
    }
}
